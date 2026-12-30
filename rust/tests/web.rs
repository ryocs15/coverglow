#[path = "common/http.rs"]
mod http;

use coverglow::config::Config;
use base64::{Engine, engine::general_purpose::STANDARD};
use coverglow::net::{Method, NetError, Request};
use coverglow::store::{cache_file, cache_read};
use coverglow::web::{AlbumKind, SongInfo, Devices, ListError, Session, Web, WebError, devices, found_songs, playlists, queue};
use http::*;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};
use tempfile::tempdir;

#[test]
fn the_search_asks_for_8_songs() {
    let dir = tempdir().unwrap();
    let http = FakeHttp::new(|r| match r.url.as_str() {
        _ if is_token(r) => token(),
        "https://api.spotify.com/v1/search?q=a+%26+%C5%9F&type=track&limit=8" => {
            let images = json!([{"width": 640, "url": "https://i.scdn.co/big"}, {"width": 64, "url": "https://i.scdn.co/small"}]);
            let full = json!({"uri": "spotify:track:1", "name": "N", "artists": [{"name": "A"}, {"name": "B"}], "duration_ms": 61500, "album": {"images": images}});
            // odd_replies_do_not_stop_the_search
            ok(json!({"tracks": {"items": [null, full, {"uri": "spotify:track:2", "artists": null, "album": null}, {"name": "no uri"},
                {"uri": "https://bad.example", "name": "X"}, 7]}}))
        }
        "https://i.scdn.co/small" => Ok(fs::read("../icon.png").unwrap()),
        other => panic!("{other}"),
    });
    let web = Web::new(logged_in(dir.path()), http, dir.path().join("cache"));
    let found = web.search("a & ş").unwrap();
    let all: Vec<_> = found.iter().map(|(s, img)| (&s.uri[..], &s.name[..], &s.artist[..], s.secs, img.is_some())).collect();
    assert_eq!(all, [("spotify:track:1", "N", "A, B", 61.5, true), ("spotify:track:2", "", "", 0.0, false)]);
    for odd in [json!(null), json!([]), json!({"tracks": null}), json!({"tracks": {"items": {}}})] {
        assert!(found_songs(&odd).is_empty());
    }
}

#[test]
fn the_details_of_a_song() {
    let dir = tempdir().unwrap();
    let http = FakeHttp::new(|r| match r.url.as_str() {
        _ if is_token(r) => token(),
        "https://api.spotify.com/v1/tracks/1" => {
            let images = json!([{"width": 300, "url": "https://i.scdn.co/small"}, {"width": 640, "url": "https://i.scdn.co/big"}, {"url": "https://i.scdn.co/odd"}]);
            ok(json!({"name": "N", "artists": [{"name": "A", "uri": "spotify:artist:a"}, null, {"name": "B", "uri": "https://bad.example"}],
                "album": {"name": "L", "uri": "spotify:album:l", "album_type": "compilation", "release_date": "2025-03", "release_date_precision": "month",
                    "total_tracks": 12, "images": images},
                "duration_ms": 61000, "track_number": 3, "disc_number": 2, "explicit": true, "external_ids": {"isrc": "X1"}}))
        }
        "https://api.spotify.com/v1/tracks/2" => ok(json!({"album": {"images": [{"width": 9, "url": "https://i.scdn.co/broken"}]}, "track_number": 0})),
        "https://i.scdn.co/big" => Ok(fs::read("../icon.png").unwrap()),
        "https://i.scdn.co/broken" => status(404),
        _ => ok(json!("odd")),
    });
    let web = Web::new(logged_in(dir.path()), http, dir.path().join("cache"));
    let (info, cover) = web.track("1").unwrap();
    assert!(cover.is_some());
    let want = SongInfo {
        artists: vec![("A".into(), Some("spotify:artist:a".into())), ("B".into(), None)],
        album: "L".into(),
        album_uri: Some("spotify:album:l".into()),
        kind: Some(AlbumKind::Compilation),
        release: Some(("2025-03".into(), false)),
        secs: Some(61.0),
        track: Some((3, Some(12))),
        disc: 2,
        explicit: true,
        isrc: Some("X1".into()),
    };
    assert_eq!(info, want);
    let (info, cover) = web.track("2").unwrap();
    assert!(cover.is_none() && info.track.is_none() && info.release.is_none() && info.kind.is_none() && !info.explicit);
    assert!(web.track("3").is_err());
}

