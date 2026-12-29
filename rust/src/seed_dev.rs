//! First start of a dev build: it gets a copy of the real app's data.

use crate::log::log;
use crate::paths::AppPaths;
use serde_json::Value;
use std::fs;
use std::io;

/// Copy settings, stats, history and the last song, unless the dev folder already has settings.
/// Without the Spotify login (two apps must not share one: renewing it in one would log the other
/// out), the window position and its lock (it would open exactly on top of the real widget) and the volume to
/// restore. Lowering while talking, shortcuts and the alarm start switched off. The real folder is only read.
pub fn seed(real: &AppPaths, dev: &AppPaths) {
    if dev.config.exists() || !real.config.exists() {
        return;
    }
    if let Err(e) = copy(real, dev) {
        log(&format!("could not copy the data of the installed app: {e}"));
    }
}

fn copy(real: &AppPaths, dev: &AppPaths) -> io::Result<()> {
    let files = [
        (&real.stats, &dev.stats),
        (&real.stats_import, &dev.stats_import),
        (&real.history, &dev.history),
        (&real.last_track, &dev.last_track),
        (&real.last_art, &dev.last_art),
    ];
    for (from, to) in files.into_iter().filter(|(from, _)| from.exists()) {
        fs::copy(from, to)?;
    }
    let mut cfg: Value = serde_json::from_slice(&fs::read(&real.config)?)?;
    if let Some(cfg) = cfg.as_object_mut() {
        // two apps lowering the volume or asking for the same keys would get in each other's way
        for key in ["duck", "hotkeys"] {
            cfg.insert(key.into(), false.into());
        }
        if let Some(on) = cfg.get_mut("alarm").and_then(|a| a.get_mut("on")) {
            *on = false.into();
        }
        for key in ["refresh_token", "refresh_token_enc", "x", "y", "locked", "vol_restore"] {
            cfg.shift_remove(key);
        }
    }
    fs::write(&dev.config, cfg.to_string()) // last: its presence means the copy is complete
}
