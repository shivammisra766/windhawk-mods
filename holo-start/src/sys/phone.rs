//! PCTracker phone hub (contract: D:\build-rounds\windhawk\PHONE-HUB-CONTRACT.md).
//! Reads %LOCALAPPDATA%\PCTracker\status\island.json (phone section), writes actions to control\phone\.
//! The PCTracker root is paths::pctracker_dir() (override with paths::set_pctracker_dir for QA/tests).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use super::util::{atomic_write, now_ms, random_hex, sha256_hex};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link { #[default] Offline, Connected, Reconnecting }

#[derive(Clone, Debug, Default, PartialEq)]
pub enum CallState { #[default] Idle, Ringing, Active }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notif { pub key: String, pub app: String, pub title: String, pub text: String, pub ts_ms: i64, pub can_reply: bool }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneApp { pub pkg: String, pub label: String, pub icon_png: Option<std::path::PathBuf> }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneState {
    pub name: String,          // e.g. "Nothing A015"; from drives.mounts phone label if the phone section has none
    pub link: Link,
    pub battery: Option<u8>,
    pub charging: bool,
    pub dnd: bool,
    pub call: CallState,
    pub caller: String,
    pub call_started_ms: Option<i64>, // set locally when the state turns Active
    pub notifs: Vec<Notif>,
    pub last_seen_ms: Option<i64>,
}

#[derive(Clone, Debug)]
pub enum PhoneAction {
    Dnd(bool), Ring(bool), Dismiss(String), Reply { key: String, text: String },
    Answer, Reject, End, OpenApp(String), Mirror, OpenNotif(String),
    /// R2-4 (proposed contract addition, REQUESTS.md R2): a navigation/volume key on the phone,
    /// `{"action":"key","key":"back|home|recents|vol_down|vol_up"}`.
    Key(PhoneKey),
}

/// Phone keys for the mirror's controls row (R2-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneKey { Back, Home, Recents, VolDown, VolUp }

impl PhoneKey {
    /// The contract name ("back", "home", "recents", "vol_down", "vol_up").
    pub fn as_str(self) -> &'static str {
        match self {
            PhoneKey::Back => "back",
            PhoneKey::Home => "home",
            PhoneKey::Recents => "recents",
            PhoneKey::VolDown => "vol_down",
            PhoneKey::VolUp => "vol_up",
        }
    }
}

/// Which page of the agent's phone panel to open (contract 3/4/6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelView { #[default] Hub, Mirror }

impl PanelView {
    pub fn as_str(self) -> &'static str {
        match self {
            PanelView::Hub => "hub",
            PanelView::Mirror => "mirror",
        }
    }
}

/// A "show the phone" request from the agent (status\phone_open.json, contract 6 / R2-5).
#[derive(Clone, Debug, PartialEq)]
pub struct PhoneOpen { pub view: PanelView, pub pkg: Option<String> }

/// The agent's answer to our panel_open (status\phone_panel.json, contract 4).
#[derive(Clone, Debug, PartialEq)]
pub struct PanelTicket { pub port: u16, pub ticket: String, pub exp_ms: i64 }

/// phone_open.json older than this is ignored (contract 6).
pub const OPEN_MAX_AGE_MS: i64 = 30_000;
/// How long request_panel waits for phone_panel.json (the agent may have to start its web server).
pub const PANEL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// island.json older than this means the agent is not running (island-contract: "~2 minutes").
pub const STALE_MS: i64 = 120_000;
const MAX_NOTIFS: usize = 32;

/// Everything read from one island.json.
#[derive(Clone, Debug, Default)]
pub struct Island {
    pub state: PhoneState,
    /// island.json `ts` (0 if missing).
    pub ts: i64,
    /// phone.appsVersion (0 = no list / unknown).
    pub apps_version: i64,
}

/// Parse island.json text. `prev` carries what must survive between reads (call start time, last seen, name).
/// `now_ms` > 0 applies the staleness rule (ts older than 2 min -> Offline); pass 0 for fixtures (`--qa-phone`).
/// Returns None when the text is not a JSON object (garbled: the caller keeps the previous state).
pub fn parse_island(text: &str, now_ms: i64, prev: &PhoneState) -> Option<PhoneState> {
    parse_island_full(text, now_ms, prev).map(|i| i.state)
}

