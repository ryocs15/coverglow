use base64::{Engine, engine::general_purpose::STANDARD};
use coverglow::draw::image::Rgb;
use coverglow::history::History;
use coverglow::picture::{decode, jpeg};
use coverglow::store::read_json;
use coverglow::widget::Song;
use serde_json::{Value, json};
use std::fs;
use tempfile::tempdir;

fn song(title: &str) -> Song<'_> {
    Song { title, artist: "A", album: "B" }
}

#[test]
fn late_cover_fills_the_history_row() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("h.json");
    let mut h = History::load(&path);
    h.add(song("Song"), None, 5.0);
    assert!(h.others(None)[0].art.is_none());
    let version = h.version();
    h.add(song("Song"), None, 6.0);
    assert_eq!(h.version(), version);
    h.add(song("Song"), Some(&Rgb::new(10, 10, [200, 30, 30])), 7.0);
    h.add(song("Song"), Some(&Rgb::new(10, 10, [0, 0, 0])), 8.0);
    let row = h.others(None)[0].clone();
    assert_eq!((h.others(None).len(), row.t, h.version()), (1, 5.0, version + 1));
    let art = decode(&STANDARD.decode(row.art.unwrap()).unwrap()).unwrap();
    assert_eq!((art.w, art.h), (96, 96));
    assert!(art.data[0].abs_diff(200) < 6 && art.data[1].abs_diff(30) < 6, "{:?}", &art.data[..3]);
    assert_eq!(History::load(&path).others(None), h.others(None));
}

#[test]
fn history_survives_a_round_trip() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("h.json");
    let old = json!([{"title": "Şarkı", "artist": "A", "album": "", "t": 1.5, "art": null, "new": [1]}, {"title": ""}, 5, {"artist": "x"}]);
    fs::write(&path, old.to_string()).unwrap();
    let mut h = History::load(&path);
    assert_eq!(h.others(None).len(), 1);
    for i in 0..60 {
        h.add(song(&format!("S{i}")), None, i as f64);
        if i == 10 {
            assert_eq!(read_json(&path).unwrap()[11], old[0]); // unknown fields stay
        }
    }
    let saved = read_json(&path).unwrap();
    assert_eq!((saved.as_array().unwrap().len(), &saved[0]["title"]), (50, &json!("S59")));
    assert_eq!(h.others(Some(("S59", "A")))[0].title, "S58");
    assert_eq!(h.others(Some(("S59", "B"))).len(), 50);
}

#[test]
fn an_unreadable_history_is_not_overwritten() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("h.json");
    fs::write(&path, r#"[{"title": "Old"}]"#).unwrap();
    let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let mut h = History::load(&path);
    drop(lock);
    h.add(song("New"), None, 1.0);
    assert_eq!(read_json(&path).unwrap(), json!([{"title": "Old"}]));
    // a broken one is kept under another name
    let broken = dir.path().join("b.json");
    fs::write(&broken, "[{").unwrap();
    History::load(&broken).add(song("New"), None, 1.0);
    assert!(dir.path().join("b.json.bad").exists());
    assert!(matches!(read_json(&broken), Ok(Value::Array(a)) if a.len() == 1));
}

#[test]
fn a_jpeg_has_the_colours_of_the_picture() {
    let got = decode(&jpeg(&Rgb::new(16, 9, [10, 120, 240])).unwrap()).unwrap();
    assert_eq!((got.w, got.h), (16, 9));
    assert!(got.data.iter().zip([10, 120, 240].iter().cycle()).all(|(a, b)| a.abs_diff(*b) < 6));
}
