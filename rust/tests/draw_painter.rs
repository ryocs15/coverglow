mod common;

use coverglow::draw::image::{Mask, Rgba};
use coverglow::draw::painter::{Painter, Shape, Style, Ui, glass_crop};
use coverglow::draw::scale::{Filter, resize};
use coverglow::draw::shapes::rounded_rectangle;
use coverglow::palette::build_neu;

#[test]
fn shapes_match_python() {
    let f = common::fixture("painter");
    let mut bad = Vec::new();
    for c in &f.cases {
        let num = |k: &str| c[k].as_f64().unwrap();
        let op = c["op"].as_str().unwrap();
        if op == "glass_crop" {
            let [x, y, w, h]: [i32; 4] = serde_json::from_value(c["at"].clone()).unwrap();
            let mon: (i32, i32) = serde_json::from_value(c["mon"].clone()).unwrap();
            let got = glass_crop(&f.image(&c["src"]), mon, x, y, w as usize, h as usize);
            assert_eq!(f.diff(&got, &c["out"]), None, "{c}");
            continue;
        }
        let p = build_neu(true, (0.58, 0.6));
        let mut style = Style::new(Ui::from_config(c["ui"].as_str().unwrap()), num("scale"));
        (style.hi, style.lo, style.surf) = (p["hi"], p["lo"], p["surface"]);
        (style.glass, style.clear) = (c["glass"] == true, c["clear"] == true);
        let mut painter = Painter::new(style);
        if op == "cover" {
            let size = c["size"].as_u64().unwrap() as usize;
            let got = painter.rounded_image(&f.image(&c["src"]), size, num("r"));
            assert_eq!(f.diff(&got, &c["out"]), None, "{c}");
            continue;
        }
        let [x0, y0, x1, y1, r]: [f64; 5] = serde_json::from_value(c["box"].clone()).unwrap();
        let shape = Shape { x0, y0, x1, y1, r, ellipse: c["ellipse"] == true };
        let color = || serde_json::from_value(c["color"].clone()).unwrap();
        let src: Rgba = f.image(&c["src"]);
        for again in [false, true] {
            // the second time everything comes from the caches
            let mut img = src.clone();
            match op {
                "rr" => painter.rr(&mut img, shape, color(), c["alpha"].as_u64().unwrap() as u8),
                "btn" => painter.neu_btn(&mut img, shape, color(), c["pressed"] == true),
                "raise" => painter.neu_raise(&mut img, shape),
                "inset" => painter.neu_inset(&mut img, shape),
                _ => painter.neu_glass(&mut img, shape),
            }
            if let Some(diff) = f.diff(&img, &c["out"]) {
                bad.push(format!("{c:.230} cached={again}: {diff}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), f.cases.len(), bad[..bad.len().min(6)].join("\n"));
}

/// Long sides are drawn short and repeated: the mask has to be the one of the whole shape.
#[test]
fn large_shapes_are_as_if_drawn_whole() {
    let mut n = 7u64;
    let mut random = |to: f64| {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (n >> 40) as f64 / (1u64 << 24) as f64 * to
    };
    for i in 0..600 {
        let (w, h) = (4 + random(260.0) as usize, 4 + random(260.0) as usize);
        // quarters, halves and whole numbers too: there the rounding is delicate
        let steps = [1.0, 2.0, 4.0, 100.0][i % 4];
        let mut edge = |to: f64| (random(to) * steps).round() / steps;
        let before = if i % 3 == 0 { 20.0 } else { 0.0 }; // starting outside
        let (x0, y0) = (edge(3.0) - before, edge(3.0) - before);
        let past = if i % 5 == 0 { 40.0 } else { 1.0 }; // reaching out of the picture
        let (x1, y1, r) = (w as f64 - edge(3.0) + past, h as f64 - edge(3.0) + past, edge(90.0));
        let mut big = Mask::new(w * 4, h * 4, [0]);
        rounded_rectangle(&mut big, [x0 * 4.0, y0 * 4.0, x1 * 4.0 - 1.0, y1 * 4.0 - 1.0], r * 4.0);
        let got = Painter::new(Style::new(Ui::Material, 1.0)).shape_mask(w, h, Shape::rect(x0, y0, x1, y1, r));
        assert!(*got == resize(&big, w, h, Filter::Box), "{w} x {h}: {x0} {y0} {x1} {y1} r {r}");
    }
}

#[test]
fn unknown_designs_are_material() {
    assert!(Ui::from_config("no such design") == Ui::Material && Ui::from_config("neu") == Ui::Neu);
}
