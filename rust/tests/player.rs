use coverglow::paths::AppPaths;
use coverglow::player::{LastTrack, Player, Poller, Reading, TrackState, load_last, save_last};
use coverglow::widget::Track;
use serde_json::{Value, json};
use std::fs;

fn reading(title: &str) -> Reading {
    Reading { title: title.into(), artist: "A".into(), playing: true, ..Reading::default() }
}

#[test]
fn one_media_error_does_not_show_spotify_closed() {
    let mut p = Poller::new();
    let mut ok = |r: Result<(), ()>| {
        p.apply(r.map(|()| Some(reading("A"))).map_err(|()| "RPC".into()), || None);
        p.snapshot().ok
    };
    assert!(ok(Ok(())));
    // one or two errors in a row: no "closed"
    assert!([Err(()), Ok(()), Err(()), Err(()), Ok(()), Err(()), Err(())].map(&mut ok).iter().all(|x| *x));
    assert!(!ok(Err(()))); // three in a row: Spotify is really gone
    assert!(ok(Ok(())));
}

#[test]
fn late_cover_is_picked_up() {
    let mut p = Poller::new();
    let mut asked = 0;
    let mut poll = |cover: Option<&[u8]>| {
        p.apply(Ok(Some(reading("Song"))), || {
            asked += 1;
            cover.map(<[u8]>::to_vec)
        });
        (p.snapshot(), asked)
    };
    assert!(poll(None).0.art_changed); // new track, no cover yet
    assert!(!poll(None).0.art_changed);
    let (st, n) = poll(Some(b"jpg"));
    assert!(st.art_changed && st.art.unwrap().as_slice() == b"jpg"); // it came late
    let (st, still) = poll(Some(b"jpg"));
    assert!(!st.art_changed && st.art.unwrap().as_slice() == b"jpg" && still == n);
}

#[test]
fn a_change_is_not_lost_between_two_looks() {
    let mut p = Poller::new();
    p.apply(Ok(Some(reading("Song"))), || Some(b"jpg".to_vec()));
    p.apply(Ok(Some(reading("Song"))), || None); // polled again before anyone looked
    assert!(p.snapshot().art_changed);
    assert!(!p.snapshot().art_changed);
    p.apply(Ok(None), || None);
    assert!(!p.snapshot().ok); // Spotify closed
    p.apply(Ok(Some(reading("Song"))), || None);
    assert!(p.snapshot().art_changed); // the same song after a restart counts as new
}

/// A player with a song that was at 10 of 200 s at the time 1000.
fn player(playing: bool) -> Player {
    let mut poller = Poller::new();
    let r = Reading { pos: 10.0, end: 200.0, updated: Some(1000.0), playing, ..reading("S") };
    poller.apply(Ok(Some(r)), || None);
    Player::new(poller.snapshot(), None)
}

#[test]
fn position_runs_on_while_playing() {
    assert_eq!(player(true).position(0.0, 1003.0), (13.0, 200.0));
    assert_eq!(player(false).position(0.0, 1003.0), (10.0, 200.0));
    assert_eq!(player(true).position(0.0, 9000.0), (200.0, 200.0)); // never past the end
    let mut p = player(true);
    p.st.end = 0.0; // length unknown: not capped
    assert_eq!(p.position(0.0, 1300.0), (310.0, 0.0));
    p.st.updated = None;
    assert_eq!(p.position(0.0, 1300.0), (10.0, 0.0));
}

#[test]
fn a_clock_behind_does_not_go_back() {
    assert_eq!(player(true).position(0.0, 990.0).0, 10.0);
}

#[test]
fn a_seek_shows_at_once_and_expires() {
    let mut p = player(true);
    p.hold_seek(100.0, 50.0);
    assert_eq!(p.position(51.0, 1001.0).0, 101.0);
    assert_eq!(p.position(52.5, 1002.5).0, 12.5); // Spotify's own time counts again
    let mut p = player(false);
    p.hold_seek(100.0, 50.0);
    assert_eq!(p.position(52.0, 1002.0).0, 100.0); // paused: it stays there
    p.hold_seek(500.0, 53.0);
    assert_eq!(p.position(53.0, 1003.0).0, 200.0);
}

#[test]
fn a_click_on_play_shows_at_once_and_expires() {
    let mut p = player(true);
    p.hold_playing(false, 10.0);
    assert!(!p.playing(11.4) && p.playing(11.5));
}

#[test]
fn with_spotify_closed_the_last_song_stays() {
    let last = LastTrack { title: "T".into(), pos: 5.0, end: 9.0, ..LastTrack::default() };
    let mut p = Player::new(TrackState::default(), Some(last));
    assert_eq!(p.position(0.0, 0.0), (5.0, 9.0));
    assert!(matches!(p.track(), Track::Offline(s) if s.title == "T"));
    p.last = None;
    assert_eq!((p.position(0.0, 0.0), p.track()), ((0.0, 0.0), Track::None));
    assert!(matches!(player(true).track(), Track::Live(s) if s.title == "S"));
}

#[test]
fn last_track_files_match_python() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::in_dir(dir.path());
    assert!(load_last(&paths).is_none());
    let python = json!({"title": "Gülümse 夜", "artist": "Sezen Aksu", "album": "", "pos": 12.25, "end": 214.0,
                        "shuffle": false, "repeat": 0});
    fs::write(&paths.last_track, python.to_string()).unwrap();
    let (last, art) = load_last(&paths).unwrap();
    assert_eq!((last.title.as_str(), last.pos, last.shuffle, art), ("Gülümse 夜", 12.25, Some(false), None));

    save_last(&paths, &last, Some(Some(b"jpg")));
    let saved: Value = serde_json::from_slice(&fs::read(&paths.last_track).unwrap()).unwrap();
    assert_eq!(saved, python);
    assert_eq!(load_last(&paths).unwrap().1.unwrap(), b"jpg");
    save_last(&paths, &last, None); // same cover: file untouched
    assert!(paths.last_art.exists());
    save_last(&paths, &last, Some(None)); // the new song has none
    assert!(!paths.last_art.exists());

    // written by older versions: whole seconds, missing or null fields
    fs::write(&paths.last_track, r#"{"title": "T", "artist": "A", "album": "B", "pos": 3, "end": null}"#).unwrap();
    let last = load_last(&paths).unwrap().0;
    assert_eq!((last.pos, last.end, last.repeat), (3.0, 0.0, None));
    for broken in ["", "[]", r#"{"title": ""}"#, r#"{"artist": "A"}"#] {
        fs::write(&paths.last_track, broken).unwrap();
        assert!(load_last(&paths).is_none(), "{broken}");
    }
}
