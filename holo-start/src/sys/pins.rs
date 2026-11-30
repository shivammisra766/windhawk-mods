//! Pinned apps. Stored in paths::data_dir()/settings.json as `pins` (values are AppEntry::id).
//! First run (no settings.json / no `pins`): ZERO pins; the user pins apps himself (BUILD.md D9, updated
//! 2026-11-30: no fallback list).
//!
//! D9 finding (2026-11-30): start2.bin (StartMenuExperienceHost LocalState) is not decodable. Layout: a 16-byte
//! GUID, a second 16-byte GUID, an 8-byte FILETIME, a u32 payload length, then the payload, which is encrypted
//! (byte entropy 7.98 bits/byte, no UTF-16 or UTF-8 strings anywhere). The key lives inside the Start host and
//! is not documented, so Windows' pins cannot be imported reliably.
//! `start2_payload_is_plain()` keeps the probe so a future Windows that stops encrypting it is noticed.
use super::apps::AppEntry;

const FILE: &str = "settings.json";

/// The pins from settings.json (empty on first run). Ids whose app is not installed right now are left out of
/// the result but kept in the file (an app that is being updated comes back). Duplicates are dropped.
pub fn load(apps: &[AppEntry]) -> Vec<String> {
    let path = super::paths::data_dir().join(FILE);
    let ids = std::fs::read_to_string(&path).ok().and_then(|s| parse_pins(&s)).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    ids.into_iter().filter(|id| apps.iter().any(|a| &a.id == id) && seen.insert(id.clone())).collect()
}

/// `{"pins":[...]}` -> ids; None when the text is not an object with a string array `pins`.
pub fn parse_pins(text: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let arr = v.get("pins")?.as_array()?;
    Some(arr.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from).collect())
}

/// Save the pins into settings.json (other keys in the file are preserved; atomic temp + rename).
pub fn save(ids: &[String]) {
    let path = super::paths::data_dir().join(FILE);
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let text = merge_pins(&existing, ids);
    let _ = super::util::atomic_write(&path, text.as_bytes());
}

/// Put `ids` into the JSON object `existing` (or a new one) as `pins`, with `v: 1`.
pub fn merge_pins(existing: &str, ids: &[String]) -> String {
    let mut obj = match serde_json::from_str::<serde_json::Value>(existing) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    obj.entry("v").or_insert(serde_json::json!(1));
    obj.insert("pins".into(), serde_json::json!(ids));
    serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap_or_else(|_| "{}".into())
}

/// Probe for the D9 note: true if start2.bin's payload contains readable UTF-16 text (then a decoder is worth
/// writing). Today it is encrypted, so this returns false.
pub fn start2_payload_is_plain(bytes: &[u8]) -> bool {
    if bytes.len() < 44 {
        return false;
    }
    // Look for a run of 12+ printable ASCII UTF-16LE code units (an AUMID or path would have one), either alignment.
    (0..2).any(|off| {
        let mut run = 0;
        bytes[44 + off..].chunks_exact(2).any(|ch| {
            if ch[1] == 0 && (0x20..0x7f).contains(&ch[0]) {
                run += 1;
            } else {
                run = 0;
            }
            run >= 12
        })
    })
}
