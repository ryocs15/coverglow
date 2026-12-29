mod common;

use coverglow::draw::ft::Face;
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn text_masks_match_pillow() {
    let f = common::fixture("ft");
    let mut bad: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in &f.cases {
        let (path, size) = (Path::new(c["font"].as_str().unwrap()), c["size"].as_u64().unwrap() as u32);
        let mut face = Face::open(path, size).unwrap();
        let (text, color) = (c["text"].as_str().unwrap(), c["color"].as_bool().unwrap());
        let start = [0, 1].map(|i| c["start"][i].as_f64().unwrap() as f32);
        let run = if color {
            face.color_mask(text, (start[0], start[1]), [0xFF, 0xC8, 0x20])
        } else {
            face.mask(text, (start[0], start[1]))
        };
        let (w, h, want) = f.pixels(c);
        let int = |v: &serde_json::Value| v.as_i64().unwrap() as i32;
        let wrong = if face.length(text, color) != c["len"].as_f64().unwrap() {
            "length"
        } else if [face.ascent(), face.descent()] != [int(&c["metrics"][0]), int(&c["metrics"][1])] {
            "metrics"
        } else if (run.w, run.h, run.offset) != (w, h, (int(&c["offset"][0]), int(&c["offset"][1]))) {
            "box"
        } else if run.data != want {
            "pixels"
        } else {
            continue;
        };
        let font = path.file_name().unwrap().to_string_lossy().into_owned();
        bad.entry(font).or_default().push(format!("{size} px {text:?}: {wrong}"));
    }
    let report: Vec<_> = bad.iter().map(|(f, b)| format!("{f}: {} wrong, e.g. {}", b.len(), b[0])).collect();
    assert!(bad.is_empty(), "of {} cases:\n{}", f.cases.len(), report.join("\n"));
}

#[test]
fn a_file_that_is_no_font_does_not_open() {
    assert!(Face::open(Path::new("Cargo.toml"), 12).is_none());
    assert!(Face::open(Path::new("no such file.ttf"), 12).is_none());
}

#[test]
fn a_started_program_does_not_keep_the_font_open() {
    // Spotify and the update installer are started by the app and may outlive it
    let dir = tempfile::tempdir().unwrap();
    let font = dir.path().join("font.ttf");
    std::fs::copy("../fonts/Geist-Regular.ttf", &font).unwrap();
    let face = Face::open(&font, 12).unwrap();
    let mut program = std::process::Command::new("ping").args(["-n", "3", "127.0.0.1"])
        .stdout(std::process::Stdio::null()).spawn().unwrap();
    drop(face);
    let deleted = std::fs::remove_file(&font);
    program.kill().unwrap();
    program.wait().unwrap();
    deleted.unwrap();
}

#[test]
fn a_font_in_memory_is_the_same_font() {
    let data = include_bytes!("../../fonts/Geist-Regular.ttf");
    let mut memory = Face::from_static(data, 19).unwrap();
    let mut file = Face::open(Path::new("../fonts/Geist-Regular.ttf"), 19).unwrap();
    assert_eq!(memory.mask("Tidal Lines", (0.0, 0.0)), file.mask("Tidal Lines", (0.0, 0.0)));
    assert!(Face::from_static(b"no font", 19).is_none());
}
