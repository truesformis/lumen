//! Small local log file. The existing `eprintln!` diagnostics are mirrored
//! into `%APPDATA%\com.lumen.launcher\logs\lumen.log` through `elog!`, and
//! Settings → System → Open logs opens this folder. Logs stay on the PC.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", now.as_secs(), now.subsec_millis())
}

/// Create the log folder and log file. Keeps one previous file when the
/// current log grows past 2 MB.
pub fn init(log_dir: PathBuf) -> Option<PathBuf> {
    if fs::create_dir_all(&log_dir).is_err() {
        return None;
    }
    let path = log_dir.join("lumen.log");
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::rename(&path, log_dir.join("lumen.prev.log"));
        }
    }
    let _ = LOG_PATH.set(path.clone());
    append(&format!(
        "Lumen {} starting (pid {})",
        env!("CARGO_PKG_VERSION"),
        std::process::id()
    ));
    Some(path)
}

pub fn path() -> Option<PathBuf> {
    LOG_PATH.get().cloned()
}

pub fn append(message: &str) {
    let Some(path) = LOG_PATH.get() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {}", timestamp(), message.trim_end());
    }
}
