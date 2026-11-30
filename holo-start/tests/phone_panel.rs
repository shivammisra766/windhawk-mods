//! Round 2: panel ticket handshake (contract 3/4), phone_open.json (contract 6), key actions (R2-4), mirror origin
//! rules, hand-off API. Temp folders only; nothing touches the live PCTracker folder or the desktop.
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use sys::phone::*;

const NONCE: &str = "0123456789abcdef0123456789abcdef";
const FX_TS: i64 = 1764500000000;

fn fx(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn tmp_root(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("holo-sys2-{tag}-{}-{}", std::process::id(), now()));
    std::fs::create_dir_all(p.join("control").join("phone")).unwrap();
    std::fs::create_dir_all(p.join("status")).unwrap();
    p
}

fn write_atomic(path: &Path, text: &str) {
    let t = path.with_extension("tmp");
    std::fs::write(&t, text).unwrap();
    std::fs::rename(&t, path).unwrap();
}

/// Fake agent: waits for one control\phone file, returns its JSON.
fn wait_action(root: &Path) -> serde_json::Value {
    let dir = root.join("control").join("phone");
    for _ in 0..200 {
        if let Some(e) = std::fs::read_dir(&dir).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "json")) {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(e.path()).unwrap()).unwrap();
            std::fs::remove_file(e.path()).unwrap();
            return v;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no action file");
}

