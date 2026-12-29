//! What Spotify is playing, where in the song it is, and the last song for when it is closed.

use crate::log::{log, log_error};
use crate::paths::AppPaths;
use crate::store::save_text;
use crate::widget::{Song, Track};
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::io;
use std::sync::Arc;

/// One answer of Windows' media service.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub shuffle: bool,
    /// 0 off, 1 this song, 2 the list.
    pub repeat: u8,
    /// Seconds.
    pub pos: f64,
    pub end: f64,
    /// When pos was right, in seconds since 1970.
    pub updated: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackState {
    /// Spotify is running.
    pub ok: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: u8,
    pub pos: f64,
    pub end: f64,
    pub updated: Option<f64>,
    /// The cover's picture file.
    pub art: Option<Arc<Vec<u8>>>,
    /// Another song, or its cover came; true in one snapshot only.
    pub art_changed: bool,
}

/// Turns the answers into a steady state.
#[derive(Default)]
pub struct Poller {
    state: TrackState,
    track: Option<(String, String, String)>,
    fails: u32,
}

impl Poller {
    pub fn new() -> Poller {
        Poller::default()
    }

    fn is_new(&self, r: &Reading) -> bool {
        self.track.as_ref().is_none_or(|(t, a, al)| (t, a, al) != (&r.title, &r.artist, &r.album))
    }

    /// Whether apply() would ask for the cover of this answer: for a new song, and as long as there
    /// is none (Spotify can deliver it after the title, on a slow network).
    pub fn wants_cover(&self, r: &Reading) -> bool {
        self.is_new(r) || self.state.art.is_none()
    }

    /// Ok(None): Spotify isn't running. cover is only asked when it may be new.
    pub fn apply(&mut self, answer: Result<Option<Reading>, String>, cover: impl FnOnce() -> Option<Vec<u8>>) {
        let r = match answer {
            Ok(r) => {
                self.fails = 0;
                r
            }
            Err(e) => {
                log_error(&format!("media error: {e}"));
                self.fails += 1;
                if self.fails >= 3 {
                    // one hiccup of Windows' media service isn't "Spotify closed"
                    self.state = TrackState::default();
                }
                return;
            }
        };
        let Some(r) = r else {
            (self.track, self.state) = (None, TrackState::default());
            return;
        };
        let (changed, wanted) = (self.is_new(&r), self.wants_cover(&r));
        self.track = Some((r.title.clone(), r.artist.clone(), r.album.clone()));
        let (mut art, mut art_changed) = (self.state.art.take(), self.state.art_changed);
        if wanted {
            art = cover().filter(|c| !c.is_empty()).map(Arc::new);
            art_changed |= changed || art.is_some();
        }
        self.state = TrackState {
            ok: true,
            title: r.title,
            artist: r.artist,
            album: r.album,
            playing: r.playing,
            shuffle: r.shuffle,
            repeat: r.repeat,
            pos: r.pos,
            end: r.end,
            updated: r.updated,
            art,
            art_changed,
        };
    }

    pub fn snapshot(&mut self) -> TrackState {
        let st = self.state.clone();
        self.state.art_changed = false;
        st
    }
}

/// The state as the widget shows it: clicks take effect at once, before Spotify confirms them.
/// `now` is the clock of log::monotonic, `utc` seconds since 1970.
#[derive(Default)]
pub struct Player {
    pub st: TrackState,
    pub last: Option<LastTrack>,
    seek: Option<(f64, f64)>,
    play: Option<(bool, f64)>,
    picked: Option<Picked>,
}

/// A song picked from the queue that Spotify still has to skip to.
struct Picked {
    title: String,
    artist: String,
    until: f64,
}

impl Player {
    pub fn new(st: TrackState, last: Option<LastTrack>) -> Player {
        Player { st, last, ..Player::default() }
    }

    /// Show this song until Spotify plays it, `skips` songs from now.
    pub fn pick(&mut self, title: &str, artist: &str, skips: usize, now: f64) {
        let until = now + 3.0 + 0.4 * skips as f64;
        self.picked = Some(Picked { title: title.into(), artist: artist.into(), until });
    }

