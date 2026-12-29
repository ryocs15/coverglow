//! Recently played songs (history.json), the newest first.

use crate::draw::image::Rgb;
use crate::draw::scale::{Filter, resize};
use crate::log::log;
use crate::picture::jpeg;
use crate::store::{ReadError, read_json, save_text, set_aside};
use crate::widget::Song;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

const MAX: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Played {
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    /// When, in seconds since 1970.
    #[serde(default)]
    pub t: f64,
    /// A small cover, base64.
    #[serde(default)]
    pub art: Option<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

pub struct History {
    path: PathBuf,
    songs: Vec<Played>,
    version: u64,
}

impl History {
    pub fn load(path: &Path) -> History {
        let songs = match read_json(path) {
            Ok(Value::Array(all)) => all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
            Ok(_) => {
                set_aside(path, &ReadError::Broken("not a list".into()));
                Vec::new()
            }
            Err(ReadError::Missing) => Vec::new(),
            Err(e) => {
                set_aside(path, &e);
                Vec::new()
            }
        };
        let mut songs: Vec<Played> = songs;
        songs.retain(|s| !s.title.is_empty());
        songs.truncate(MAX);
        History { path: path.into(), songs, version: 0 }
    }

    /// A song began, or its cover came later.
    pub fn add(&mut self, song: Song, cover: Option<&Rgb>, now: f64) {
        let same = self.songs.first_mut().filter(|s| (s.title.as_str(), s.artist.as_str()) == (song.title, song.artist));
        if same.as_ref().is_some_and(|s| s.art.is_some() || cover.is_none()) {
            return;
        }
        let art = cover.and_then(|c| jpeg(&resize(c, 96, 96, Filter::Lanczos))).map(|data| STANDARD.encode(data));
        match same {
            Some(s) => s.art = art,
            None => {
                let [title, artist, album] = [song.title, song.artist, song.album].map(String::from);
                self.songs.insert(0, Played { title, artist, album, t: now, art, extra: Map::new() });
            }
        }
        self.songs.truncate(MAX);
        self.version += 1;
        let text = serde_json::to_string(&self.songs).map_err(std::io::Error::from);
        if let Err(e) = text.and_then(|t| save_text(&self.path, &t)) {
            log(&format!("could not save history: {e}"));
        }
    }

    /// All but the song on the screen (title, artist).
    pub fn others(&self, shown: Option<(&str, &str)>) -> Vec<&Played> {
        self.songs.iter().filter(|s| Some((s.title.as_str(), s.artist.as_str())) != shown).collect()
    }

    /// Another number: something changed.
    pub fn version(&self) -> u64 {
        self.version
    }
}