#[test]
fn a_song_is_queued_once() {
    let dir = tempdir().unwrap();
    let http = FakeHttp::new(|r| {
        if is_token(r) {
            return token();
        }
        assert!(r.once); // the real one repeats nothing that was sent already
        Err(NetError::Dropped { sent: true, why: "cut off".into() })
    });
    let web = Web::new(logged_in(dir.path()), http.clone(), dir.path().join("cache"));
    assert!(web.queue_song("spotify:track:1").is_err());
    assert_eq!(http.count("queue?uri=spotify%3Atrack%3A1"), 1);
}

fn sent_token(body: &str) -> String {
    body.split('&').find_map(|p| p.strip_prefix("refresh_token=")).unwrap().into()
}

#[test]
fn parallel_token_refresh_keeps_the_rotated_token() {
    let dir = tempdir().unwrap();
    let cfg = logged_in(dir.path());
    let http = FakeHttp::new(|r| {
        if !is_token(r) {
            return ok(json!({}));
        }
        thread::sleep(Duration::from_millis(50));
        match sent_token(&String::from_utf8_lossy(&r.body)).as_str() {
            "rt1" => ok(json!({"access_token": "a", "expires_in": 3600, "refresh_token": "rt2"})),
            _ => status(400), // Spotify rotates: the old token works once
        }
    });
    let s = Arc::new(Session::new(cfg.clone(), http.clone()));
    let calls: Vec<_> = (0..3).map(|_| s.clone()).map(|s| thread::spawn(move || s.call(Method::Get, "/me", None).is_ok())).collect();
    assert!(calls.into_iter().all(|t| t.join().unwrap()));
    assert_eq!(http.count("api/token"), 1);
    // saved, so that a killed app still has the new one
    let saved = Config::load(&dir.path().join("config.json"));
    assert_eq!(saved.get("refresh_token"), Some("rt2".into()));
}

#[test]
fn refused_token_is_not_deleted_if_a_newer_one_was_saved() {
    let dir = tempdir().unwrap();
    let cfg = logged_in(dir.path());
    let theirs = cfg.clone();
    // a reconnect saves a new token while this refresh is in flight
    let http = FakeHttp::new(move |_| {
        theirs.set("refresh_token", "new".into());
        status(400)
    });
    assert!(Session::new(cfg.clone(), http).call(Method::Get, "/me", None).is_err());
    assert_eq!(cfg.get("refresh_token"), Some("new".into()));

    let s = Session::new(cfg.clone(), FakeHttp::new(|_| status(400)));
    assert!(s.connected());
    assert!(s.call(Method::Get, "/me", None).is_err());
    assert!(!s.connected() && cfg.get("refresh_token").is_none()); // really refused
}

#[test]
fn a_late_renewal_does_not_undo_a_disconnect() {
    let dir = tempdir().unwrap();
    let cfg = logged_in(dir.path());
    let theirs = cfg.clone();
    let http = FakeHttp::new(move |_| {
        theirs.remove("refresh_token");
        ok(json!({"access_token": "a", "refresh_token": "rt2"}))
    });
    assert!(Session::new(cfg.clone(), http.clone()).call(Method::Get, "/me", None).is_err());
    assert_eq!((cfg.get("refresh_token"), http.count("")), (None, 1));
}

#[test]
fn access_is_renewed_30_seconds_early() {
    let dir = tempdir().unwrap();
    for (seconds, renewals) in [(29, 2), (40, 1)] {
        let http = FakeHttp::new(move |r| match is_token(r) {
            true => ok(json!({"access_token": "a", "expires_in": seconds})),
            false => ok(json!({})),
        });
        let s = Session::new(logged_in(dir.path()), http.clone());
        for _ in 0..2 {
            s.call(Method::Get, "/me", None).unwrap();
        }
        assert_eq!(http.count("api/token"), renewals, "{seconds}");
    }
}

