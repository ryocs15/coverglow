mod common;

use coverglow::draw::image::Rgb;
use coverglow::picture::{decode, decode_file};
use std::path::Path;

#[test]
fn pictures_decode_like_pillow() {
    let f = common::fixture("picture");
    for c in &f.cases {
        let (name, want): (&str, Rgb) = (c["name"].as_str().unwrap(), f.image(&c["out"]));
        let got = decode(f.pixels(&c["file"]).2).unwrap();
        assert_eq!((got.w, got.h), (want.w, want.h), "{name}");
        let off = || got.data.iter().zip(&want.data).map(|(a, b)| a.abs_diff(*b) as u32);
        let (max, mean) = (off().max().unwrap(), off().sum::<u32>() as f64 / got.data.len() as f64);
        // JPEG decoders may round differently
        let limit = if name.starts_with("jpeg") { (4, 1.0) } else { (0, 0.0) };
        println!("{name}: up to {max}, {mean:.3} on average");
        assert!(max <= limit.0 && mean <= limit.1, "{name}: up to {max}, {mean:.3} on average");
    }
}

#[test]
fn broken_pictures_are_none() {
    let f = common::fixture("picture");
    let jpeg = f.pixels(&f.cases[0]["file"]).2;
    let noise: Vec<u8> = (0..3000u32).map(|i| ((i * 7919) >> 3) as u8).collect();
    for bytes in [&[][..], &jpeg[..20], &noise, b"not a picture"] {
        assert!(decode(bytes).is_none());
    }
    assert!(decode_file(Path::new("no such file.jpg")).is_none());
    assert!(decode_file(Path::new("../icon.png")).is_some());
}
