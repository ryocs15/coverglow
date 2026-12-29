use coverglow::import::{ImportSummary, import_spotify_history, load_imported_history};
use coverglow::stats::Day;
use indexmap::IndexMap;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const GOLDEN: [(&str, &str); 3] = [
    ("Streaming_History_Audio_2025_1.json", include_str!("golden/import/a_extended.json")),
    ("StreamingHistory_music_0.json", include_str!("golden/import/b_account.json")),
    ("endsong_0.json", include_str!("golden/import/c_more.json")),
];

fn put(dir: &Path, name: &str, data: Value) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, data.to_string()).unwrap();
    p
}

fn play(ts: &str, title: &str, artist: &str, ms: u64) -> Value {
    json!({"ts": ts, "ms_played": ms, "master_metadata_track_name": title,
           "master_metadata_album_artist_name": artist})
}

/// Same summary, same file (text and order) and same loaded days as Python wrote. Days and hours
/// are local time: on a PC in another time zone run tools/golden.py first.
fn check_golden(paths: &[PathBuf], out: &Path) {
    let want: Value = serde_json::from_str(include_str!("golden/import_expected.json")).unwrap();
    let got = import_spotify_history(paths, out).unwrap().unwrap();
    let s = &want["summary"];
    let summary = ImportSummary {
        n: s["n"].as_u64().unwrap(),
        hours: s["hours"].as_u64().unwrap(),
        first: s["first"].as_str().unwrap().into(),
        last: s["last"].as_str().unwrap().into(),
    };
    assert_eq!(got, summary);
    assert_eq!(fs::read_to_string(out).unwrap(), want["file"].to_string());
    let loaded: IndexMap<String, Day> = serde_json::from_value(want["loaded"].clone()).unwrap();
    assert_eq!(load_imported_history(out), loaded);
}

#[test]
fn import_dedupes_both_export_formats() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("stats_import.json");
    let ext = json!([
        play("2025-06-01T12:00:41Z", "Song", "Artist", 200000),
        play("2025-06-01T12:10:00Z", "Short", "Artist", 10000), // under 30 s: time counts, play does not
        {"ts": "2025-06-01T12:20:00Z", "ms_played": 90000, // podcast: skipped
         "master_metadata_track_name": null, "master_metadata_album_artist_name": null},
    ]);
    // account data: same listen at minute precision
    let acc = json!([{"endTime": "2025-06-01 12:00", "msPlayed": 200000, "trackName": "Song",
                      "artistName": "Artist"}]);
    let paths = [put(d.path(), "a.json", ext), put(d.path(), "b.json", acc)];
    assert_eq!(import_spotify_history(&paths, &out).unwrap().unwrap().n, 2); // Song once + Short
    let days = load_imported_history(&out);
    let day = &days[0];
    assert_eq!((day.plays, day.sec), (1, 210.0));
    assert_eq!(serde_json::to_value(&day.counts).unwrap(), json!({"Song\tArtist": 1}));
}

#[test]
fn second_import_keeps_the_days_of_the_first() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("stats_import.json");
    let p1 = put(d.path(), "a.json", json!([
        play("2015-06-01T12:00:00Z", "Old", "Ancient", 200000),
        play("2025-06-01T12:00:00Z", "Both", "B", 200000),
        play("2025-06-01T12:30:00Z", "Both", "B", 200000),
    ]));
    let p2 = put(d.path(), "b.json", json!([
        play("2025-06-01T12:00:00Z", "Both", "B", 200000),
        play("2025-06-02T12:00:00Z", "New", "N", 200000),
    ]));
    import_spotify_history(&[p1], &out).unwrap();
    let first = load_imported_history(&out);
    import_spotify_history(&[p2], &out).unwrap();
    let mut both = load_imported_history(&out);
    both.sort_keys();
    assert_eq!(both.keys().collect::<Vec<_>>(), ["2015-06-01", "2025-06-01", "2025-06-02"]);
    assert_eq!(both["2015-06-01"], first["2015-06-01"]);
    assert_eq!(both["2025-06-01"].sec, 400.0); // the fuller version of a shared day
    assert_eq!(serde_json::to_value(&both["2025-06-02"].tracks).unwrap(), json!({"New\tN": 200.0}));
}

#[test]
fn two_plays_in_the_same_minute_are_both_imported() {
    let d = tempfile::tempdir().unwrap();
    let p = put(d.path(), "a.json", json!([
        play("2025-06-01T12:00:10Z", "Song", "Artist", 8000), // skipped after 8 s...
        play("2025-06-01T12:00:50Z", "Song", "Artist", 40000), // ...then played again
    ]));
    let out = d.path().join("stats_import.json");
    assert_eq!(import_spotify_history(&[p], &out).unwrap().unwrap().n, 2);
}

#[test]
fn import_matches_python() {
    let d = tempfile::tempdir().unwrap();
    let paths = GOLDEN.map(|(name, text)| put(d.path(), name, serde_json::from_str(text).unwrap()));
    check_golden(&paths, &d.path().join("stats_import.json"));
}

#[test]
fn half_an_emoji_does_not_stop_the_import() {
    let d = tempfile::tempdir().unwrap();
    let record = play("2025-06-01T12:00:00Z", "S", "A", 40000).to_string();
    let p = d.path().join("a.json");
    fs::write(&p, format!("[{}, \"user_agent\": \"x\\ud83d\"}}]", record.trim_end_matches('}'))).unwrap();
    let got = import_spotify_history(&[p], &d.path().join("stats_import.json"));
    assert_eq!(got.unwrap().unwrap().n, 1);
}

#[test]
fn import_reads_a_zip() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("my_spotify_data.ZIP");
    let mut z = zip::ZipWriter::new(fs::File::create(&p).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    for (name, text) in GOLDEN.iter().chain(&[("Userdata.json", "{\"not\": \"plays\"}"), ("ReadMe.pdf", "x")]) {
        z.start_file(format!("Spotify Account Data/{name}"), opt).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    check_golden(&[p], &d.path().join("stats_import.json"));
}

#[test]
fn an_import_that_fails_leaves_the_earlier_one_alone() {
    let d = tempfile::tempdir().unwrap();
    let out = d.path().join("stats_import.json");
    let good = put(d.path(), "a.json", json!([play("2025-06-01T12:00:00Z", "S", "A", 40000)]));
    import_spotify_history(&[good], &out).unwrap();
    let before = fs::read_to_string(&out).unwrap();
    let broken = d.path().join("b.json");
    fs::write(&broken, "[{").unwrap();
    assert!(import_spotify_history(&[broken], &out).is_err());
    let empty = put(d.path(), "c.json", json!([])); // nothing to import
    assert_eq!(import_spotify_history(&[empty], &out).unwrap(), None);
    assert_eq!(fs::read_to_string(&out).unwrap(), before);
}

#[test]
fn a_broken_import_file_is_set_aside() {
    // a track that points to an artist that isn't there
    let d = tempfile::tempdir().unwrap();
    let out = put(d.path(), "stats_import.json", json!({"artists": [], "tracks": [["S", 3]],
        "days": {"2025-01-01": {"s": 1.0, "p": 0, "a": {}, "t": {"0": 1.0}}}}));
    assert!(load_imported_history(&out).is_empty());
    assert!(d.path().join("stats_import.json.bad").exists());
    assert!(load_imported_history(&out).is_empty()); // missing: nothing imported yet
    put(d.path(), "stats_import.json", json!({"something": "else"}));
    assert!(load_imported_history(&out).is_empty() && !out.exists());
}
