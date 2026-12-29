#[path = "common/http.rs"]
mod http;

use coverglow::lyrics::{Line, Lyrics, LyricsState, line_at, parse, shift};
use coverglow::net::Request;
use coverglow::store::{cache_file, cache_read};
use http::*;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use tempfile::tempdir;

#[test]
fn lyrics_parse() {
    let got = parse("[00:01.50]a\n[01:00.00][00:30.00]b\nplain line");
    assert_eq!(got, [(1.5, "a".into()), (30.0, "b".into()), (60.0, "b".into())]);
}

#[test]
fn lyrics_match_python() {
    // tag lines, CRLF, lone \r and other line breaks, loose spacing, equal times
    let g: Value = serde_json::from_str(include_str!("golden/lyrics.json")).unwrap();
    for case in g.as_array().unwrap() {
        let want: Vec<(f64, String)> = serde_json::from_value(case[1].clone()).unwrap();
        assert_eq!(parse(case[0].as_str().unwrap()), want, "{}", case[0]);
    }
}

fn lyrics(dir: &Path, answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> (Lyrics, Arc<FakeHttp>) {
    let http = FakeHttp::new(answer);
    (Lyrics::new(http.clone(), dir.to_path_buf()), http)
}

fn state(l: &Lyrics) -> LyricsState {
    l.now().1.unwrap().state
}

fn loaded(l: &Lyrics) {
    until("the lyrics", || state(l) != LyricsState::Loading);
}

#[test]
fn lyrics_replies_match_python() {
    let g: Value = serde_json::from_str(include_str!("golden/lyrics_replies.json")).unwrap();
    for c in g.as_array().unwrap() {
        let (exact, search) = (c["exact"].clone(), c["search"].clone());
        let dir = tempdir().unwrap();
        let (l, http) = lyrics(dir.path(), move |r| match r.url.contains("/search?") {
            true => ok(search.clone()),
            false if exact.is_null() => status(404),
            false => ok(exact.clone()),
        });
        let song = |i: usize| c["song"][i].as_str().unwrap();
        l.request(song(0), song(1), song(2), c["song"][3].as_f64().unwrap(), 0.0);
        loaded(&l);
        let found = l.now().1.unwrap();
        let name = match found.state {
            LyricsState::Ok => "ok",
            LyricsState::None => "none",
            LyricsState::Instrumental => "instr",
            other => panic!("{other:?}"),
        };
        assert_eq!(json!([name, found.synced, *found.lines]), json!([c["state"], c["synced"], c["lines"]]));
        let asked: Vec<_> = http.seen.lock().unwrap().iter().map(|(_, url, _)| url.replace("https://lrclib.net/api", "")).collect();
        assert_eq!(json!(asked), c["asked"]);
        // the same again from the disk; missing lyrics are not kept: lrclib may add them
        let file = cache_file(dir.path(), "lyrics", &format!("{}\t{}", song(0), song(1)));
        assert_eq!(cache_read(&file), (name != "none").then(|| json!([c["state"], c["synced"], c["lines"]])));
    }
}

#[test]
fn lyrics_come_from_disk_without_internet() {
    let dir = tempdir().unwrap();
    let (l, _) = lyrics(dir.path(), |_| ok(json!({"syncedLyrics": "[00:01.00]Hello\n[00:02.50]World"})));
    l.request("T", "A", "", 0.0, 0.0);
    loaded(&l);
    let (l, http) = lyrics(dir.path(), |_| dropped());
    l.request("T", "A", "", 0.0, 0.0);
    let found = l.now().1.unwrap();
    assert_eq!(*found.lines, [(Some(1.0), "Hello".to_string()), (Some(2.5), "World".to_string())]);
    assert_eq!(http.count(""), 0);
    // errors are never saved
    l.request("X", "A", "", 0.0, 0.0);
    loaded(&l);
    assert!(!cache_file(dir.path(), "lyrics", "X\tA").exists());
}

#[test]
fn lyrics_say_offline_on_a_dropped_connection_and_try_again() {
    let dir = tempdir().unwrap();
    let up = Arc::new(AtomicBool::new(false));
    let is_up = up.clone();
    let (l, http) = lyrics(dir.path(), move |_| if is_up.load(Relaxed) { ok(json!({"plainLyrics": "la"})) } else { dropped() });
    l.request("T", "A", "", 0.0, 100.0);
    loaded(&l);
    assert_eq!(state(&l), LyricsState::Offline);
    up.store(true, Relaxed);
    let asked = http.count("");
    l.request("T", "A", "", 0.0, 119.0);
    assert_eq!((state(&l), http.count("")), (LyricsState::Offline, asked));
    l.request("T", "A", "", 0.0, 125.0);
    loaded(&l);
    assert_eq!(state(&l), LyricsState::Ok);
    let version = l.version();
    l.request("T", "A", "", 0.0, 500.0);
    assert_eq!(l.version(), version); // done
    // a real error still says so
    let (l, _) = lyrics(dir.path(), |_| Ok(b"<html>".to_vec()));
    l.request("U", "A", "", 0.0, 0.0);
    loaded(&l);
    assert_eq!(state(&l), LyricsState::Failed);
}

#[test]
fn a_late_reply_for_the_last_song_is_not_shown() {
    let dir = tempdir().unwrap();
    let (l, _) = lyrics(dir.path(), |r| {
        let first = r.url.contains("First");
        std::thread::sleep(Duration::from_millis(if first { 150 } else { 10 }));
        ok(json!({"plainLyrics": if first { "first" } else { "second" }}))
    });
    l.request("First", "A", "", 0.0, 0.0);
    l.request("Second", "A", "", 0.0, 0.0);
    std::thread::sleep(Duration::from_millis(300));
    let (key, found) = l.now();
    assert_eq!((key.as_deref(), found.unwrap().lines[0].1.as_str()), (Some("Second\tA"), "second"));
    l.request("First", "A", "", 0.0, 0.0); // kept all the same
    assert_eq!(l.now().1.unwrap().lines[0].1, "first");
}

#[test]
fn the_current_line_and_its_timing() {
    let lines: Vec<Line> = [0.0, 10.0].map(|t| (Some(t), String::new())).into();
    let at = |pos, off| line_at(&lines, pos, off);
    assert_eq!([at(10.0, 0.0), at(9.75, 0.0), at(9.7, 0.0), at(10.0, 0.5)], [Some(1), Some(1), Some(0), Some(0)]);
    assert_eq!((at(0.0, 1.0), line_at(&[(None, "x".into())], 5.0, 0.0)), (None, None));
    assert_eq!([shift(0.0, 0.25), shift(0.25, 0.25), shift(-29.9, -0.25), shift(4.0, 0.0)], [0.25, 0.5, -30.0, 0.0]);
}