#[test]
fn an_outage_keeps_the_login() {
    let dir = tempdir().unwrap();
    let cfg = logged_in(dir.path());
    let html = || Ok(b"<html>log in to the hotel</html>".to_vec());
    for answer in [dropped as fn() -> Answer, || status(503), html, || ok(json!([])), || status(429)] {
        let s = Session::new(cfg.clone(), FakeHttp::new(move |_| answer()));
        assert!(s.call(Method::Get, "/me", None).is_err());
        assert!(s.connected());
    }
}

#[test]
fn requests_look_like_pythons() {
    let dir = tempdir().unwrap();
    let auth = Arc::new(Mutex::new(Vec::new()));
    let seen = auth.clone();
    let http = FakeHttp::new(move |r| {
        seen.lock().unwrap().push((r.headers.clone(), r.once));
        if is_token(r) { token() } else { Ok(Vec::new()) }
    });
    let s = Session::new(logged_in(dir.path()), http.clone());
    assert_eq!(s.call(Method::Put, "/me/player", Some(&json!({"play": true}))).unwrap(), Value::Null);
    s.call(Method::Post, "/x", None).unwrap();
    let requests = http.seen.lock().unwrap();
    let api = "https://api.spotify.com/v1";
    assert_eq!(requests[0].2, "grant_type=refresh_token&refresh_token=rt1&client_id=c");
    assert_eq!(requests[1], (Method::Put, format!("{api}/me/player"), r#"{"play":true}"#.into()));
    assert_eq!(requests[2], (Method::Post, format!("{api}/x"), String::new()));
    let auth = auth.lock().unwrap();
    assert_eq!(auth[1].0, [("Authorization", "Bearer a".into()), ("Content-Type", "application/json".to_string())]);
    assert_eq!((auth[1].1, auth[2].1), (false, true));
}

#[test]
fn rate_limit_stops_all_requests_without_sleeping() {
    let dir = tempdir().unwrap();
    for (retry_after, wait) in [(Some(3600), 3600.0), (None, 10.0)] {
        let http = FakeHttp::new(move |r| match is_token(r) {
            true => token(),
            false => Err(NetError::Status { code: 429, retry_after, body: Vec::new() }),
        });
        let s = Session::new(logged_in(dir.path()), http.clone());
        assert!(!s.waiting());
        for _ in 0..3 {
            assert_eq!(s.call(Method::Get, "/me", None).unwrap_err().code(), Some(429));
        }
        assert_eq!(http.count("api.spotify.com"), 1);
        assert!(s.waiting() && (wait - 5.0..=wait).contains(&s.wait_left()));
    }
}

#[test]
fn errors_of_the_session_show_no_secrets() {
    let e = WebError::Net(NetError::Status { code: 400, retry_after: None, body: b"rt1".to_vec() });
    assert_eq!(format!("{e} {e:?}"), "HTTP 400 HTTP 400");
}

#[test]
fn granted_permissions_are_remembered() {
    let dir = tempdir().unwrap();
    let cfg = logged_in(dir.path());
    let http = FakeHttp::new(|r| match is_token(r) {
        true => ok(json!({"access_token": "a", "scope": "user-library-modify"})),
        false => ok(json!({})),
    });
    let s = Session::new(cfg.clone(), http);
    assert!(s.has("playlist-read-private") && s.has("user-library-modify"));
    s.call(Method::Get, "/me", None).unwrap();
    assert!(!s.has("playlist-read-private") && s.has("user-library-modify"));
}

// ---- the lists

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGM4IScHAAK2AQU0pnWqAAAAAElFTkSuQmCC";

fn png() -> Vec<u8> {
    STANDARD.decode(PNG).unwrap()
}

fn web_in(dir: &Path, http: Arc<FakeHttp>) -> Arc<Web> {
    Web::new(logged_in(dir), http, dir.join("cache"))
}

/// An account whose lists are empty and whose API gives this answer.
fn web(dir: &Path, answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> (Arc<Web>, Arc<FakeHttp>) {
    let http = FakeHttp::new(move |r| if is_token(r) { token() } else { answer(r) });
    (web_in(dir, http.clone()), http)
}

fn now_playing(name: &str) -> Value {
    json!({"currently_playing": {"name": name, "id": "n"},
           "queue": [{"id": "2", "name": "New song", "artists": [{"name": "B"}], "duration_ms": 1000}]})
}

fn names(w: &Web) -> Option<Vec<String>> {
    Some(w.lists().queue?.into_iter().map(|i| i.name).collect())
}

#[test]
fn replies_match_python() {
    let g: Value = serde_json::from_str(include_str!("golden/spotify.json")).unwrap();
    let cases = |k: &str| g[k].as_array().unwrap().clone();
    let null_or = |v: &Value| v.as_str().map(String::from);
    for c in cases("queue") {
        let (now, items) = queue(&c[0]);
        assert_eq!(serde_json::to_value(items).unwrap(), c[2], "{}", c[0]);
        assert_eq!(now.name, c[1]["name"].as_str().unwrap_or(""));
        assert_eq!((now.id, now.artist_uri, now.album_uri), (null_or(&c[1]["id"]), null_or(&c[1]["artist_uri"]), null_or(&c[1]["album_uri"])));
    }
    for c in cases("playlists") {
        assert_eq!(serde_json::to_value(playlists(&c[0])).unwrap(), c[1]);
    }
    for c in cases("devices") {
        let got: Vec<_> = devices(&c[0]).into_iter().map(|d| json!({"id": d.id, "name": d.name, "type": d.kind, "active": d.active})).collect();
        assert_eq!(Value::Array(got), c[1]);
    }
}

#[test]
fn odd_replies_do_not_stop_the_list() {
    let song = json!({"id": "1", "name": "Song"});
    let reply = json!({"currently_playing": [1], "queue": [null, 5, {"name": null, "artists": "x", "album": [], "images": 3}, song]});
    assert_eq!(queue(&reply).1.len(), 2);
    let evil = json!({"currently_playing": {"artists": [{"uri": "file:///c:/x.exe"}]}});
    assert_eq!(queue(&evil).0.artist_uri, None);
    assert_eq!(playlists(&json!({"items": [{"uri": "https://x"}, {"uri": "spotify:p"}]})).len(), 1);
    for odd in [Value::Null, json!([]), json!("text"), json!({"queue": {}, "items": 1, "devices": [[]]})] {
        assert!(queue(&odd).1.is_empty() && playlists(&odd).is_empty() && devices(&odd).is_empty());
    }
}

#[test]
fn saved_queue_shows_at_startup_until_a_fetch_works() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |_| ok(json!({"queue": [{"id": "1", "name": "Old song"}]})));
    assert_eq!(names(&w), None);
    w.fetch().unwrap();
    // the next run
    let (w, _) = web(dir.path(), |_| dropped());
    assert!(w.lists().offline() && names(&w).unwrap() == ["Old song"]);
    assert!(w.fetch().is_err());
    assert!(w.lists().stale);
    let (w, _) = web(dir.path(), |_| ok(now_playing("Now")));
    w.fetch().unwrap();
    assert!(!w.lists().stale && names(&w).unwrap() == ["New song"]);
    // the same song again is still an answer
    let (w, _) = web(dir.path(), |_| ok(now_playing("Now")));
    w.fetch().unwrap();
    assert!(!w.lists().stale);

    let out = Arc::new(Config::load(&dir.path().join("none.json")));
    assert!(Web::new(out, FakeHttp::new(|_| dropped()), dir.path().join("cache")).lists().queue.is_none());
}

#[test]
fn half_written_queue_cache_is_ignored() {
    let dir = tempdir().unwrap();
    let cache = dir.path().join("cache");
    fs::create_dir(&cache).unwrap();
    for text in [r#"[{"id": "1", "na"#, r#"{"a": 1}"#, r#"[{"id": 5}]"#] {
        fs::write(cache.join("queue.json"), text).unwrap();
        let w = web(dir.path(), |_| dropped()).0;
        assert!(w.lists().queue.is_none() && !w.lists().offline(), "{text}");
    }
}

#[test]
fn python_reads_our_cache_files() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |r| match r.url.contains("playlists") {
        true => ok(json!({"items": [{"name": "Mix", "uri": "spotify:playlist:1"}]})),
        false => ok(now_playing("Now")),
    });
    w.fetch().unwrap();
    w.fetch_playlists();
    let read = |name: &str| cache_read(&dir.path().join("cache").join(name)).unwrap();
    assert_eq!(read("queue.json"), json!([{"id": "2", "name": "New song", "sub": "B", "url": null, "dur": 1.0}]));
    assert_eq!(read("playlists.json"), json!([{"name": "Mix", "uri": "spotify:playlist:1", "sub": "", "n": null, "url": null}]));
}

