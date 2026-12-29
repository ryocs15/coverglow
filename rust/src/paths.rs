//! Where the app keeps its files. Dev builds use their own folder and mutex, so they can run next
//! to the installed app without touching its settings, stats or Spotify login.

use std::path::{Path, PathBuf};

#[cfg(feature = "real-data")]
pub const DATA_FOLDER: &str = "Coverglow";
#[cfg(feature = "real-data")]
pub const MUTEX_NAME: &str = "Local\\Coverglow";
#[cfg(not(feature = "real-data"))]
pub const DATA_FOLDER: &str = "Coverglow-dev";
#[cfg(not(feature = "real-data"))]
pub const MUTEX_NAME: &str = "Local\\Coverglow-dev";

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub dir: PathBuf,
    pub config: PathBuf,
    pub last_track: PathBuf,
    pub last_art: PathBuf,
    pub stats: PathBuf,
    pub stats_import: PathBuf,
    pub history: PathBuf,
    pub log: PathBuf,
    pub cache: PathBuf,
}

impl AppPaths {
    pub fn in_dir(dir: &Path) -> AppPaths {
        let f = |name: &str| dir.join(name);
        AppPaths {
            dir: dir.to_path_buf(),
            config: f("config.json"),
            last_track: f("last_track.json"),
            last_art: f("last_art.img"),
            stats: f("stats.json"),
            stats_import: f("stats_import.json"),
            history: f("history.json"),
            log: f("widget.log"),
            cache: f("cache"),
        }
    }

    /// %APPDATA%\<DATA_FOLDER>, created if missing.
    pub fn app() -> AppPaths {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join(DATA_FOLDER);
        let _ = std::fs::create_dir_all(&dir);
        AppPaths::in_dir(&dir)
    }
}
