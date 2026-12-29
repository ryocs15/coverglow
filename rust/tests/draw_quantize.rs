mod common;

use coverglow::draw::image::Rgb;
use coverglow::draw::quantize::seed_from_image;

#[test]
fn seed_matches_python() {
    let f = common::fixture("seed");
    for (i, c) in f.cases.iter().enumerate() {
        let want: (f64, f64) = serde_json::from_value(c["seed"].clone()).unwrap();
        assert_eq!(seed_from_image(&f.image(&c["src"])), want, "cover {i}");
    }
}

#[test]
fn an_empty_picture_has_no_colour() {
    assert_eq!(seed_from_image(&Rgb::new(0, 0, [0; 3])), (0.0, 0.0));
}
