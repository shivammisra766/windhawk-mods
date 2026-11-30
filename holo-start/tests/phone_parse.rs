//! Phone hub: island.json / apps.json parsing and the control-file format (fixtures only, no live folders).
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

use std::path::{Path, PathBuf};
use sys::phone::*;

fn fx(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)).unwrap()
}

fn tmp(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("holo-sys-{tag}-{}-{}", std::process::id(), sys_now()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn sys_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

const FIXTURE_TS: i64 = 1796053439244;
const LIVE_TS: i64 = FIXTURE_TS + 1000; // a "now" just after the fixture's ts

#[test]
fn live_sample_connected() {
    let full = parse_island_full(&fx("island-live.json"), LIVE_TS, &PhoneState::default()).unwrap();
    let s = &full.state;
    assert_eq!(s.link, Link::Connected);
    assert_eq!(s.name, "Nothing A015"); // from drives.mounts phone-android
    assert_eq!(s.battery, Some(32));
    assert!(!s.charging && !s.dnd);
    assert_eq!(s.call, CallState::Idle);
    assert_eq!(s.call_started_ms, None);
    assert_eq!(s.notifs.len(), 1);
    assert_eq!(s.notifs[0].app, "Gmail");
    assert!(s.notifs[0].can_reply);
    assert_eq!(s.notifs[0].ts_ms, 1796052598262);
    assert_eq!(full.ts, FIXTURE_TS);
    assert_eq!(s.last_seen_ms, Some(FIXTURE_TS));
    assert_eq!(full.apps_version, 0);
}

#[test]
fn stale_file_is_offline_but_fixture_mode_ignores_age() {
    let later = LIVE_TS + STALE_MS + 5_000;
    let s = parse_island(&fx("island-live.json"), later, &PhoneState::default()).unwrap();
    assert_eq!(s.link, Link::Offline);
    assert_eq!(s.battery, None);
    assert!(s.notifs.is_empty());
    assert_eq!(s.name, "Nothing A015");
    let q = parse_island(&fx("island-live.json"), 0, &PhoneState::default()).unwrap();
    assert_eq!(q.link, Link::Connected);
}

#[test]
fn call_ringing_then_active_keeps_start_time() {
    let r = parse_island(&fx("island-ringing.json"), LIVE_TS, &PhoneState::default()).unwrap();
    assert_eq!(r.call, CallState::Ringing);
    assert_eq!(r.caller, "Asha");
    assert_eq!(r.call_started_ms, None);
    let a = parse_island(&fx("island-active.json"), LIVE_TS + 100, &r).unwrap();
    assert_eq!(a.call, CallState::Active);
    assert_eq!(a.call_started_ms, Some(LIVE_TS + 100));
    let a2 = parse_island(&fx("island-active.json"), LIVE_TS + 9_000, &a).unwrap();
    assert_eq!(a2.call_started_ms, Some(LIVE_TS + 100), "start time survives re-reads");
    let idle = parse_island(&fx("island-live.json"), LIVE_TS + 10_000, &a2).unwrap();
    assert_eq!(idle.call, CallState::Idle);
    assert_eq!(idle.call_started_ms, None);
    assert_eq!(idle.caller, "");
}

#[test]
fn reconnecting_keeps_last_seen() {
    let c = parse_island(&fx("island-live.json"), LIVE_TS, &PhoneState::default()).unwrap();
    let r = parse_island(&fx("island-reconnecting.json"), LIVE_TS + 1, &c).unwrap();
    assert_eq!(r.link, Link::Reconnecting);
    assert_eq!(r.battery, None);
    assert!(r.notifs.is_empty());
    assert_eq!(r.last_seen_ms, c.last_seen_ms);
}

#[test]
fn no_phone_section_is_offline_with_drive_name() {
    let s = parse_island(&fx("island-nophone.json"), LIVE_TS, &PhoneState::default()).unwrap();
    assert_eq!(s.link, Link::Offline);
    assert_eq!(s.name, "Nothing A015");
}

#[test]
fn garbled_and_weird_inputs_are_safe() {
    assert!(parse_island(&fx("island-garbled.json"), LIVE_TS, &PhoneState::default()).is_none());
    assert!(parse_island("", LIVE_TS, &PhoneState::default()).is_none());
    assert!(parse_island("[1,2]", LIVE_TS, &PhoneState::default()).is_none());
    let prev = PhoneState { name: "Pixel".into(), ..Default::default() };
    let s = parse_island(&fx("island-weird.json"), LIVE_TS, &prev).unwrap();
    assert_eq!(s.link, Link::Offline); // "connected":"yes" is not a bool
    assert_eq!(s.name, "Pixel"); // no usable drive name -> previous name
    assert_eq!(s.call, CallState::Idle); // "call":"ringing" is not an object
    let s2 = parse_island(r#"{"ts":1,"phone":{}}"#, 0, &PhoneState::default()).unwrap();
    assert_eq!(s2.name, "Phone");
    // BOM tolerated
    assert!(parse_island(&format!("\u{feff}{}", fx("island-live.json")), 0, &PhoneState::default()).is_some());
}

#[test]
fn weird_notifs_are_filtered() {
    let txt = r#"{"ts":5,"phone":{"connected":true,"battery":150.4,"notifs":[{"key":5},{"nokey":1},"x",
        {"key":"k1","app":7,"title":null,"text":"a\u0007b","ts":"soon","canReply":"true"}]}}"#;
    let s = parse_island(txt, 0, &PhoneState::default()).unwrap();
    assert_eq!(s.battery, Some(100));
    assert_eq!(s.notifs.len(), 1);
    let n = &s.notifs[0];
    assert_eq!((n.key.as_str(), n.app.as_str(), n.title.as_str(), n.text.as_str()), ("k1", "", "", "ab"));
    assert_eq!(n.ts_ms, 0);
    assert!(!n.can_reply);
}