#[test]
fn ticket_parse_and_url() {
    let t = parse_panel_ticket(&fx("phone_panel.json"), NONCE, now()).unwrap();
    assert_eq!(t, PanelTicket { port: 51234, ticket: "Tk-9_x.Z~".into(), exp_ms: 4102444800000 });
    assert_eq!(panel_url(&t, PanelView::Mirror, Some("com.whatsapp")), "http://127.0.0.1:51234/open?t=Tk-9_x.Z~&view=mirror&bare=1&pkg=com.whatsapp");
    assert_eq!(panel_url(&t, PanelView::Hub, None), "http://127.0.0.1:51234/open?t=Tk-9_x.Z~");
    assert_eq!(panel_url(&t, PanelView::Mirror, Some("bad pkg&x")), "http://127.0.0.1:51234/open?t=Tk-9_x.Z~&view=mirror&bare=1");
    // another nonce, URL-unsafe ticket, expired, bad port, garbled
    assert!(parse_panel_ticket(&fx("phone_panel.json"), "ffff", now()).is_none());
    assert!(parse_panel_ticket(&fx("phone_panel.json"), "", now()).is_none());
    assert!(parse_panel_ticket(&fx("phone_panel-badticket.json"), NONCE, now()).is_none());
    assert!(parse_panel_ticket(&fx("phone_panel.json"), NONCE, 4102444800001).is_none());
    let bad_port = fx("phone_panel.json").replace("51234", "70000");
    assert!(parse_panel_ticket(&bad_port, NONCE, now()).is_none());
    assert!(parse_panel_ticket("{nope", NONCE, now()).is_none());
    // no exp field: accepted
    let no_exp = format!(r#"{{"v":1,"nonce":"{NONCE}","port":8080,"ticket":"abc"}}"#);
    assert_eq!(parse_panel_ticket(&no_exp, NONCE, now()).unwrap().port, 8080);
}

#[test]
fn phone_open_parse() {
    let o = parse_phone_open(&fx("phone_open-mirror.json"), FX_TS + 29_000).unwrap();
    assert_eq!(o, PhoneOpen { view: PanelView::Mirror, pkg: Some("com.whatsapp".into()) });
    assert_eq!(parse_phone_open(&fx("phone_open-hub.json"), FX_TS).unwrap(), PhoneOpen { view: PanelView::Hub, pkg: None });
    // unknown view -> hub, invalid pkg dropped
    assert_eq!(parse_phone_open(&fx("phone_open-odd.json"), FX_TS).unwrap(), PhoneOpen { view: PanelView::Hub, pkg: None });
    // stale (> 30 s), from the future (> 5 s), no ts, garbled
    assert!(parse_phone_open(&fx("phone_open-mirror.json"), FX_TS + 30_001).is_none());
    assert!(parse_phone_open(&fx("phone_open-mirror.json"), FX_TS - 6_000).is_none());
    assert!(parse_phone_open(r#"{"v":1,"view":"mirror"}"#, FX_TS).is_none());
    assert!(parse_phone_open("[1,2]", FX_TS).is_none());
    // now = 0 disables the age rule
    assert!(parse_phone_open(&fx("phone_open-mirror.json"), 0).is_some());
}

#[test]
fn key_actions() {
    for (k, s) in [
        (PhoneKey::Back, "back"),
        (PhoneKey::Home, "home"),
        (PhoneKey::Recents, "recents"),
        (PhoneKey::VolDown, "vol_down"),
        (PhoneKey::VolUp, "vol_up"),
    ] {
        let v: serde_json::Value = serde_json::from_str(&action_json(&PhoneAction::Key(k), 5, "n0").unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({"v":1,"ts":5,"nonce":"n0","action":"key","key":s}));
    }
}

#[test]
fn handshake_waits_for_own_nonce_and_deletes() {
    let root = tmp_root("hs");
    let r2 = root.clone();
    let agent = std::thread::spawn(move || {
        let a = wait_action(&r2);
        assert_eq!(a["action"], "panel_open");
        assert_eq!(a["view"], "mirror");
        assert_eq!(a["pkg"], "com.whatsapp");
        assert!(a.get("show").is_none(), "must not ask the agent to show anything");
        let nonce = a["nonce"].as_str().unwrap().to_string();
        assert!(nonce.len() >= 16);
        // someone else's answer first: must be left alone
        let panel = r2.join("status").join("phone_panel.json");
        write_atomic(&panel, r#"{"v":1,"nonce":"someone-else","port":1111,"ticket":"x"}"#);
        std::thread::sleep(Duration::from_millis(350));
        assert!(panel.is_file(), "a foreign answer was consumed");
        write_atomic(&panel, &format!(r#"{{"v":1,"nonce":"{nonce}","port":40123,"ticket":"T1","exp":{}}}"#, now() + 30_000));
    });
    let nonce = write_panel_open(&root, PanelView::Mirror, Some("com.whatsapp")).unwrap();
    let t = wait_panel_ticket(&root, &nonce, Duration::from_secs(5)).unwrap();
    agent.join().unwrap();
    assert_eq!((t.port, t.ticket.as_str()), (40123, "T1"));
    assert!(!root.join("status").join("phone_panel.json").exists(), "phone_panel.json not deleted");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn handshake_through_hub_and_timeout() {
    let root = tmp_root("hub");
    let hub = PhoneHub::start_at(root.clone(), Box::new(|| {}));
    let r2 = root.clone();
    let agent = std::thread::spawn(move || {
        let a = wait_action(&r2);
        let nonce = a["nonce"].as_str().unwrap().to_string();
        write_atomic(&r2.join("status").join("phone_panel.json"), &format!(r#"{{"v":1,"nonce":"{nonce}","port":40124,"ticket":"T2"}}"#));
    });
    let (tx, rx) = mpsc::channel();
    hub.request_panel(PanelView::Mirror, None, Box::new(move |r| tx.send(r).unwrap()));
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap(), "http://127.0.0.1:40124/open?t=T2&view=mirror&bare=1");
    agent.join().unwrap();
    // no agent: times out
    let nonce = write_panel_open(&root, PanelView::Hub, None).unwrap();
    let e = wait_panel_ticket(&root, &nonce, Duration::from_millis(300)).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
    // missing control\phone
    let empty = std::env::temp_dir().join(format!("holo-sys2-none-{}", now()));
    assert_eq!(write_panel_open(&empty, PanelView::Hub, None).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert_eq!(write_panel_open(&root, PanelView::Hub, Some("x y")).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
    drop(hub);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn phone_open_consumed_only_with_handler() {
    let root = tmp_root("open");
    let file = root.join("status").join("phone_open.json");
    // waiting before registration: left alone until on_open, then consumed
    write_atomic(&file, &format!(r#"{{"v":1,"ts":{},"view":"mirror","pkg":"com.example.app"}}"#, now()));
    let hub = PhoneHub::start_at(root.clone(), Box::new(|| {}));
    std::thread::sleep(Duration::from_millis(300));
    assert!(file.is_file(), "consumed without a handler");
    let (tx, rx) = mpsc::channel();
    hub.on_open(Box::new(move |o| tx.send(o).unwrap()));
    let o = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(o, PhoneOpen { view: PanelView::Mirror, pkg: Some("com.example.app".into()) });
    assert!(!file.exists());
    // live event through the watcher
    write_atomic(&file, &format!(r#"{{"v":1,"ts":{},"view":"hub"}}"#, now()));
    assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), PhoneOpen { view: PanelView::Hub, pkg: None });
    // stale: deleted, not reported
    write_atomic(&file, &format!(r#"{{"v":1,"ts":{},"view":"mirror"}}"#, now() - 60_000));
    assert!(rx.recv_timeout(Duration::from_millis(800)).is_err());
    assert!(!file.exists(), "stale request not deleted");
    drop(hub);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mirror_origin_rules() {
    use sys::mirror::{is_allowed, local_origin};
    assert_eq!(local_origin("http://127.0.0.1:51234/open?t=x").as_deref(), Some("http://127.0.0.1:51234"));
    assert_eq!(local_origin("HTTP://127.0.0.1:8080").as_deref(), Some("http://127.0.0.1:8080"));
    for bad in [
        "https://127.0.0.1:8080/",
        "http://127.0.0.1/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:070/",
        "http://127.0.0.1:65536/",
        "http://127.0.0.1:8080@evil.example/",
        "http://127.0.0.1:8080.evil.example/",
        "http://localhost:8080/",
        "http://127.0.0.2:8080/",
        "file:///C:/x",
        "data:text/html,hi",
    ] {
        assert!(local_origin(bad).is_none(), "{bad}");
        assert!(!is_allowed(bad, Some("http://127.0.0.1:8080")), "{bad}");
    }
    let o = Some("http://127.0.0.1:8080");
    assert!(is_allowed("http://127.0.0.1:8080/mirror#x", o));
    assert!(is_allowed("http://127.0.0.1:8080", o));
    assert!(!is_allowed("http://127.0.0.1:8081/", o));
    assert!(!is_allowed("http://127.0.0.1:8080/", None));
    assert!(is_allowed("about:blank", None));
    assert!(!is_allowed("about:srcdoc", o));
}

#[test]
fn handoff_extend_without_pending() {
    // Starting a real hand-off would open Command Palette on the desktop (D12): only the idle path is tested here.
    assert!(!sys::handoff::pending());
    assert!(!sys::handoff::extend("abc"));
    assert_eq!(sys::handoff::typed_units("a\tb\u{1F600}"), vec![97, 98, 0xD83D, 0xDE00]);
}
