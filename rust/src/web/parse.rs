//! Spotify's replies as our lists. Missing or odd parts are left out, never an error.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Rows of the queue that can be shown.
const QUEUE_ROWS: usize = 5;

/// A row of Up next, also as saved in cache/queue.json.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueueItem {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub sub: String,
    /// The cover.
    pub url: Option<String>,
    /// Seconds.
    pub dur: f64,
}

/// A row of Playlists, also as saved in cache/playlists.json.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub name: String,
    pub uri: String,
    pub sub: String,
    /// Songs in it.
    pub n: Option<u64>,
    pub url: Option<String>,
}

/// What Spotify says is playing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Current {
    pub name: String,
    /// None for podcasts and local files.
    pub id: Option<String>,
    pub artist_uri: Option<String>,
    pub album_uri: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub active: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn some_text(v: &Value) -> Option<String> {
    v.as_str().filter(|t| !t.is_empty()).map(String::from)
}

/// An address inside Spotify; it will be opened, so nothing else may pass.
fn uri(v: &Value) -> Option<String> {
    some_text(v).filter(|t| t.starts_with("spotify:"))
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}

/// Pictures with their widths, the smallest first; those without a width last.
fn pictures(v: &Value) -> Vec<(Option<u64>, &str)> {
    let mut out: Vec<_> = list(v).iter().filter_map(|i| Some((i["width"].as_u64(), i["url"].as_str()?))).collect();
    out.sort_by_key(|(w, _)| w.unwrap_or(9999));
    out
}

pub fn queue(reply: &Value) -> (Current, Vec<QueueItem>) {
    let now = &reply["currently_playing"];
    let is_track = now["type"].as_str().unwrap_or("track") == "track";
    let current = Current {
        name: text(&now["name"]),
        id: some_text(&now["id"]).filter(|_| is_track),
        artist_uri: uri(&now["artists"][0]["uri"]).or_else(|| uri(&now["show"]["uri"])),
        album_uri: uri(&now["album"]["uri"]),
    };
    let items = list(&reply["queue"]).iter().filter(|it| it.is_object()).take(QUEUE_ROWS).map(queue_item);
    (current, items.collect())
}

fn queue_item(it: &Value) -> QueueItem {
    let show = &it["show"];
    let (sub, pics) = if it["type"] == "episode" {
        let own = pictures(&it["images"]);
        (text(&show["name"]), if own.is_empty() { pictures(&show["images"]) } else { own })
    } else {
        (artists(it), pictures(&it["album"]["images"]))
    };
    // the 300 px one: it is also shown large at once when the row is picked
    let pic = pics.iter().find(|(w, _)| w.unwrap_or(0) >= 200).or(pics.last());
    QueueItem {
        id: some_text(&it["id"]),
        name: text(&it["name"]),
        sub,
        url: pic.map(|(_, url)| url.to_string()),
        dur: it["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
    }
}

pub fn playlists(reply: &Value) -> Vec<Playlist> {
    let playlist = |x: &Value| {
        // Spotify renamed "tracks" to "items" in 2026
        let songs = if x["items"].is_object() { &x["items"] } else { &x["tracks"] };
        Some(Playlist {
            uri: uri(&x["uri"])?,
            name: text(&x["name"]),
            sub: text(&x["owner"]["display_name"]),
            n: songs["total"].as_u64(),
            url: pictures(&x["images"]).first().map(|(_, url)| url.to_string()),
        })
    };
    list(&reply["items"]).iter().filter_map(playlist).collect()
}

/// A song from Spotify's search.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundSong {
    pub uri: String,
    pub name: String,
    pub artist: String,
    pub secs: f64,
    /// Address of the smallest one.
    pub cover: Option<String>,
}

fn artists(song: &Value) -> String {
    let names: Vec<_> = list(&song["artists"]).iter().map(|a| text(&a["name"])).collect();
    names.join(", ")
}

pub fn found_songs(reply: &Value) -> Vec<FoundSong> {
    let song = |s: &Value| {
        Some(FoundSong {
            uri: uri(&s["uri"])?,
            name: text(&s["name"]),
            artist: artists(s),
            secs: s["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
            cover: pictures(&s["album"]["images"]).first().map(|(_, url)| url.to_string()),
        })
    };
    list(&reply["tracks"]["items"]).iter().filter_map(song).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlbumKind {
    Album,
    Single,
    Compilation,
}

/// What Spotify tells about one song.
#[derive(Clone, Debug, PartialEq)]
pub struct SongInfo {
    /// Name and address inside Spotify.
    pub artists: Vec<(String, Option<String>)>,
    pub album: String,
    pub album_uri: Option<String>,
    pub kind: Option<AlbumKind>,
    /// A date, and whether it names a day: some are only a year.
    pub release: Option<(String, bool)>,
    pub secs: Option<f64>,
    /// Its number on the album, and of how many.
    pub track: Option<(u64, Option<u64>)>,
    pub disc: u64,
    pub explicit: bool,
    pub isrc: Option<String>,
}

/// The song, and the address of its largest cover.
pub fn song_info(reply: &Value) -> (SongInfo, Option<String>) {
    let album = &reply["album"];
    let info = SongInfo {
        artists: list(&reply["artists"]).iter().filter(|a| a.is_object()).map(|a| (text(&a["name"]), uri(&a["uri"]))).collect(),
        album: text(&album["name"]),
        album_uri: uri(&album["uri"]),
        kind: match album["album_type"].as_str() {
            Some("album") => Some(AlbumKind::Album),
            Some("single") => Some(AlbumKind::Single),
            Some("compilation") => Some(AlbumKind::Compilation),
            _ => None,
        },
        release: some_text(&album["release_date"]).map(|d| (d, album["release_date_precision"] == "day")),
        secs: reply["duration_ms"].as_f64().filter(|ms| *ms > 0.0).map(|ms| ms / 1000.0),
        track: reply["track_number"].as_u64().filter(|n| *n > 0).map(|n| (n, album["total_tracks"].as_u64())),
        disc: reply["disc_number"].as_u64().unwrap_or(1),
        explicit: reply["explicit"] == true,
        isrc: some_text(&reply["external_ids"]["isrc"]),
    };
    let pictures = pictures(&album["images"]);
    let largest = pictures.iter().max_by_key(|(w, _)| w.unwrap_or(0));
    (info, largest.map(|(_, url)| url.to_string()))
}

pub fn devices(reply: &Value) -> Vec<Device> {
    let device = |d: &Value| {
        Some(Device {
            id: some_text(&d["id"])?,
            name: some_text(&d["name"]).unwrap_or_else(|| "?".into()),
            kind: text(&d["type"]),
            active: d["is_active"] == true,
        })
    };
    list(&reply["devices"]).iter().filter_map(device).collect()
}
