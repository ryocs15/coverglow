mod common;

use coverglow::draw::image::Rgba;
use coverglow::draw::painter::{Painter, Shape, Style, Ui, glass_crop};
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

#[test]
fn unknown_designs_are_material() {
    assert!(Ui::from_config("no such design") == Ui::Material && Ui::from_config("neu") == Ui::Neu);
}