pub fn parse_island_full(text: &str, now: i64, prev: &PhoneState) -> Option<Island> {
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if !root.is_object() {
        return None;
    }
    let ts = root.get("ts").and_then(Value::as_i64).unwrap_or(0);
    let stale = now > 0 && (ts <= 0 || now - ts > STALE_MS);
    let mut s = PhoneState { name: phone_name(&root).unwrap_or_else(|| default_name(prev)), ..Default::default() };
    s.last_seen_ms = prev.last_seen_ms;
    let phone = root.get("phone").filter(|p| p.is_object());
    let mut apps_version = 0;
    if let Some(p) = phone {
        apps_version = p.get("appsVersion").and_then(Value::as_i64).unwrap_or(0);
        let connected = p.get("connected").and_then(Value::as_bool).unwrap_or(false);
        s.link = if stale {
            Link::Offline
        } else if connected {
            Link::Connected
        } else if reconnecting(&root) {
            Link::Reconnecting
        } else {
            Link::Offline
        };
        if s.link == Link::Connected {
            s.last_seen_ms = Some(if ts > 0 { ts } else if now > 0 { now } else { now_ms() });
            s.battery = p.get("battery").and_then(Value::as_f64).map(|b| b.round().clamp(0.0, 100.0) as u8);
            s.charging = p.get("charging").and_then(Value::as_bool).unwrap_or(false);
            s.dnd = p.get("dnd").and_then(Value::as_bool).unwrap_or(false);
            s.notifs = parse_notifs(p.get("notifs"));
        }
        if !stale {
            let call = p.get("call");
            let st = call.and_then(|c| c.get("state")).and_then(Value::as_str).unwrap_or("idle");
            s.call = match st.to_ascii_lowercase().as_str() {
                "ringing" => CallState::Ringing,
                "active" | "dialing" | "offhook" => CallState::Active,
                _ => CallState::Idle,
            };
            if s.call != CallState::Idle {
                s.caller = call.and_then(|c| c.get("name")).and_then(Value::as_str).unwrap_or("").chars().take(80).collect();
            }
        }
    }
    s.call_started_ms = match (&s.call, &prev.call) {
        (CallState::Active, CallState::Active) => prev.call_started_ms.or(Some(if now > 0 { now } else { now_ms() })),
        (CallState::Active, _) => Some(if now > 0 { now } else { now_ms() }),
        _ => None,
    };
    Some(Island { state: s, ts, apps_version })
}

fn default_name(prev: &PhoneState) -> String {
    if prev.name.is_empty() { "Phone".into() } else { prev.name.clone() }
}

/// drives.mounts entry whose id starts with "phone" -> its label.
fn phone_name(root: &Value) -> Option<String> {
    let p = root.get("phone");
    for k in ["name", "label", "device"] {
        if let Some(n) = p.and_then(|p| p.get(k)).and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
            return Some(n.trim().chars().take(64).collect());
        }
    }
    root.get("drives")?
        .get("mounts")?
        .as_array()?
        .iter()
        .find(|m| m.get("id").and_then(Value::as_str).is_some_and(|id| id.to_ascii_lowercase().starts_with("phone")))?
        .get("label")?
        .as_str()
        .map(|s| s.trim().chars().take(64).collect::<String>())
        .filter(|s| !s.is_empty())
}

/// The agent is waiting for the phone to come back (transfer note or phone drive state).
fn reconnecting(root: &Value) -> bool {
    let note = root.get("waiting").and_then(|w| w.get("note")).and_then(Value::as_str).unwrap_or("");
    if note.to_ascii_lowercase().contains("reconnect") {
        return true;
    }
    root.get("drives")
        .and_then(|d| d.get("mounts"))
        .and_then(Value::as_array)
        .map(|ms| {
            ms.iter().any(|m| {
                m.get("id").and_then(Value::as_str).is_some_and(|id| id.to_ascii_lowercase().starts_with("phone"))
                    && matches!(
                        m.get("state").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase().as_str(),
                        "connecting" | "reconnecting" | "mounting"
                    )
            })
        })
        .unwrap_or(false)
}

