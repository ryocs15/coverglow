//! A Spotify "Download your data" export turned into daily summaries (stats_import.json).

use crate::num::{py_round, py_round_to};
use crate::stats::Day;
use crate::store::{ReadError, parse_json, read_json, save_text, set_aside};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, Timelike, Utc};
use indexmap::{IndexMap, IndexSet};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportSummary {
    /// Listens in the chosen files.
    pub n: u64,
    pub hours: u64,
    pub first: String,
    pub last: String,
}

/// stats_import.json: artists and tracks are listed once, days refer to them by index.
#[derive(Default, Serialize, Deserialize)]
struct ImportFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    first: String,
    #[serde(default)]
    last: String,
    artists: IndexSet<String>,
    /// (title, artist index)
    tracks: IndexSet<(String, usize)>,
    days: IndexMap<String, RawDay>,
}

#[derive(Default, Serialize, Deserialize)]
struct RawDay {
    /// Seconds, plays, then seconds per artist, track and hour, and plays per track.
    s: f64,
    p: u64,
    a: IndexMap<usize, f64>,
    t: IndexMap<usize, f64>,
    #[serde(default)]
    h: IndexMap<String, f64>,
    #[serde(default)]
    c: IndexMap<usize, u64>,
}

impl ImportFile {
    /// (artist index, track index), added on first use.
    fn track_no(&mut self, title: &str, artist: &str) -> (usize, usize) {
        let a = self.artists.insert_full(artist.into()).0;
        (a, self.tracks.insert_full((title.into(), a)).0)
    }

    fn names(&self, track: usize) -> Option<(&str, &str)> {
        let (title, a) = self.tracks.get_index(track)?;
        Some((title, self.artists.get_index(*a)?))
    }
}

fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// Convert the export (zip or json files) and save it to `out`; None if it holds no music.
/// Supports both extended streaming history (ts, ms_played, master_metadata_*) and account data
/// (endTime, msPlayed, artistName, trackName). Only music is counted.
pub fn import_spotify_history(paths: &[PathBuf], out: &Path) -> io::Result<Option<ImportSummary>> {
    let mut file = ImportFile { version: 3, ..Default::default() };
    let mut seen = HashSet::new();
    let (mut n, mut total) = (0, 0.0);
    for p in plays(paths)? {
        // if account data + extended history are picked together the same play arrives twice;
        // it has the same length in both
        let minute = p.when.format("%Y-%m-%d %H:%M").to_string();
        if !seen.insert((minute, p.title.clone(), p.artist.clone(), p.ms.to_bits())) {
            continue;
        }
        let local = local_time(p.when);
        let sec = p.ms / 1000.0;
        let (a, t) = file.track_no(&p.title, &p.artist);
        let d = file.days.entry(local.format("%Y-%m-%d").to_string()).or_default();
        d.s += sec;
        *d.h.entry(local.hour().to_string()).or_default() += sec;
        if p.ms >= 30000.0 {
            // Spotify counts 30 s as a play
            d.p += 1;
            *d.c.entry(t).or_default() += 1;
        }
        *d.a.entry(a).or_default() += sec;
        *d.t.entry(t).or_default() += sec;
        n += 1;
        total += sec;
    }
    let (Some(first), Some(last)) = (file.days.keys().min(), file.days.keys().max()) else {
        return Ok(None);
    };
    let hours = py_round(total / 3600.0) as u64;
    let summary = ImportSummary { n, hours, first: first.clone(), last: last.clone() };
    for d in file.days.values_mut() {
        // keep the file small
        d.s = py_round_to(d.s, 1);
        let maps = d.a.values_mut().chain(d.t.values_mut()).chain(d.h.values_mut());
        maps.for_each(|v| *v = py_round_to(*v, 1));
    }
    merge_earlier_import(&mut file, out)?;
    file.first = file.days.keys().min().cloned().unwrap_or_default();
    file.last = file.days.keys().max().cloned().unwrap_or_default();
    save_text(out, &serde_json::to_string(&file)?)?;
    Ok(Some(summary))
}

/// The music in the chosen files; from a zip only its listening history.
fn plays(paths: &[PathBuf]) -> io::Result<Vec<Play>> {
    let mut out = Vec::new();
    let mut add = |bytes: &[u8]| -> io::Result<()> {
        if let Value::Array(items) = parse_json(bytes)? {
            for item in &items {
                out.extend(play(item)?); // not the whole entry: there can be 200,000
            }
        }
        Ok(())
    };
    for path in paths {
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            add(&fs::read(path)?)?;
            continue;
        }
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?).map_err(invalid)?;
        for i in 0..zip.len() {
            let mut member = zip.by_index(i).map_err(invalid)?;
            let Ok(name) = member.name() else { continue }; // not a file of Spotify's
            let base = name.rsplit(['/', '\\']).next().unwrap_or("");
            let history = ["Streaming_History_Audio", "StreamingHistory", "endsong"];
            if base.ends_with(".json") && history.iter().any(|h| base.starts_with(h)) {
                let mut bytes = Vec::new();
                member.read_to_end(&mut bytes)?;
                add(&bytes)?;
            }
        }
    }
    Ok(out)
}