    /// On the way to a picked song.
    pub fn skipping(&self) -> bool {
        self.picked.is_some()
    }

    /// Spotify's state as the app should take it: on the way to a picked song the covers of those
    /// in between don't count, and if it never gets there, the real one comes back.
    pub fn check(&mut self, mut st: TrackState, now: f64) -> TrackState {
        let Some(picked) = &self.picked else { return st };
        if st.ok && st.title == picked.title {
            self.picked = None;
        } else if !st.ok || now > picked.until {
            self.picked = None;
            st.art_changed = st.ok;
        } else {
            st.art_changed = false;
        }
        st
    }

    pub fn playing(&mut self, now: f64) -> bool {
        self.play = self.play.filter(|(_, since)| now - since < 1.5);
        self.play.map_or(self.st.playing, |(playing, _)| playing)
    }

    /// Position and length in seconds.
    pub fn position(&mut self, now: f64, utc: f64) -> (f64, f64) {
        if !self.st.ok {
            return self.last.as_ref().map_or((0.0, 0.0), |l| (l.pos, l.end)); // where it stopped
        }
        let playing = self.playing(now);
        let (mut pos, end) = (self.st.pos, self.st.end);
        if let Some(updated) = self.st.updated.filter(|_| self.st.playing) {
            pos += (utc - updated).max(0.0);
        }
        self.seek = self.seek.filter(|(_, since)| now - since < 2.5);
        if let Some((to, since)) = self.seek {
            pos = to + if playing { now - since } else { 0.0 };
        }
        (if end > 0.0 { pos.min(end) } else { pos }, end)
    }

    pub fn hold_seek(&mut self, to: f64, now: f64) {
        self.seek = Some((to, now));
    }

    pub fn hold_playing(&mut self, playing: bool, now: f64) {
        self.play = Some((playing, now));
    }

    /// The song to show: the playing one or, with Spotify closed, the last one.
    pub fn track(&self) -> Track<'_> {
        let st = &self.st;
        if let Some(p) = self.picked.as_ref().filter(|_| st.ok) {
            return Track::Live(Song { title: &p.title, artist: &p.artist, album: "" });
        }
        match &self.last {
            _ if st.ok => Track::Live(Song { title: &st.title, artist: &st.artist, album: &st.album }),
            Some(l) => Track::Offline(Song { title: &l.title, artist: &l.artist, album: &l.album }),
            None => Track::None,
        }
    }
}

/// last_track.json
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LastTrack {
    #[serde(deserialize_with = "or_default")]
    pub title: String,
    #[serde(deserialize_with = "or_default")]
    pub artist: String,
    #[serde(deserialize_with = "or_default")]
    pub album: String,
    #[serde(deserialize_with = "or_default")]
    pub pos: f64,
    #[serde(deserialize_with = "or_default")]
    pub end: f64,
    pub shuffle: Option<bool>,
    pub repeat: Option<u8>,
}

/// null counts as missing.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

/// The last song and its cover's picture file; None if there is none or the file is broken (it is
/// written again with the next song).
pub fn load_last(paths: &AppPaths) -> Option<(LastTrack, Option<Vec<u8>>)> {
    let last: LastTrack = serde_json::from_slice(&fs::read(&paths.last_track).ok()?).ok()?;
    (!last.title.is_empty()).then(|| (last, fs::read(&paths.last_art).ok()))
}

/// art: None leaves the cover file as it is, Some(None) removes it.
pub fn save_last(paths: &AppPaths, last: &LastTrack, art: Option<Option<&[u8]>>) {
    let save = || -> io::Result<()> {
        save_text(&paths.last_track, &serde_json::to_string(last)?)?;
        match art {
            Some(Some(bytes)) => fs::write(&paths.last_art, bytes),
            Some(None) if paths.last_art.exists() => fs::remove_file(&paths.last_art),
            _ => Ok(()),
        }
    };
    if let Err(e) = save() {
        log(&format!("could not save last track: {e}"));
    }
}