fn parse_notifs(v: Option<&Value>) -> Vec<Notif> {
    let Some(arr) = v.and_then(Value::as_array) else { return Vec::new() };
    let str_of = |o: &Value, k: &str, max: usize| -> String {
        o.get(k).and_then(Value::as_str).unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
    };
    arr.iter()
        .filter(|o| o.is_object())
        .filter_map(|o| {
            let key = o.get("key").and_then(Value::as_str).filter(|k| !k.is_empty() && k.len() <= 256)?.to_string();
            Some(Notif {
                key,
                app: str_of(o, "app", 64),
                title: str_of(o, "title", 200),
                text: str_of(o, "text", 1000),
                ts_ms: o.get("ts").and_then(Value::as_i64).unwrap_or(0),
                can_reply: o.get("canReply").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .take(MAX_NOTIFS)
        .collect()
}

/// phone_window\apps\icons\<sha256(pkg)[:32]>.png (the agent's naming, phone_apps_cache.icon_name).
pub fn icon_file_name(pkg: &str) -> String {
    let h = sha256_hex(pkg.as_bytes());
    format!("{}.png", &h[..h.len().min(32)])
}

/// Parse phone_window\apps\apps.json ({"v":1,"stamp":..,"apps":[{pkg,label,icon}]} or a bare [{pkg,label}]).
/// Icons are looked up in `icons_dir` and only returned if the file exists.
pub fn parse_apps(text: &str, icons_dir: &Path) -> Vec<PhoneApp> {
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let arr = match &v {
        Value::Array(a) => a,
        Value::Object(_) => match v.get("apps").and_then(Value::as_array) {
            Some(a) => a,
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    arr.iter()
        .filter_map(|a| {
            let pkg = a.get("pkg").and_then(Value::as_str).filter(|p| valid_pkg(p))?;
            let label: String = a.get("label").and_then(Value::as_str)?.chars().filter(|c| !c.is_control()).take(64).collect();
            let label = label.trim().to_string();
            if label.is_empty() {
                return None;
            }
            let has_icon = a.get("icon").and_then(Value::as_bool).unwrap_or(true);
            let icon = icons_dir.join(icon_file_name(pkg));
            Some(PhoneApp { pkg: pkg.into(), label, icon_png: (has_icon && icon.is_file()).then_some(icon) })
        })
        .take(1000)
        .collect()
}

/// Android package name, same rule as the agent (`[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z0-9_]+){0,20}`, <= 128 chars).
pub fn valid_pkg(p: &str) -> bool {
    if p.is_empty() || p.len() > 128 {
        return false;
    }
    let parts: Vec<&str> = p.split('.').collect();
    if parts.len() > 21 || parts.iter().any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        return false;
    }
    p.as_bytes()[0].is_ascii_alphabetic()
}

/// The control file for an action: {"v":1,"ts":..,"nonce":"..","action":"..",...args}. Err on invalid arguments.
pub fn action_json(a: &PhoneAction, ts: i64, nonce: &str) -> std::io::Result<String> {
    use serde_json::json;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, m.to_string());
    let key_ok = |k: &str| !k.is_empty() && k.len() <= 256 && !k.chars().any(|c| c.is_control());
    let (action, args) = match a {
        PhoneAction::Dnd(on) => ("dnd", json!({"on": on})),
        PhoneAction::Ring(on) => ("ring", json!({"on": on})),
        PhoneAction::Dismiss(k) => {
            if !key_ok(k) { return Err(bad("bad key")); }
            ("notif_dismiss", json!({"key": k}))
        }
        PhoneAction::Reply { key, text } => {
            if !key_ok(key) { return Err(bad("bad key")); }
            if text.trim().is_empty() { return Err(bad("empty text")); }
            let text: String = text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect();
            ("notif_reply", json!({"key": key, "text": text}))
        }
        PhoneAction::Answer => ("call_answer", json!({})),
        PhoneAction::Reject => ("call_reject", json!({})),
        PhoneAction::End => ("call_end", json!({})),
        PhoneAction::OpenApp(pkg) => {
            if !valid_pkg(pkg) { return Err(bad("bad package")); }
            ("app_launch", json!({"pkg": pkg}))
        }
        PhoneAction::Mirror => ("panel_open", json!({"view": "mirror", "show": true})),
        // No per-notification view exists in the panel; open the hub (it lists the notification with reply/dismiss).
        PhoneAction::OpenNotif(_) => ("panel_open", json!({"view": "hub", "show": true})),
        PhoneAction::Key(k) => ("key", json!({"key": k.as_str()})),
    };
    let mut doc = json!({"v": 1, "ts": ts, "nonce": nonce, "action": action});
    if let (Some(d), Value::Object(extra)) = (doc.as_object_mut(), args) {
        d.extend(extra);
    }
    Ok(doc.to_string())
}

/// Write one action file into `root`\control\phone (must exist). Returns the file path.
pub fn write_action(root: &Path, a: &PhoneAction) -> std::io::Result<PathBuf> {
    let dir = root.join("control").join("phone");
    if !dir.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "control\\phone is missing (PCTracker not set up)"));
    }
    let body = action_json(a, now_ms(), &random_hex(16))?;
    let path = dir.join(format!("{}.json", random_hex(8)));
    atomic_write(&path, body.as_bytes())?;
    Ok(path)
}

/// Contract 3/4: write `panel_open {view, pkg?}` (no "show": the agent answers only through phone_panel.json) and
/// return its nonce, which the agent echoes in status\phone_panel.json.
pub fn write_panel_open(root: &Path, view: PanelView, pkg: Option<&str>) -> std::io::Result<String> {
    use serde_json::json;
    let dir = root.join("control").join("phone");
    if !dir.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "control\\phone is missing (PCTracker not set up)"));
    }
    let nonce = random_hex(16);
    let mut doc = json!({"v": 1, "ts": now_ms(), "nonce": nonce, "action": "panel_open", "view": view.as_str()});
    if let Some(p) = pkg {
        if !valid_pkg(p) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad package"));
        }
        doc["pkg"] = json!(p);
    }
    atomic_write(&dir.join(format!("{}.json", random_hex(8))), doc.to_string().as_bytes())?;
    Ok(nonce)
}