#[test]
fn apps_json_and_icon_names() {
    assert_eq!(icon_file_name("com.whatsapp"), "04a1f5ddc4e1c6d0f4b29c1a47e8f0db.png"); // = python sha256()[:32]
    let dir = tmp("apps");
    let icons = dir.join("icons");
    std::fs::create_dir_all(&icons).unwrap();
    std::fs::write(icons.join(icon_file_name("com.whatsapp")), b"\x89PNG").unwrap();
    std::fs::write(icons.join(icon_file_name("org.telegram.messenger")), b"\x89PNG").unwrap();
    let apps = parse_apps(&fx("apps.json"), &icons);
    let labels: Vec<_> = apps.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, ["WhatsApp", "Telegram", "No icon file"]);
    assert!(apps[0].icon_png.is_some());
    assert!(apps[1].icon_png.is_none(), "icon:false wins even if a file exists");
    assert!(apps[2].icon_png.is_none(), "missing file -> no icon");
    assert_eq!(parse_apps(r#"[{"pkg":"a.b","label":"AB"}]"#, &icons).len(), 1);
    assert!(parse_apps("garbage", &icons).is_empty());
    assert!(parse_apps(r#"{"apps":5}"#, &icons).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pkg_rule_matches_agent() {
    for ok in ["com.whatsapp", "a", "A_b.c9.d_"] {
        assert!(valid_pkg(ok), "{ok}");
    }
    let long = "a".repeat(129);
    for bad in ["", "9abc", "com..x", "com.x.", ".com", "com.wh atsapp", "com/x", long.as_str()] {
        assert!(!valid_pkg(bad), "{bad}");
    }
}

fn obj(a: PhoneAction) -> serde_json::Value {
    serde_json::from_str(&action_json(&a, 1_800_000_000_000, "00112233445566778899aabbccddeeff").unwrap()).unwrap()
}

#[test]
fn action_file_format() {
    let v = obj(PhoneAction::Dnd(true));
    assert_eq!(v["v"], 1);
    assert_eq!(v["ts"], 1_800_000_000_000i64);
    assert_eq!(v["nonce"], "00112233445566778899aabbccddeeff");
    assert_eq!(v["action"], "dnd");
    assert_eq!(v["on"], true);
    assert_eq!(obj(PhoneAction::Ring(false))["on"], false);
    assert_eq!(obj(PhoneAction::Ring(false))["action"], "ring");
    let d = obj(PhoneAction::Dismiss("0|com.wa|1|null|10".into()));
    assert_eq!((d["action"].as_str(), d["key"].as_str()), (Some("notif_dismiss"), Some("0|com.wa|1|null|10")));
    let r = obj(PhoneAction::Reply { key: "k".into(), text: "on my way\u{7}".into() });
    assert_eq!((r["action"].as_str(), r["text"].as_str()), (Some("notif_reply"), Some("on my way")));
    assert_eq!(obj(PhoneAction::Answer)["action"], "call_answer");
    assert_eq!(obj(PhoneAction::Reject)["action"], "call_reject");
    assert_eq!(obj(PhoneAction::End)["action"], "call_end");
    let o = obj(PhoneAction::OpenApp("com.whatsapp".into()));
    assert_eq!((o["action"].as_str(), o["pkg"].as_str()), (Some("app_launch"), Some("com.whatsapp")));
    let m = obj(PhoneAction::Mirror);
    assert_eq!((m["action"].as_str(), m["view"].as_str(), m["show"].as_bool()), (Some("panel_open"), Some("mirror"), Some(true)));
    let n = obj(PhoneAction::OpenNotif("k".into()));
    assert_eq!((n["view"].as_str(), n["show"].as_bool()), (Some("hub"), Some(true)));
    // no extra fields beyond the contract
    assert_eq!(obj(PhoneAction::End).as_object().unwrap().len(), 4);
    // invalid arguments are refused before anything is written
    assert!(action_json(&PhoneAction::Dismiss(String::new()), 1, "n").is_err());
    assert!(action_json(&PhoneAction::Reply { key: "k".into(), text: "  ".into() }, 1, "n").is_err());
    assert!(action_json(&PhoneAction::OpenApp("not a pkg".into()), 1, "n").is_err());
}

#[test]
fn write_action_atomic_with_fresh_nonce() {
    let root = tmp("act");
    assert_eq!(write_action(&root, &PhoneAction::Answer).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    let dir = root.join("control").join("phone");
    std::fs::create_dir_all(&dir).unwrap();
    let p1 = write_action(&root, &PhoneAction::Dnd(false)).unwrap();
    let p2 = write_action(&root, &PhoneAction::Dnd(false)).unwrap();
    assert_ne!(p1, p2);
    let names: Vec<String> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names.len(), 2, "no temp files left: {names:?}");
    let mut nonces = Vec::new();
    for p in [&p1, &p2] {
        let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(p.extension().unwrap(), "json");
        assert!(stem.len() == 16 && stem.chars().all(|c| c.is_ascii_hexdigit()));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let nonce = v["nonce"].as_str().unwrap().to_string();
        assert_eq!(nonce.len(), 32);
        assert!(nonce.chars().all(|c| c.is_ascii_hexdigit()));
        let age = sys_now() - v["ts"].as_i64().unwrap();
        assert!((0..5_000).contains(&age));
        nonces.push(nonce);
    }
    assert_ne!(nonces[0], nonces[1]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn notify_chain_parsing() {
    fn entry(name: &str, last: bool) -> Vec<u8> {
        let units: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let len = (12 + units.len() + 3) & !3;
        let mut v = Vec::new();
        v.extend_from_slice(&(if last { 0u32 } else { len as u32 }).to_le_bytes());
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&(units.len() as u32).to_le_bytes());
        v.extend_from_slice(&units);
        v.resize(len, 0);
        v
    }
    let mut b = entry(".abc.tmp", false);
    b.extend(entry("island.json", true));
    assert_eq!(notify_names(&b), [".abc.tmp", "island.json"]);
    assert!(notify_names(&[1, 2, 3]).is_empty());
}

#[test]
fn hub_watches_a_fixture_root() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let root = tmp("hub");
    let status = root.join("status");
    std::fs::create_dir_all(&status).unwrap();
    std::fs::create_dir_all(root.join("control").join("phone")).unwrap();
    let fresh = |file: &str| {
        let mut v: serde_json::Value = serde_json::from_str(&fx(file)).unwrap();
        v["ts"] = serde_json::json!(sys_now());
        v.to_string()
    };
    std::fs::write(status.join("island.json"), fresh("island-live.json")).unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let h2 = hits.clone();
    let hub = PhoneHub::start_at(root.clone(), Box::new(move || {
        h2.fetch_add(1, Ordering::SeqCst);
    }));
    assert_eq!(hub.state().link, Link::Connected);
    assert_eq!(hub.state().battery, Some(32));
    let before = hits.load(Ordering::SeqCst);
    // atomic replace, like the agent
    std::fs::write(status.join(".x.tmp"), fresh("island-ringing.json")).unwrap();
    std::fs::rename(status.join(".x.tmp"), status.join("island.json")).unwrap();
    let t0 = std::time::Instant::now();
    while hub.state().call != CallState::Ringing && t0.elapsed().as_secs() < 5 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(hub.state().call, CallState::Ringing);
    assert!(hits.load(Ordering::SeqCst) > before);
    hub.act(PhoneAction::Answer).unwrap();
    assert_eq!(std::fs::read_dir(root.join("control").join("phone")).unwrap().count(), 1);
    assert!(hub.apps().is_empty());
    drop(hub);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn fixture_hub_keeps_given_state() {
    let s = parse_island(&fx("island-ringing.json"), 0, &PhoneState::default()).unwrap();
    let hub = PhoneHub::fixture(s.clone(), vec![PhoneApp { pkg: "a.b".into(), label: "AB".into(), icon_png: None }]);
    assert_eq!(hub.state(), s);
    assert_eq!(hub.apps().len(), 1);
}
