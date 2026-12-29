//! widget.log: one line per event, "YYYY-MM-DD HH:MM:SS message", CRLF like the Python app.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

static FILE: Mutex<Option<File>> = Mutex::new(None);
static START: LazyLock<Instant> = LazyLock::new(Instant::now);
static LIMITER: LazyLock<Mutex<ErrorLimiter>> = LazyLock::new(|| Mutex::new(ErrorLimiter::new()));

/// Open the log for appending; a file past 1 MB is started fresh.
pub fn init(path: &Path) {
    let big = std::fs::metadata(path).map(|m| m.len() > 1_000_000).unwrap_or(false);
    let file = OpenOptions::new().create(true).append(!big).write(true).truncate(big).open(path);
    *FILE.lock().unwrap_or_else(|e| e.into_inner()) = file.ok();
}

pub fn log(msg: &str) {
    let line = format!("{} {msg}\r\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    let mut f = FILE.lock().unwrap_or_else(|e| e.into_inner());
    match f.as_mut() {
        Some(file) => {
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
        None => eprint!("{line}"),
    }
}

/// Seconds since the first call (a monotonic clock).
pub fn monotonic() -> f64 {
    START.elapsed().as_secs_f64()
}

/// The same error report at most once a minute: a bug in the redraw would otherwise write it
/// every frame and fill the disk.
pub struct ErrorLimiter {
    seen: HashMap<String, f64>,
}

impl ErrorLimiter {
    pub fn new() -> ErrorLimiter {
        ErrorLimiter { seen: HashMap::new() }
    }

    pub fn should_log(&mut self, text: &str, now: f64) -> bool {
        if now - self.seen.get(text).copied().unwrap_or(-1e9) <= 60.0 {
            return false;
        }
        if self.seen.len() > 50 {
            self.seen.clear();
        }
        self.seen.insert(text.to_string(), now);
        true
    }
}

impl Default for ErrorLimiter {
    fn default() -> Self {
        Self::new()
    }
}

pub fn log_error(text: &str) {
    let now = monotonic();
    if LIMITER.lock().unwrap_or_else(|e| e.into_inner()).should_log(text, now) {
        log(text);
    }
}