#[test]
fn saved_playlists_show_at_startup() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |_| ok(json!({"items": [{"name": "Mix", "uri": "spotify:playlist:1"}]})));
    w.fetch_playlists();
    let (w, _) = web(dir.path(), |_| dropped());
    assert_eq!(w.lists().playlists.unwrap()[0].name, "Mix");
}

#[test]
fn playlists_load_all_pages() {
    let dir = tempdir().unwrap();
    let broken = Arc::new(AtomicBool::new(false));
    let b = broken.clone();
    let (w, _) = web(dir.path(), move |r| match r.url.rsplit_once('=').unwrap().1 {
        _ if b.load(Relaxed) => status(500),
        "0" => ok(json!({"items": [null, {"name": "A", "uri": "spotify:1"}], "next": "more"})),
        "50" => ok(json!({"items": [{"name": "B", "uri": "spotify:2"}]})),
        other => panic!("{other}"),
    });
    w.fetch_playlists();
    let names = || w.lists().playlists.unwrap().into_iter().map(|p| p.name).collect::<Vec<_>>();
    assert_eq!(names(), ["A", "B"]);
    broken.store(true, Relaxed);
    w.fetch_playlists();
    assert!(w.lists().playlists_failed && names() == ["A", "B"]); // an error keeps the old list
}

