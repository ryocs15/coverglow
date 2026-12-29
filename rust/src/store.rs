//! Data files (never lost: locked ones are retried, broken ones set aside) and the disposable cache.

use crate::log::log;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long to wait for a data file that another program (antivirus, backup) holds.
pub const LOCK_WAIT: Duration = Duration::from_secs(3);

/// Files that exist but couldn't be read: never overwritten in this run.
static UNREAD: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

#[derive(Debug)]
pub enum ReadError {
    Missing,
    Locked(io::Error),
    Io(io::Error),
    Broken(String),
}

fn unread() -> MutexGuard<'static, HashSet<PathBuf>> {
    UNREAD.lock().unwrap_or_else(|e| e.into_inner())
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = OsString::from(path);
    s.push(suffix);
    s.into()
}

pub fn read_json(path: &Path) -> Result<Value, ReadError> {
    read_json_wait(path, LOCK_WAIT)
}

pub fn read_json_wait(path: &Path, wait: Duration) -> Result<Value, ReadError> {
    let end = Instant::now() + wait;
    let bytes = loop {
        match fs::read(path) {
            Ok(b) => break b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ReadError::Missing),
            // access denied, sharing violation, lock violation
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                if Instant::now() >= end {
                    return Err(ReadError::Locked(e));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(ReadError::Io(e)),
        }
    };
    let data = serde_json::from_slice(&bytes).map_err(|e| ReadError::Broken(e.to_string()))?;
    unread().remove(path);
    Ok(data)
}

/// Write to a temp file first, then swap it in: an interrupted write leaves the old file intact.
pub fn save_text(path: &Path, text: &str) -> io::Result<()> {
    if unread().contains(path) {
        let msg = format!("{} could not be read at the start: not overwriting it", name(path));
        return Err(io::Error::other(msg));
    }
    let tmp = with_suffix(path, ".tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?; // data on disk before the swap: a power cut can't leave an empty file
    drop(f);
    fs::rename(&tmp, path)
}

/// A broken data file is renamed to .bad, not overwritten by the fresh defaults. One that only
/// couldn't be opened (locked) is fine: it stays, and this run doesn't write to it.
pub fn set_aside(path: &Path, e: &ReadError) {
    log(&format!("could not read {} {e:?}", name(path)));
    if matches!(e, ReadError::Broken(_)) {
        match fs::rename(path, with_suffix(path, ".bad")) {
            Ok(()) => return,
            Err(e2) => log(&format!("could not set it aside: {e2:?}")),
        }
    }
    unread().insert(path.to_path_buf());
}

/// Path of a cache file; named by a hash, so any title or URL is a safe file name.
pub fn cache_file(cache: &Path, kind: &str, key: &str) -> PathBuf {
    let hash = hex::encode(Sha1::digest(key.as_bytes()));
    cache.join(kind).join(&hash[..20])
}

/// Delete the oldest files of one cache kind beyond `keep`.
pub fn cache_trim(cache: &Path, kind: &str, keep: usize) {
    let Ok(dir) = fs::read_dir(cache.join(kind)) else { return };
    let mut files: Vec<_> = dir
        .flatten()
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(keep);
    for (_, path) in &files[..extra] {
        let _ = fs::remove_file(path);
    }
}

/// Parsed JSON cache file, or None if missing / broken (a cache is never worth an error).
pub fn cache_read(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Write bytes whole (temp file + rename) or not at all; a cache that can't be written is skipped.
pub fn cache_write(path: &Path, data: &[u8]) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = with_suffix(path, ".tmp");
    if fs::write(&tmp, data).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}