/// Parse status\phone_panel.json. Some only if it answers `nonce`, has a valid port and a URL-safe ticket, and
/// (when `now` > 0 and the file has `exp`) has not expired.
pub fn parse_panel_ticket(text: &str, nonce: &str, now: i64) -> Option<PanelTicket> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if nonce.is_empty() || v.get("nonce").and_then(Value::as_str) != Some(nonce) {
        return None;
    }
    let port = v.get("port").and_then(Value::as_u64).filter(|p| (1..=65535).contains(p))? as u16;
    let ticket = v.get("ticket").and_then(Value::as_str)?;
    let url_safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~');
    if ticket.is_empty() || ticket.len() > 512 || !ticket.chars().all(url_safe) {
        return None;
    }
    let exp_ms = v.get("exp").and_then(Value::as_i64).unwrap_or(0);
    if now > 0 && exp_ms > 0 && exp_ms < now {
        return None;
    }
    Some(PanelTicket { port, ticket: ticket.into(), exp_ms })
}

/// `http://127.0.0.1:<port>/open?t=<ticket>[&view=mirror&bare=1][&pkg=..]` (contract 4). An invalid pkg is left out.
/// `bare=1` (Holo's floating phone): the agent page shows the phone's screen only, never its hub or its own chrome,
/// and reports the stream state through the WebView2 message channel (agents that do not know it ignore it).
pub fn panel_url(t: &PanelTicket, view: PanelView, pkg: Option<&str>) -> String {
    let mut u = format!("http://127.0.0.1:{}/open?t={}", t.port, t.ticket);
    if view == PanelView::Mirror {
        u.push_str("&view=mirror&bare=1");
    }
    if let Some(p) = pkg.filter(|p| valid_pkg(p)) {
        u.push_str("&pkg=");
        u.push_str(p);
    }
    u
}

