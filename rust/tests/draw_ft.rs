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
