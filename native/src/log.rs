//! One line per event, to stderr and to btt-native.log in the data folder.

use std::io::Write;

use parking_lot::Mutex;

static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub fn open() {
    let dir = btt_core::paths::get_cache_root();
    let _ = std::fs::create_dir_all(&dir);
    let file = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("btt-native.log"));
    *FILE.lock() = file.ok();
}

fn write(level: &str, area: &str, text: &str) {
    let line = format!("{} {level} [{area}] {text}", chrono_now());
    eprintln!("{line}");
    if let Some(f) = FILE.lock().as_mut() {
        let _ = writeln!(f, "{line}");
    }
}

fn chrono_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    format!("{secs:.3}")
}

pub fn info(area: &str, text: impl AsRef<str>) {
    write("INFO", area, text.as_ref());
}

pub fn warn(area: &str, text: impl AsRef<str>) {
    write("WARN", area, text.as_ref());
}

pub fn error(area: &str, text: impl AsRef<str>) {
    write("ERROR", area, text.as_ref());
}
