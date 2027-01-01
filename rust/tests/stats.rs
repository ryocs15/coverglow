use coverglow::stats::{Day, LiveStats, StatsFile, TrackRef, stat_artist, stat_get};
use coverglow::store::read_json;
use indexmap::IndexMap;
use serde_json::json;
use std::fs;
use std::path::Path;

/// Empty stats whose clock starts at 0 and that don't save on their own.
fn fresh(path: &Path) -> LiveStats {
    let mut s = LiveStats::load(path);
    (s.last_t, s.saved_at) = (Some(0.0), 1e9);
    s
}

fn song<'a>(title: &'a str, artist: &'a str) -> Option<TrackRef<'a>> {
    Some(TrackRef { title, artist })
}

fn map<T>(items: impl IntoIterator<Item = (&'static str, T)>) -> IndexMap<String, T> {
    items.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

#[test]
fn stats_save_keeps_newest_and_skips_missing_artist() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    let mut s = fresh(&p);
    s.tick(1.0, song("Ad", ""), None);
    s.tick(2.0, song("Song", "A, B"), None);
    let day = s.day();
    assert_eq!((day.sec, &day.artists), (2.0, &map([("A, B", 1.0)])));
    assert_eq!(day.tracks, map([("Song\tA, B", 1.0)]));
    s.save(false);
    s.file.extra.insert("last".into(), json!(true));
    s.save(true);
    assert_eq!(read_json(&p).unwrap(), serde_json::to_value(&s.file).unwrap());
    assert_eq!(read_json(&p).unwrap()["last"], true);
}

#[test]
fn stat_get_takes_larger_day() {
    let days = |items: &[(&'static str, f64)]| -> IndexMap<String, Day> {
        map(items.iter().map(|(k, sec)| (*k, Day { sec: *sec, ..Day::default() })))
    };
    let live = days(&[("d1", 50.0), ("d2", 500.0)]);
    let imported = days(&[("d1", 100.0), ("d2", 100.0), ("d3", 7.0)]);
    let sec = |key| stat_get(&live, &imported, key).map(|d| d.sec);
    assert_eq!([sec("d1"), sec("d2"), sec("d3")], [Some(100.0), Some(500.0), Some(7.0)]);
    assert_eq!(sec("missing"), None);
}

#[test]
fn a_play_counts_after_30_seconds_like_the_import() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = fresh(&dir.path().join("stats.json"));
    let mut now = 0.0;
    let mut listen = |s: &mut LiveStats, title, sec| {
        for _ in 0..sec {
            now += 1.0;
            s.tick(now, song(title, "A"), None);
        }
    };
    listen(&mut s, "Skipped", 10);
    assert_eq!(s.day().plays, 0);
    listen(&mut s, "Heard", 100);
    listen(&mut s, "Skipped", 29);
    assert_eq!((s.day().plays, &s.day().counts.clone()), (1, &map([("Heard\tA", 1)])));
}

#[test]
fn a_song_on_repeat_counts_every_play() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = fresh(&dir.path().join("stats.json"));
    // repeat one: the same song 3 times, 100 s each; then on without a jump back: the same play
    let positions = (0..3).flat_map(|_| 0..100).chain(100..160);
    for (i, pos) in positions.enumerate() {
        s.tick(i as f64 + 1.0, song("Loop", "A"), Some(pos as f64));
    }
    assert_eq!(s.day().counts, map([("Loop\tA", 3)]));
}

#[test]
fn paused_time_and_long_gaps_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = LiveStats::load(&dir.path().join("stats.json"));
    s.tick(100.0, song("S", "A"), None); // the first tick has nothing to measure from
    s.tick(101.0, None, None); // paused
    s.tick(102.0, song("S", "A"), None);
    s.tick(5000.0, song("S", "A"), None); // the PC slept
    assert_eq!(s.day().sec, 1.0);
}

#[test]
fn stats_round_trip_keeps_unknown_keys_and_unicode() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    let data = json!({"days": {
        "2025-01-02": {"sec": 12.5, "plays": 1, "artists": {"Sezen Aksu 🎵": 12.5}, "zz": 1},
        "2025-01-01": {"sec": 0.1, "plays": 0, "artists": {}, "hours": {"9": 0.1},
                       "tracks": {"東京\tİ": 0.1}, "counts": {"東京\tİ": 2}},
    }, "last": true});
    fs::write(&p, data.to_string()).unwrap();
    let mut s = LiveStats::load(&p);
    s.save(true);
    assert_eq!(read_json(&p).unwrap(), data);
    assert_eq!(fs::read_to_string(&p).unwrap(), data.to_string()); // the order too
}

#[test]
fn stats_without_days_are_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    fs::write(&p, r#"{"days": []}"#).unwrap();
    assert_eq!(LiveStats::load(&p).file, StatsFile::default());
    assert!(dir.path().join("stats.json.bad").exists() && !p.exists());
}

#[test]
fn the_first_of_several_artists() {
    assert_eq!([stat_artist("A, B"), stat_artist(" C "), stat_artist("")], ["A", "C", ""]);
}

/// Like the imported history has it.
#[test]
fn a_comma_in_the_artists_name_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = LiveStats::load(&dir.path().join("stats.json"));
    for i in 0..3 {
        s.tick(i as f64, Some(TrackRef { title: "See You Again", artist: "Tyler, The Creator" }), None);
    }
    let day = s.day();
    assert!(day.artists.keys().eq(["Tyler, The Creator"]) && day.tracks.keys().eq(["See You Again\tTyler, The Creator"]), "{day:?}");
}
