mod common;
#[path = "common/states.rs"]
mod states;

use coverglow::draw::image::{Image, Rgb};
use coverglow::picture::{decode_file, write_png};
use coverglow::share::{clipboard_picture, file_name};
use coverglow::widget::Widget;

#[test]
fn the_card_matches_python() {
    let f = common::fixture("share");
    let one = |c: &serde_json::Value| {
        let mut w: Widget = states::widget();
        w.set_look(states::look(&c["look"]));
        w.set_cover((!c["cover"].is_null()).then(|| f.image(&c["cover"])));
        let got = w.share_card(c["song"][0].as_str().unwrap(), c["song"][1].as_str().unwrap());
        assert_eq!(f.diff(&got, &c["out"]), None, "{:.300}", c.to_string());
    };
    std::thread::scope(|s| f.cases.chunks(3).for_each(|part| _ = s.spawn(move || part.iter().for_each(one))));
}

#[test]
fn file_names_are_allowed() {
    assert_eq!(file_name(r#"AC/DC: "Live?" <1>|\*"#, ""), "ACDC Live 1");
    assert_eq!(file_name("???", "??"), "song");
    assert_eq!(file_name("  夜明け\n ", " A/B "), "夜明け - AB");
    assert_eq!(file_name(&"é".repeat(90), "").chars().count(), 60);
    // two songs of the same name are two files, however long it is
    let long = "é".repeat(90);
    assert_ne!(file_name(&long, "Adele"), file_name(&long, "Lionel Richie"));
}

fn picture() -> Rgb {
    Image { w: 5, h: 3, data: (0..45).map(|v| v * 5).collect() }
}

#[test]
fn the_png_reads_back_equal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("夜 song.png");
    write_png(&path, &picture()).unwrap();
    assert!(decode_file(&path) == Some(picture()));
    assert!(write_png(&dir.path().join("no folder/x.png"), &picture()).is_err());
}

#[test]
fn the_clipboard_gets_a_valid_bitmap() {
    let dib = clipboard_picture(&picture());
    assert_eq!((dib.len(), dib[0], dib[4], dib[8], dib[14]), (40 + 16 * 3, 40, 5, 3, 24));
    assert_eq!(dib[40..43], [160, 155, 150]); // the last row first, blue before red
    assert_eq!(dib[55], 0);
    // with a file header in front Windows reads the same picture
    let mut file = b"BM".to_vec();
    file.extend((14 + dib.len() as u32).to_le_bytes());
    file.extend([0, 0, 0, 0, 54, 0, 0, 0]);
    file.extend(&dib);
    assert!(coverglow::picture::decode(&file) == Some(picture()));
}
