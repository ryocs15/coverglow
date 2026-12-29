#[path = "common/http.rs"]
mod http;

use coverglow::config::Config;
use coverglow::net::{Method, NetError};
use coverglow::web::{Session, WebError};
use http::*;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tempfile::tempdir;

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