/// Local time as Python's astimezone() gives it on Windows: today's time zone rules for every
/// year. chrono knows the historical ones (Turkey was UTC+2 in winter until 2016), which would
/// move old plays to another day than the days already in stats_import.json.
fn local_time(when: DateTime<Utc>) -> NaiveDateTime {
    unsafe extern "C" {
        /// The C runtime's struct tm: sec, min, hour, mday, mon, year, wday, yday, isdst.
        fn _localtime64_s(tm: *mut [i32; 9], time: *const i64) -> i32;
    }
    let mut tm = [0; 9];
    // SAFETY: both pointers are valid for the call, and [i32; 9] has the layout of struct tm.
    let ok = unsafe { _localtime64_s(&mut tm, &when.timestamp()) } == 0;
    let [sec, min, hour, day, month, year, ..] = tm;
    NaiveDate::from_ymd_opt(year + 1900, month as u32 + 1, day as u32)
        .and_then(|d| d.and_hms_opt(hour as u32, min as u32, sec as u32))
        .filter(|_| ok)
        .unwrap_or_else(|| when.with_timezone(&Local).naive_local())
}

struct Play {
    title: String,
    artist: String,
    ms: f64,
    when: DateTime<Utc>,
}

/// One listen; None for podcasts, audiobooks and incomplete records.
fn play(r: &Value) -> io::Result<Option<Play>> {
    let text = |key: &str| r[key].as_str().filter(|s| !s.is_empty());
    let extended = r.get("ts").is_some();
    let (title, artist, ms, stamp) = if extended {
        let (title, artist) = ("master_metadata_track_name", "master_metadata_album_artist_name");
        (text(title), text(artist), &r["ms_played"], text("ts"))
    } else {
        let podcast = text("podcastName").or(text("episodeName")).is_some();
        let title = text("trackName").filter(|_| !podcast);
        (title, text("artistName"), &r["msPlayed"], text("endTime"))
    };
    let ms = ms.as_f64().unwrap_or(0.0);
    let (Some(title), Some(artist), Some(stamp), true) = (title, artist, stamp, ms > 0.0) else {
        return Ok(None);
    };
    let when = if extended {
        DateTime::parse_from_rfc3339(stamp).map_err(invalid)?.to_utc()
    } else {
        NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H:%M").map_err(invalid)?.and_utc()
    };
    Ok(Some(Play { title: title.into(), artist: artist.into(), ms, when }))
}

/// Keep the days of an earlier import that the new files don't have, or have less of (the
/// one-year export after the full one must not delete the older years).
fn merge_earlier_import(file: &mut ImportFile, path: &Path) -> io::Result<()> {
    let old = match read_import(path) {
        Ok(old) => old,
        Err(ReadError::Missing) => return Ok(()),
        Err(ReadError::Locked(e) | ReadError::Io(e)) => return Err(e), // stops the import
        Err(e) => {
            set_aside(path, &e);
            return Ok(());
        }
    };
    let tracks: Vec<_> = (0..old.tracks.len())
        .filter_map(|t| old.names(t))
        .map(|(title, artist)| file.track_no(title, artist).1)
        .collect();
    let artists: Vec<_> =
        old.artists.iter().map(|a| file.artists.insert_full(a.clone()).0).collect();
    for (day, d) in old.days {
        if file.days.get(&day).is_none_or(|new| d.s > new.s) {
            let moved = RawDay {
                a: d.a.into_iter().map(|(k, v)| (artists[k], v)).collect(),
                t: d.t.into_iter().map(|(k, v)| (tracks[k], v)).collect(),
                c: d.c.into_iter().map(|(k, v)| (tracks[k], v)).collect(),
                ..d
            };
            file.days.insert(day, moved);
        }
    }
    Ok(())
}

/// The saved import; Broken also if an index points nowhere, so callers may index freely.
fn read_import(path: &Path) -> Result<ImportFile, ReadError> {
    let file: ImportFile =
        serde_json::from_value(read_json(path)?).map_err(|e| ReadError::Broken(e.to_string()))?;
    let (artists, tracks) = (file.artists.len(), file.tracks.len());
    let sound = file.tracks.iter().all(|(_, a)| *a < artists)
        && file.days.values().all(|d| {
            d.a.keys().all(|a| *a < artists) && d.t.keys().chain(d.c.keys()).all(|t| *t < tracks)
        });
    if sound { Ok(file) } else { Err(ReadError::Broken("an index points nowhere".into())) }
}

/// The imported days in the shape of the live stats; empty if nothing was imported.
pub fn load_imported_history(path: &Path) -> IndexMap<String, Day> {
    let file = match read_import(path) {
        Ok(file) => file,
        Err(e) => {
            if !matches!(e, ReadError::Missing) {
                set_aside(path, &e);
            }
            return IndexMap::new();
        }
    };
    let artist = |a: usize| file.artists[a].clone();
    let track = |t: usize| format!("{}\t{}", file.tracks[t].0, file.artists[file.tracks[t].1]);
    let named = |(day, d): (&String, &RawDay)| {
        let day_stats = Day {
            sec: d.s,
            plays: d.p,
            artists: d.a.iter().map(|(k, v)| (artist(*k), *v)).collect(),
            hours: d.h.clone(),
            tracks: d.t.iter().map(|(k, v)| (track(*k), *v)).collect(),
            counts: d.c.iter().map(|(k, v)| (track(*k), *v)).collect(),
            extra: Default::default(),
        };
        (day.clone(), day_stats)
    };
    file.days.iter().map(named).collect()
}
