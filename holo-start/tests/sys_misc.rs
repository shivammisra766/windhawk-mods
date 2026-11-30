//! Pins/settings, crash-loop guard, hand-off text, app helpers (pure parts; nothing live is touched).
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

use sys::apps::AppEntry;

fn app(name: &str, id: &str) -> AppEntry {
    AppEntry { name: name.into(), id: id.into(), target: None, packaged: false }
}

#[test]
fn settings_json_merge_and_parse() {
    let ids = vec!["a!App".to_string(), "b".to_string()];
    let t = sys::pins::merge_pins(r#"{"v":1,"theme":"dark","pins":["old"]}"#, &ids);
    let v: serde_json::Value = serde_json::from_str(&t).unwrap();
    assert_eq!(v["theme"], "dark", "unknown keys preserved");
    assert_eq!(sys::pins::parse_pins(&t).unwrap(), ids);
    let fresh = sys::pins::merge_pins("not json", &ids);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&fresh).unwrap()["v"], 1);
    assert!(sys::pins::parse_pins("{}").is_none());
    assert!(sys::pins::parse_pins(r#"{"pins":"x"}"#).is_none());
    assert_eq!(sys::pins::parse_pins(r#"{"pins":["a",5,"",null,"b"]}"#).unwrap(), ["a", "b"]);
}

#[test]
fn pins_load_save_roundtrip_in_temp_data_dir() {
    let dir = std::env::temp_dir().join(format!("holo-sys-pins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    sys::paths::set_data_dir(dir.clone());
    assert_eq!(sys::paths::data_dir(), dir);
    let apps = vec![app("Brave", "Brave"), app("Terminal", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"), app("Zed", "zed")];
    // first run -> zero pins (no fallback list, D9), nothing written yet
    assert!(sys::pins::load(&apps).is_empty());
    assert!(!dir.join("settings.json").exists());
    // user pins incl. an app that is not installed right now
    sys::pins::save(&["zed".into(), "gone.app".into(), "Brave".into(), "zed".into()]);
    assert_eq!(sys::pins::load(&apps), ["zed", "Brave"]);
    let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(raw.contains("gone.app"), "uninstalled pins stay in the file");
    // empty pin list stays empty
    sys::pins::save(&[]);
    assert!(sys::pins::load(&apps).is_empty());
    let leftovers = std::fs::read_dir(&dir).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count();
    assert_eq!(leftovers, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn start2_probe() {
    // Encrypted-looking payload: no UTF-16 text
    let mut enc = vec![0u8; 44];
    enc.extend((0..4000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8 | 0x80));
    assert!(!sys::pins::start2_payload_is_plain(&enc));
    // Plain AUMID in UTF-16 at an odd offset
    let mut plain = vec![0u8; 45];
    plain.extend("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".encode_utf16().flat_map(|u| u.to_le_bytes()));
    assert!(sys::pins::start2_payload_is_plain(&plain));
    assert!(!sys::pins::start2_payload_is_plain(&[0; 10]));
}

#[test]
fn crash_loop_guard() {
    use sys::life::{crash_loop, parse_stamps};
    let now = 1_000_000;
    assert!(!crash_loop(&[], now));
    assert!(!crash_loop(&[now - 1000, now - 2000], now));
    assert!(crash_loop(&[now - 1000, now - 2000, now - 59_000], now));
    assert!(!crash_loop(&[now - 1000, now - 2000, now - 61_000], now));
    assert!(!crash_loop(&[now + 5000, now + 6000, now + 7000], now), "future stamps (clock change) ignored");
    assert_eq!(parse_stamps("1\n x\n\n 3 \n-"), [1, 3]);
}

#[test]
fn places() {
    use sys::life::{place_target, Place};
    assert_eq!(place_target(Place::AccountSettings), "ms-settings:yourinfo");
    assert_eq!(place_target(Place::Settings), "ms-settings:");
    assert_eq!(place_target(Place::Downloads), "shell:Downloads");
    assert_eq!(place_target(Place::Documents), "shell:Personal");
}

#[test]
fn handoff_text() {
    use sys::handoff::{is_cmdpal_path, typed_units, unicode_inputs};
    assert_eq!(typed_units("ab\r\n\x1bc"), "abc".encode_utf16().collect::<Vec<_>>());
    let emoji = typed_units("a\u{1F600}");
    assert_eq!(emoji.len(), 3, "surrogate pair = two units");
    let i = unicode_inputs(&emoji);
    assert_eq!(i.len(), 6);
    unsafe {
        assert_eq!(i[0].Anonymous.ki.wScan, 'a' as u16);
        assert_eq!(i[0].Anonymous.ki.dwFlags.0, 4); // UNICODE
        assert_eq!(i[1].Anonymous.ki.dwFlags.0, 6); // UNICODE | KEYUP
        assert_eq!(i[0].Anonymous.ki.wVk.0, 0);
    }
    assert!(is_cmdpal_path(r"C:\Program Files\WindowsApps\Microsoft.CommandPalette_0.6\Microsoft.CmdPal.UI.exe"));
    assert!(is_cmdpal_path("microsoft.cmdpal.ui.EXE"));
    assert!(!is_cmdpal_path(r"C:\Windows\explorer.exe"));
    assert!(!is_cmdpal_path(r"C:\x\Microsoft.CmdPal.UI.exe.bak"));
}

#[test]
fn app_helpers() {
    use sys::apps::{file_target, fix_alpha, sort_apps};
    assert!(file_target(r"C:\Program Files\x.exe").is_some());
    assert!(file_target(r"\\server\share\x.exe").is_some());
    assert!(file_target("https://nodejs.org/").is_none());
    assert!(file_target("::{52205FD8-5DFB-447D-801A-D0B52F2E83E1}").is_none());
    assert!(file_target("").is_none());
    let mut v = vec![app("zed", "1"), app("Brave", "2"), app("brave", "0"), app("Ägypten", "3")];
    sort_apps(&mut v);
    let names: Vec<_> = v.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(names, ["0", "2", "1", "3"]);
    // no alpha at all -> opaque
    let mut px = vec![10, 20, 30, 0, 40, 50, 60, 0];
    fix_alpha(&mut px);
    assert_eq!(px, [10, 20, 30, 255, 40, 50, 60, 255]);
    // straight alpha -> premultiplied
    let mut px = vec![255, 255, 255, 128];
    fix_alpha(&mut px);
    assert_eq!(px, [128, 128, 128, 128]);
    // already premultiplied -> untouched
    let mut px = vec![100, 50, 0, 128, 0, 0, 0, 0];
    fix_alpha(&mut px);
    assert_eq!(px, [100, 50, 0, 128, 0, 0, 0, 0]);
}