/// Wait (polling every 100 ms, up to `timeout`) for status\phone_panel.json answering `nonce`; delete it once read.
/// Files answering another nonce (e.g. the top bar's) are left alone. Err(TimedOut) if no answer came.
pub fn wait_panel_ticket(root: &Path, nonce: &str, timeout: std::time::Duration) -> std::io::Result<PanelTicket> {
    let path = root.join("status").join("phone_panel.json");
    let start = std::time::Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                if v.get("nonce").and_then(Value::as_str) == Some(nonce) {
                    let _ = std::fs::remove_file(&path);
                    return parse_panel_ticket(&text, nonce, now_ms()).ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "phone_panel.json: bad or expired ticket")
                    });
                }
            }
        }
        if start.elapsed() >= timeout {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "the phone agent did not answer panel_open"));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Parse status\phone_open.json (contract 6). None if garbled, `ts` missing, or (when `now` > 0) older than 30 s or
/// more than 5 s in the future. Unknown view -> Hub; invalid pkg -> None.
pub fn parse_phone_open(text: &str, now: i64) -> Option<PhoneOpen> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if !v.is_object() {
        return None;
    }
    let ts = v.get("ts").and_then(Value::as_i64)?;
    if now > 0 && (now - ts > OPEN_MAX_AGE_MS || ts - now > 5_000) {
        return None;
    }
    let view = match v.get("view").and_then(Value::as_str).unwrap_or("hub").to_ascii_lowercase().as_str() {
        "mirror" => PanelView::Mirror,
        _ => PanelView::Hub,
    };
    let pkg = v.get("pkg").and_then(Value::as_str).filter(|p| valid_pkg(p)).map(String::from);
    Some(PhoneOpen { view, pkg })
}

