//! Where the app keeps its data: D:\apps\HoloStart\data (BUILD.md D9). Created on demand.
//! Both roots can be overridden (QA modes: `--qa-pctracker <dir>`; tests: a temp data folder).
use std::path::PathBuf;
use std::sync::RwLock;

static DATA_OVERRIDE: RwLock<Option<PathBuf>> = RwLock::new(None);
static PCT_OVERRIDE: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn data_dir() -> std::path::PathBuf {
    let p = DATA_OVERRIDE
        .read()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| PathBuf::from(r"D:\apps\HoloStart\data"));
    let _ = std::fs::create_dir_all(&p);
    p
}
pub fn pctracker_dir() -> std::path::PathBuf {
    if let Some(p) = PCT_OVERRIDE.read().ok().and_then(|g| g.clone()) {
        return p;
    }
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("PCTracker")
}

/// Use `dir` instead of D:\apps\HoloStart\data (QA/tests). Call before anything reads data_dir().
pub fn set_data_dir(dir: PathBuf) {
    if let Ok(mut g) = DATA_OVERRIDE.write() {
        *g = Some(dir);
    }
}
/// Use `dir` instead of %LOCALAPPDATA%\PCTracker (QA `--qa-pctracker <dir>`). Call before PhoneHub::start.
pub fn set_pctracker_dir(dir: PathBuf) {
    if let Ok(mut g) = PCT_OVERRIDE.write() {
        *g = Some(dir);
    }
}