#[test]
fn playlists_are_asked_rarely() {
    let dir = tempdir().unwrap();
    let (w, http) = web(dir.path(), |_| ok(json!({"items": []})));
    for _ in 0..5 {
        w.load_playlists();
        until("an answer", || w.lists().playlists.is_some());
    }
    assert_eq!(http.count("playlists"), 1);
}

#[test]
fn a_refusal_shows_in_the_list() {
    let dir = tempdir().unwrap();
    let (w, http) = web(dir.path(), |_| status(429));
    w.fetch().unwrap();
    assert_eq!(w.lists().error, Some(ListError::Http(429)));
    let version = w.version();
    w.fetch().unwrap();
    w.load_playlists();
    assert_eq!((http.count("api.spotify"), w.version()), (1, version)); // no request and no redraw while waiting

    let (w, _) = web(dir.path(), |_| status(403));
    w.fetch().unwrap();
    assert!(w.lists().error == Some(ListError::Denied) && w.lists().queue.unwrap().is_empty());
    let (w, http) = web(dir.path(), |_| status(401));
    w.fetch().unwrap();
    w.fetch().unwrap();
    assert_eq!((w.lists().error, http.count("api/token")), (None, 2)); // a new access token each time
}

#[test]
fn offline_is_known_from_drops_and_saved_lists() {
    let dir = tempdir().unwrap();
    let up = Arc::new(AtomicBool::new(false));
    let is_up = up.clone();
    let http = FakeHttp::new(move |r| match is_up.load(Relaxed) {
        _ if is_token(r) => token(),
        true => ok(now_playing("Now")),
        false => dropped(),
    });
    let w = Web::start(logged_in(dir.path()), http, dir.path().join("cache"));
    w.refresh_now();
    until("offline", || w.lists().offline());
    assert!(w.lists().net_down && !w.lists().stale);
    up.store(true, Relaxed);
    w.follow(("Now", "A"), true);
    until("back", || !w.lists().offline());
    // the thread ends with its owner
    let weak = Arc::downgrade(&w);
    drop(w);
    until("the end", || weak.upgrade().is_none());
}

#[test]
fn likes_show_at_once_and_go_back_if_refused() {
    let dir = tempdir().unwrap();
    let (w, http) = web(dir.path(), |r| match (r.method, r.url.contains("contains")) {
        (_, true) => ok(json!([true])),
        (Method::Delete, _) => status(500),
        (Method::Put, _) => Ok(Vec::new()),
        _ => ok(now_playing("Now")),
    });
    assert!(!w.toggle_like("Now")); // its id isn't known yet
    w.fetch().unwrap();
    assert!(w.liked("Now") && !w.liked("Other") && !w.toggle_like("Other"));
    assert!(http.count("/me/library/contains?uris=spotify%3Atrack%3An") == 1);
    w.fetch().unwrap();
    assert_eq!(http.count("contains"), 1); // not again for 30 s
    assert!(w.toggle_like("Now") && !w.liked("Now"));
    until("back to liked", || w.liked("Now"));
    assert!(http.seen.lock().unwrap().iter().any(|(m, url, _)| *m == Method::Delete && url.ends_with("/me/library?uris=spotify%3Atrack%3An")));
}

