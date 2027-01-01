//! Listening stats: the live counter (stats.json) and the shape shared with the imported history.

use crate::log::{log, monotonic};
use crate::store::{ReadError, read_json, save_text, set_aside};
use chrono::{Local, Timelike};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

/// One day of listening. Tracks are keyed "title\tartist"; times are seconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub sec: f64,
    pub plays: u64,
    pub artists: IndexMap<String, f64>,
    /// By local hour, "0" to "23".
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub hours: IndexMap<String, f64>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub tracks: IndexMap<String, f64>,
    /// Plays per track.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub counts: IndexMap<String, u64>,
    /// Keys of a newer version: kept when saving.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StatsFile {
    pub days: IndexMap<String, Day>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Copy, Debug)]
pub struct TrackRef<'a> {
    pub title: &'a str,
    pub artist: &'a str,
}

/// The first of several artists, "" if none. Versions up to 2.1.0 counted songs under it, which cut
/// "Tyler, The Creator" too.
pub fn stat_artist(artist: &str) -> String {
    artist.split(", ").next().unwrap_or("").trim().to_string()
}

pub struct LiveStats {
    pub file: StatsFile,
    pub path: PathBuf,
    /// Time of the last tick, on the clock of log::monotonic.
    pub last_t: Option<f64>,
    pub saved_at: f64,
    /// Track key, seconds heard in a row, last position.
    pub heard: Option<(String, f64, Option<f64>)>,
    saving: Option<JoinHandle<()>>,
}

impl LiveStats {
    pub fn load(path: &Path) -> LiveStats {
        let parsed = read_json(path).and_then(|v| {
            serde_json::from_value(v).map_err(|e| ReadError::Broken(e.to_string()))
        });
        let file = parsed.unwrap_or_else(|e| {
            if !matches!(e, ReadError::Missing) {
                set_aside(path, &e);
            }
            StatsFile::default()
        });
        LiveStats {
            file,
            path: path.into(),
            last_t: None,
            saved_at: monotonic(),
            heard: None,
            saving: None,
        }
    }

    /// Today, local time.
    pub fn day(&mut self) -> &mut Day {
        let today = Local::now().format("%Y-%m-%d").to_string();
        self.file.days.entry(today).or_default()
    }

    /// Count the time since the last tick for the playing track (None: paused or no track).
    pub fn tick(&mut self, now: f64, playing: Option<TrackRef>, pos: Option<f64>) {
        let prev = self.last_t.replace(now);
        let (Some(prev), Some(track)) = (prev, playing) else { return };
        let delta = now - prev;
        if !(delta > 0.0 && delta < 5.0) {
            return; // skip big gaps after sleep / freeze
        }
        let artist = track.artist.trim().to_string(); // Spotify names only the main one, like the imported history
        let key = format!("{}\t{artist}", track.title);
        let mut new_play = false;
        if !track.title.is_empty() {
            let before = match &self.heard {
                // same song but back near the start (repeat one, or a rewind): a new play
                Some((k, sec, last)) if *k == key => {
                    let again = matches!((pos, last), (Some(pos), Some(last)) if pos < last - 10.0);
                    if again { 0.0 } else { *sec }
                }
                _ => 0.0,
            };
            // a play is 30 s, as in the imported history
            new_play = before < 30.0 && before + delta >= 30.0;
            self.heard = Some((key.clone(), before + delta, pos));
        }

        let day = self.day();
        day.sec += delta;
        *day.hours.entry(Local::now().hour().to_string()).or_default() += delta;
        day.plays += new_play as u64;
        if !artist.is_empty() {
            // no artist: counts for time only (as in the imported history)
            *day.artists.entry(artist).or_default() += delta;
            if !track.title.is_empty() {
                *day.tracks.entry(key.clone()).or_default() += delta;
            }
            if new_play {
                *day.counts.entry(key).or_default() += 1;
            }
        }
        if now - self.saved_at > 120.0 {
            self.save(false);
        }
    }

    /// wait = false (the periodic save): the text is made here, the disk write + fsync (slow once
    /// the file is big) runs in the background. Each save waits for the one before, so the newest
    /// data is written last.
    pub fn save(&mut self, wait: bool) {
        self.saved_at = monotonic();
        let text = serde_json::to_string(&self.file);
        let path = self.path.clone();
        let write = move || {
            let saved = text.map_err(std::io::Error::from).and_then(|t| save_text(&path, &t));
            if let Err(e) = saved {
                log(&format!("could not save stats: {e}"));
            }
        };
        if let Some(before) = self.saving.take() {
            let _ = before.join();
        }
        if wait {
            write();
        } else {
            self.saving = Some(std::thread::spawn(write));
        }
    }
}

/// One day's data: if live tracking and imported history overlap the bigger one wins (so the
/// same listen isn't counted twice).
pub fn stat_get<'a>(
    live: &'a IndexMap<String, Day>,
    imported: &'a IndexMap<String, Day>,
    key: &str,
) -> Option<&'a Day> {
    match (live.get(key), imported.get(key)) {
        (Some(a), Some(b)) => Some(if b.sec > a.sec { b } else { a }),
        (a, b) => a.or(b),
    }
}
