mod common;

use coverglow::draw::image::Image;
use coverglow::draw::scale::{Filter, gaussian_blur, resize};
use serde_json::Value;

fn check<const N: usize>(f: &common::Fixture, c: &Value) {
    let src: Image<N> = f.image(&c["src"]);
    let op = c["op"].as_str().unwrap();
    let got = if op == "blur" {
        gaussian_blur(&src, c["sigma"].as_f64().unwrap() as f32)
    } else {
        let filter = match op {
            "box" => Filter::Box,
            "bilinear" => Filter::Bilinear,
            "bicubic" => Filter::Bicubic,
            _ => Filter::Lanczos,
        };
        let [w, h] = [0, 1].map(|i| c["size"][i].as_u64().unwrap() as usize);
        resize(&src, w, h, filter)
    };
    assert_eq!(f.diff(&got, &c["out"]), None, "{}x{}x{N} {c}", src.w, src.h);
}

#[test]
fn resize_and_blur_match_pillow() {
    let f = common::fixture("scale");
    for c in &f.cases {
        if c["src"]["n"] == 1 { check::<1>(&f, c) } else { check::<3>(&f, c) }
    }
}