#[test]
fn one_refused_like_check_keeps_the_permissions() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |r| if r.url.contains("contains") { status(403) } else { ok(now_playing("Now")) });
    w.fetch().unwrap();
    assert!(w.can_like() && w.has_playlists() && w.can_control() && !w.liked("Now"));
}

#[test]
fn a_picked_song_leaves_the_list() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |_| ok(json!({"queue": [{"name": "a"}, {"name": "b"}, {"name": "c"}]})));
    w.pop_queue(1);
    w.fetch().unwrap();
    w.pop_queue(2);
    assert_eq!(names(&w).unwrap(), ["c"]);
    w.pop_queue(9);
    assert!(names(&w).unwrap().is_empty());
}

#[test]
fn a_refused_playlist_comes_back() {
    let dir = tempdir().unwrap();
    let (w, http) = web(dir.path(), |_| status(404));
    w.play("spotify:playlist:1");
    until("refused", || w.take_refused().as_deref() == Some("spotify:playlist:1"));
    assert!(w.take_refused().is_none());
    assert_eq!(http.seen.lock().unwrap()[1].2, r#"{"context_uri":"spotify:playlist:1"}"#);
}

#[test]
fn devices_are_found_and_chosen() {
    let dir = tempdir().unwrap();
    let (w, http) = web(dir.path(), |r| match r.method {
        Method::Get => ok(json!({"devices": [{"id": "1", "name": "PC"}]})),
        _ => Ok(Vec::new()),
    });
    w.load_devices();
    until("devices", || matches!(w.devices(), Devices::Found(d) if d[0].name == "PC"));
    w.transfer("1");
    until("the transfer", || http.count("") == 3);
    let last = http.seen.lock().unwrap()[2].clone();
    assert_eq!(last, (Method::Put, "https://api.spotify.com/v1/me/player".into(), r#"{"device_ids":["1"],"play":true}"#.into()));
    w.disconnect();
    w.load_devices();
    assert_eq!(w.devices(), Devices::Need);
}

#[test]
fn disconnecting_removes_the_login_and_the_saved_lists() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |_| ok(now_playing("Now")));
    w.fetch().unwrap();
    assert!(dir.path().join("cache/queue.json").exists());
    w.disconnect();
    assert!(!dir.path().join("cache/queue.json").exists());
    let l = w.lists();
    assert!(!l.connected && l.queue.is_none() && w.current().is_none());
    let saved = Config::load(&dir.path().join("config.json"));
    assert_eq!((saved.get("refresh_token"), saved.get("scopes"), saved.get("client_id")), (None, None, Some("c".into())));
}

#[test]
fn covers_come_from_memory_then_disk_then_the_internet() {
    let dir = tempdir().unwrap();
    let cover = "https://i.scdn.co/a";
    let (w, http) = web(dir.path(), |_| Ok(png()));
    w.want_covers(&[cover; 6]); // one for a whole album
    until("the cover", || w.cover(cover).is_some());
    w.want_covers(&[cover]);
    // read from the disk the next time, which counts as use
    let path = cache_file(&dir.path().join("cache"), "covers", cover);
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
    fs::OpenOptions::new().write(true).open(&path).unwrap().set_modified(long_ago).unwrap();
    let again = web(dir.path(), |_| dropped()).0;
    again.want_covers(&[cover]);
    until("the saved cover", || again.cover(cover).is_some());
    assert!(fs::metadata(&path).unwrap().modified().unwrap() > long_ago);
    assert_eq!(http.count("scdn"), 1);
}

#[test]
fn broken_or_unwritable_cover_cache_falls_back() {
    let dir = tempdir().unwrap();
    let cache = dir.path().join("cache");
    let path = cache_file(&cache, "covers", "https://i.scdn.co/b");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "half a jpg").unwrap();
    let (w, _) = web(dir.path(), |_| Ok(png()));
    w.want_covers(&["https://i.scdn.co/b"]);
    until("the cover", || w.cover("https://i.scdn.co/b").is_some());
    assert_eq!(fs::read(&path).unwrap(), png()); // replaced with the good copy

    let blocked = dir.path().join("file");
    fs::write(&blocked, "x").unwrap(); // no folder can be made there
    let w = Web::new(logged_in(dir.path()), FakeHttp::new(|_| Ok(png())), blocked);
    w.want_covers(&["https://i.scdn.co/c"]);
    until("the cover", || w.cover("https://i.scdn.co/c").is_some());
}

