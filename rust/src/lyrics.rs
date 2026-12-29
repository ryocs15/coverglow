//! Lyrics from lrclib.net, line by line with their times (LRC text) if there are any.

use crate::log::log;
use crate::net::{Http, NetError, Request, query, read};
use crate::num::{py_round, py_round_to};
use crate::store::{cache_file, cache_read, cache_trim, cache_write};
use crate::update::APP_VERSION;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

/// The line breaks of Python's str.splitlines.
const BREAKS: [char; 10] = [
    '\n', '\r', '\u{0b}', '\u{0c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// "[mm:ss.xx]text" lines to (seconds, text), sorted by time. A line may have several stamps;
/// lines without one ("[ar:Name]", plain text) are skipped.
pub fn parse(text: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for mut rest in text.split(BREAKS) {
        let mut stamps = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            rest = after;
            let Some(t) = seconds(tag) else { break };
            stamps.push(t);
        }
        out.extend(stamps.into_iter().map(|t| (t, rest.trim().to_string())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn seconds(tag: &str) -> Option<f64> {
    let (min, sec) = tag.split_once(':')?;
    let sec: f64 = sec.trim().parse().ok()?;
    Some(min.trim().parse::<i64>().ok()? as f64 * 60.0 + sec)
}

/// Python's str.splitlines.
fn split_lines(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let text = text.strip_suffix(BREAKS).unwrap_or(&text);
    text.split(BREAKS).map(String::from).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LyricsState {
    Loading,
    Ok,
    None,
    Instrumental,
    Failed,
    Offline,
}

impl LyricsState {
    /// The name in the cache files; those without one are not saved.
    fn saved_as(self) -> Option<&'static str> {
        match self {
            LyricsState::Ok => Some("ok"),
            LyricsState::Instrumental => Some("instr"),
            _ => None, // lrclib may add missing lyrics later
        }
    }
}

/// A line and when it is sung.
pub type Line = (Option<f64>, String);

#[derive(Clone, Debug)]
pub struct Found {
    pub state: LyricsState,
    /// The lines have times.
    pub synced: bool,
    pub lines: Arc<Vec<Line>>,
}

impl Found {
    fn new(state: LyricsState, synced: bool, lines: Vec<Line>) -> Found {
        Found { state, synced, lines: Arc::new(lines) }
    }

    fn empty(state: LyricsState) -> Found {
        Found::new(state, false, Vec::new())
    }
}

#[derive(Default)]
struct State {
    /// Title, tab, artist.
    key: Option<String>,
    now: Option<Found>,
    version: u64,
    /// After an error: ask again then.
    retry_at: Option<f64>,
    known: HashMap<String, Found>,
}

struct Shared {
    http: Arc<dyn Http>,
    cache: PathBuf,
    state: Mutex<State>,
}

/// The lyrics of the playing song.
pub struct Lyrics(Arc<Shared>);

impl Lyrics {
    pub fn new(http: Arc<dyn Http>, cache: PathBuf) -> Lyrics {
        Lyrics(Arc::new(Shared { http, cache, state: Mutex::default() }))
    }

    /// Another number: something changed.
    pub fn version(&self) -> u64 {
        self.0.state().version
    }

    /// The song they belong to (title, tab, artist) and the lyrics.
    pub fn now(&self) -> (Option<String>, Option<Found>) {
        let s = self.0.state();
        (s.key.clone(), s.now.clone())
    }

    /// Get the lyrics of this song, if that isn't done yet; for every tick they are on the screen.
    pub fn request(&self, title: &str, artist: &str, album: &str, dur: f64, now: f64) {
        if title.is_empty() {
            return;
        }
        let key = format!("{title}\t{artist}");
        let mut s = self.0.state();
        if s.key.as_ref() == Some(&key) && s.retry_at.is_none_or(|t| now < t) {
            return;
        }
        s.key = Some(key.clone());
        s.retry_at = None;
        if !s.known.contains_key(&key)
            && let Some(saved) = self.0.saved(&key)
        {
            s.known.insert(key.clone(), saved);
        }
        let known = s.known.get(&key).cloned();
        let ask = known.is_none();
        s.now = Some(known.unwrap_or(Found::empty(LyricsState::Loading)));
        s.version += 1;
        drop(s);
        if ask {
            let (shared, artist) = (self.0.clone(), artist.split(", ").next().unwrap_or("").to_string());
            let (title, album) = (title.to_string(), album.to_string());
            thread::spawn(move || {
                let started = Instant::now();
                let result = shared.fetch(&title, &artist, &album, dur);
                shared.finish(key, result, now + started.elapsed().as_secs_f64());
            });
        }
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn saved(&self, key: &str) -> Option<Found> {
        let v = cache_read(&cache_file(&self.cache, "lyrics", key))?;
        let states = [LyricsState::Ok, LyricsState::Instrumental];
        let state = states.into_iter().find(|s| v[0].as_str() == s.saved_as())?;
        Some(Found::new(state, v[1].as_bool()?, serde_json::from_value(v[2].clone()).ok()?))
    }

    fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value, NetError> {
        let agent = format!("Coverglow/{APP_VERSION} (+https://github.com/ryocs15/coverglow)");
        let request = Request {
            headers: vec![("User-Agent", agent)],
            timeout: Duration::from_secs(12),
            ..Request::get(format!("https://lrclib.net/api{path}?{}", query(params)))
        };
        let raw = read(&*self.http, &request)?;
        serde_json::from_slice(&raw).map_err(|e| NetError::Other(format!("unexpected reply: {e}")))
    }

    fn fetch(&self, title: &str, artist: &str, album: &str, dur: f64) -> Result<Found, NetError> {
        let seconds = py_round(dur).to_string();
        let mut params = vec![("track_name", title), ("artist_name", artist)];
        if !album.is_empty() {
            params.push(("album_name", album));
        }
        if dur > 0.0 {
            params.push(("duration", &seconds));
        }
        let has = |v: &Value, key: &str| v[key].as_str().is_some_and(|t| !t.is_empty());
        let song = match self.get("/get", &params) {
            Err(NetError::Status { code: 404, .. }) => {
                let found = self.get("/search", &params[..2])?;
                let all = found.as_array().map_or(&[][..], |a| a);
                all.iter().find(|f| has(f, "syncedLyrics")).or(all.first()).cloned().unwrap_or_default()
            }
            other => other?,
        };
        let text = |key: &str| song[key].as_str().unwrap_or_default();
        Ok(if song["instrumental"] == true {
            Found::empty(LyricsState::Instrumental)
        } else if has(&song, "syncedLyrics") {
            let lines = parse(text("syncedLyrics")).into_iter().map(|(t, line)| (Some(t), line));
            Found::new(LyricsState::Ok, true, lines.collect())
        } else if has(&song, "plainLyrics") {
            let lines = split_lines(text("plainLyrics")).into_iter().map(|line| (None, line.trim().to_string()));
            Found::new(LyricsState::Ok, false, lines.collect())
        } else {
            Found::empty(LyricsState::None)
        })
    }

    fn finish(&self, key: String, result: Result<Found, NetError>, now: f64) {
        let mut retry_at = None;
        let found = match result {
            Ok(found) => {
                if let Some(name) = found.state.saved_as() {
                    let file = json!([name, found.synced, *found.lines]);
                    cache_write(&cache_file(&self.cache, "lyrics", &key), file.to_string().as_bytes());
                    cache_trim(&self.cache, "lyrics", 500);
                }
                found
            }
            Err(e) => {
                retry_at = Some(now + 20.0);
                if e.is_transient() {
                    Found::empty(LyricsState::Offline)
                } else {
                    log(&format!("could not fetch lyrics: {e}"));
                    Found::empty(LyricsState::Failed)
                }
            }
        };
        let mut s = self.state();
        if retry_at.is_none() {
            if s.known.len() > 60 {
                s.known.clear();
            }
            s.known.insert(key.clone(), found.clone());
        }
        if s.key.as_ref() == Some(&key) {
            s.now = Some(found);
            s.retry_at = retry_at;
            s.version += 1;
        }
    }
}

/// The line being sung at `pos` seconds, for lines with times; `offset`: they come that much later.
pub fn line_at(lines: &[Line], pos: f64, offset: f64) -> Option<usize> {
    let pos = pos + 0.25 - offset;
    lines.partition_point(|(t, _)| t.is_some_and(|t| t <= pos)).checked_sub(1)
}

/// The user's timing of a song after one more step; a step of 0 resets it.
pub fn shift(offset: f64, step: f64) -> f64 {
    if step == 0.0 { 0.0 } else { py_round_to(offset + step, 2).clamp(-30.0, 30.0) }
}