/// Read and delete status\phone_open.json (always deleted, even when stale or garbled). None if absent/invalid.
pub fn take_phone_open(root: &Path, now: i64) -> Option<PhoneOpen> {
    let path = root.join("status").join("phone_open.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    parse_phone_open(&text, now)
}

struct Shared {
    root: PathBuf,
    state: Mutex<PhoneState>,
    ts: Mutex<i64>,
    apps: Mutex<(i64, bool, Vec<PhoneApp>)>, // (version loaded, loaded at all, list)
    stop: AtomicBool,
    dir: AtomicIsize,
    fixture: bool,
    on_open: Mutex<Option<Arc<dyn Fn(PhoneOpen) + Send + Sync>>>,
}

impl Shared {
    /// Consume status\phone_open.json if a handler is registered (otherwise leave it for whoever else watches).
    fn check_open(&self) {
        let Some(cb) = self.on_open.lock().ok().and_then(|g| g.clone()) else { return };
        if let Some(o) = take_phone_open(&self.root, now_ms()) {
            cb(o);
        }
    }
}

impl Shared {
    /// Re-read island.json. Returns true if the visible state changed.
    fn reload(&self) -> bool {
        let path = self.root.join("status").join("island.json");
        let prev = self.state.lock().map(|g| g.clone()).unwrap_or_default();
        let next = match std::fs::read_to_string(&path) {
            Ok(text) => match parse_island_full(&text, now_ms(), &prev) {
                Some(i) => {
                    if let Ok(mut t) = self.ts.lock() {
                        *t = i.ts;
                    }
                    if let Ok(mut a) = self.apps.lock() {
                        if a.0 != i.apps_version {
                            a.1 = false; // reload lazily in apps()
                        }
                    }
                    i.state
                }
                None => return false, // garbled: keep what we had
            },
            Err(_) => PhoneState {
                name: default_name(&prev),
                last_seen_ms: prev.last_seen_ms,
                ..Default::default()
            },
        };
        let changed = !same_visible(&prev, &next);
        if let Ok(mut g) = self.state.lock() {
            *g = next;
        }
        changed
    }
}

fn same_visible(a: &PhoneState, b: &PhoneState) -> bool {
    let strip = |s: &PhoneState| PhoneState { last_seen_ms: None, ..s.clone() };
    strip(a) == strip(b)
}

pub struct PhoneHub {
    sh: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PhoneHub {
    /// Starts watching the status folder on a background thread; `changed` is called (from that thread) after every
    /// successful re-read. The UI posts itself a message from it.
    /// (It is called only when the visible state changed; agent heartbeats that change nothing are not reported.)
    pub fn start(changed: Box<dyn Fn() + Send + Sync>) -> PhoneHub {
        Self::start_at(super::paths::pctracker_dir(), changed)
    }

    /// Same as start() with an explicit PCTracker root (tests, `--qa-pctracker`).
    pub fn start_at(root: PathBuf, changed: Box<dyn Fn() + Send + Sync>) -> PhoneHub {
        let sh = Arc::new(Shared {
            root,
            state: Mutex::new(PhoneState { name: "Phone".into(), ..Default::default() }),
            ts: Mutex::new(0),
            apps: Mutex::new((0, false, Vec::new())),
            stop: AtomicBool::new(false),
            dir: AtomicIsize::new(0),
            fixture: false,
            on_open: Mutex::new(None),
        });
        sh.reload();
        let s2 = sh.clone();
        let thread = std::thread::Builder::new()
            .name("holo-phone-watch".into())
            .spawn(move || watch(s2, changed))
            .ok();
        PhoneHub { sh, thread }
    }

    /// A hub with a fixed state and no watcher (`--qa-phone <file.json>`: parse_island(text, 0, &Default)).
    /// act() still writes into paths::pctracker_dir()\control\phone if that folder exists.
    pub fn fixture(state: PhoneState, apps: Vec<PhoneApp>) -> PhoneHub {
        let sh = Arc::new(Shared {
            root: super::paths::pctracker_dir(),
            state: Mutex::new(state),
            ts: Mutex::new(0),
            apps: Mutex::new((0, true, apps)),
            stop: AtomicBool::new(true),
            dir: AtomicIsize::new(0),
            fixture: true,
            on_open: Mutex::new(None),
        });
        PhoneHub { sh, thread: None }
    }

    pub fn state(&self) -> PhoneState {
        let mut s = self.sh.state.lock().map(|g| g.clone()).unwrap_or_default();
        // Staleness is evaluated lazily: the agent stopping produces no file event.
        let ts = self.sh.ts.lock().map(|g| *g).unwrap_or(0);
        if !self.sh.fixture && s.link != Link::Offline && now_ms() - ts > STALE_MS {
            s = PhoneState { name: s.name, last_seen_ms: s.last_seen_ms, ..Default::default() };
        }
        s
    }

    pub fn apps(&self) -> Vec<PhoneApp> {
        let Ok(mut a) = self.sh.apps.lock() else { return Vec::new() };
        if !a.1 {
            let dir = self.sh.root.join("phone_window").join("apps");
            a.2 = std::fs::read_to_string(dir.join("apps.json"))
                .map(|t| parse_apps(&t, &dir.join("icons")))
                .unwrap_or_default();
            a.1 = true;
            let ts_file = self.sh.root.join("status").join("island.json");
            a.0 = std::fs::read_to_string(ts_file)
                .ok()
                .and_then(|t| parse_island_full(&t, 0, &PhoneState::default()))
                .map(|i| i.apps_version)
                .unwrap_or(0);
        }
        a.2.clone()
    }

    /// Queue an action file (atomic temp+rename, v/ts/nonce per contract). Err if the folder is missing.
    pub fn act(&self, a: PhoneAction) -> std::io::Result<()> {
        write_action(&self.sh.root, &a).map(|_| ())
    }

    /// R2-5: consume status\phone_open.json ("show the phone", contract 6) from now on and call `cb` with the
    /// requested view/pkg (stale requests > 30 s are deleted and ignored). Called from the watcher thread (or a
    /// short-lived thread for a file already waiting at registration): post a message to the UI from it.
    /// Until this is called the file is left alone (the top bar may still consume it). No effect on fixture hubs.
    pub fn on_open(&self, cb: Box<dyn Fn(PhoneOpen) + Send + Sync>) {
        if let Ok(mut g) = self.sh.on_open.lock() {
            *g = Some(Arc::from(cb));
        }
        if !self.sh.fixture {
            let sh = self.sh.clone();
            let _ = std::thread::Builder::new().name("holo-phone-open".into()).spawn(move || sh.check_open());
        }
    }

    /// Contract 3/4 handshake for the mirror/hub page: writes panel_open {view, pkg} with our own nonce, waits (on a
    /// worker thread, up to PANEL_TIMEOUT) for status\phone_panel.json echoing it, deletes it, and calls `done` with
    /// the URL to load (`http://127.0.0.1:<port>/open?t=<ticket>[&view=mirror&bare=1][&pkg=..]`, pass it to
    /// mirror::Mirror::navigate) or Err(message). `done` runs on the worker thread: post the result to the UI.
    pub fn request_panel(&self, view: PanelView, pkg: Option<String>, done: Box<dyn FnOnce(Result<String, String>) + Send>) {
        let root = self.sh.root.clone();
        let _ = std::thread::Builder::new().name("holo-phone-panel".into()).spawn(move || {
            let r = write_panel_open(&root, view, pkg.as_deref())
                .and_then(|nonce| wait_panel_ticket(&root, &nonce, PANEL_TIMEOUT))
                .map(|t| panel_url(&t, view, pkg.as_deref()))
                .map_err(|e| e.to_string());
            done(r);
        });
    }

    /// The PCTracker root this hub reads/writes.
    pub fn root(&self) -> &Path {
        &self.sh.root
    }
}

impl Drop for PhoneHub {
    fn drop(&mut self) {
        self.sh.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            use std::os::windows::io::AsRawHandle;
            unsafe {
                let _ = windows::Win32::System::IO::CancelSynchronousIo(windows::Win32::Foundation::HANDLE(
                    t.as_raw_handle() as _,
                ));
            }
            // Not joined: the thread exits on its own once the read is cancelled.
        }
    }
}

/// Watcher thread: ReadDirectoryChangesW on status\ (synchronous, blocks with 0 CPU). Re-reads island.json on any
/// change to it; if status\ does not exist yet, checks again every 10 s.
fn watch(sh: Arc<Shared>, changed: Box<dyn Fn() + Send + Sync>) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Storage::FileSystem::*;
    let status = sh.root.join("status");
    while !sh.stop.load(Ordering::SeqCst) {
        let w = super::util::wide(&status.to_string_lossy());
        let h = unsafe {
            CreateFileW(
                windows::core::PCWSTR(w.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                HANDLE::default(),
            )
        };
        let Ok(h) = h else {
            for _ in 0..100 {
                if sh.stop.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if sh.reload() {
                changed();
            }
            continue;
        };
        sh.dir.store(h.0 as isize, Ordering::SeqCst);
        if sh.reload() {
            changed(); // the folder (re)appeared
        }
        sh.check_open();
        let mut buf = vec![0u32; 4096]; // 16 KB, DWORD aligned
        loop {
            if sh.stop.load(Ordering::SeqCst) {
                break;
            }
            let mut got = 0u32;
            let r = unsafe {
                ReadDirectoryChangesW(
                    h,
                    buf.as_mut_ptr() as _,
                    (buf.len() * 4) as u32,
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                    Some(&mut got),
                    None,
                    None,
                )
            };
            if r.is_err() {
                break; // cancelled, folder deleted, ...
            }
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, got as usize) };
            let names = if got == 0 { Vec::new() } else { notify_names(bytes) };
            if got == 0 || names.iter().any(|n| n.eq_ignore_ascii_case("island.json")) {
                std::thread::sleep(std::time::Duration::from_millis(40)); // coalesce temp+rename bursts
                if sh.reload() {
                    changed();
                }
            }
            if got == 0 || names.iter().any(|n| n.eq_ignore_ascii_case("phone_open.json")) {
                sh.check_open();
            }
        }
        sh.dir.store(0, Ordering::SeqCst);
        unsafe {
            let _ = CloseHandle(h);
        }
        if !sh.stop.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

/// File names in a FILE_NOTIFY_INFORMATION chain.
pub fn notify_names(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + 12 <= bytes.len() {
        let rd = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as usize;
        let next = rd(off);
        let len = rd(off + 8);
        let start = off + 12;
        if start + len > bytes.len() {
            break;
        }
        let units: Vec<u16> = bytes[start..start + len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push(String::from_utf16_lossy(&units));
        if next == 0 {
            break;
        }
        off += next;
    }
    out
}