#[test]
fn a_page_instead_of_a_cover_is_not_kept() {
    let dir = tempdir().unwrap();
    let (w, _) = web(dir.path(), |_| Ok(b"<html>".to_vec()));
    let version = w.version();
    w.want_covers(&["https://i.scdn.co/d"]);
    until("an answer", || w.version() > version);
    assert!(w.cover("https://i.scdn.co/d").is_none());
    assert!(!cache_file(&dir.path().join("cache"), "covers", "https://i.scdn.co/d").exists());
}

#[test]
fn a_queue_of_local_files_moves_on() {
    let dir = tempdir().unwrap();
    let first = Arc::new(Mutex::new(1));
    let from = first.clone();
    let (w, _) = web(dir.path(), move |r| {
        if is_token(r) {
            return token();
        }
        let file = |n: i32| json!({"type": "track", "id": null, "name": format!("File {n}"), "uri": format!("spotify:local:{n}")});
        let n = *from.lock().unwrap();
        ok(json!({"currently_playing": file(n - 1), "queue": [file(n), file(n + 1), file(n + 2)]}))
    });
    w.fetch().unwrap();
    *first.lock().unwrap() = 2;
    w.fetch().unwrap();
    assert_eq!(names(&w).unwrap(), ["File 2", "File 3", "File 4"]);
}

#[test]
fn a_refused_login_is_told_whoever_finds_out() {
    let dir = tempdir().unwrap();
    let w = Web::start(logged_in(dir.path()), FakeHttp::new(|_| status(400)), dir.path().join("cache"));
    let before = w.version();
    assert!(w.session().call(Method::Get, "/me", None).is_err()); // before the polling thread
    assert!(!w.session().connected());
    until("the news", || w.version() > before);
}

#[test]
fn a_like_check_on_its_way_does_not_undo_a_click() {
    let dir = tempdir().unwrap();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    let (w, http) = web(dir.path(), move |r| match (r.method, r.url.contains("contains")) {
        (_, true) => {
            wait.lock().unwrap().recv().unwrap();
            ok(json!([false]))
        }
        (Method::Put, _) => Ok(Vec::new()),
        _ => ok(now_playing("Now")),
    });
    let fetching = {
        let w = w.clone();
        std::thread::spawn(move || w.fetch().unwrap())
    };
    until("the check", || http.count("contains") == 1);
    assert!(w.toggle_like("Now"));
    until("the like", || http.count("/me/library?") == 1);
    go.send(()).unwrap();
    fetching.join().unwrap();
    assert!(w.liked("Now"));
}

#[test]
fn two_refused_clicks_leave_the_heart_as_it_was() {
    for liked in [false, true] {
        let dir = tempdir().unwrap();
        let (w, http) = web(dir.path(), move |r| match (r.method, r.url.contains("contains")) {
            (_, true) => ok(json!([liked])),
            (Method::Get, _) => ok(now_playing("Now")),
            _ => {
                std::thread::sleep(std::time::Duration::from_millis(50));
                status(500)
            }
        });
        w.fetch().unwrap();
        assert!(w.toggle_like("Now") && w.toggle_like("Now"));
        until("both answers", || http.count("/me/library?") == 2);
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(w.liked_state("Now"), Some(liked));
    }
}

/// Else the widget is drawn once more for nothing.
#[test]
fn without_a_login_nothing_changes_after_the_start() {
    let dir = tempdir().unwrap();
    let cfg = Arc::new(Config::load(&dir.path().join("config.json")));
    let w = Web::start(cfg, FakeHttp::new(|_| dropped()), dir.path().join("cache"));
    thread::sleep(Duration::from_millis(1500)); // it looks around every second
    assert_eq!(w.version(), 0);
}
