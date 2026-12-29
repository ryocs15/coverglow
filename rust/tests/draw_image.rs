mod common;

use coverglow::draw::image::{Mask, Rgb, Rgba};

#[test]
fn image_ops_match_pillow() {
    let f = common::fixture("image");
    for (i, c) in f.cases.iter().enumerate() {
        let (a, b, a2): (Rgba, Rgba, Rgba) = (f.image(&c["a"]), f.image(&c["b"]), f.image(&c["a2"]));
        let (m, m2): (Mask, Mask) = (f.image(&c["m"]), f.image(&c["m2"]));
        let (rgb, rgb2): (Rgb, Rgb) = (f.image(&c["rgb"]), f.image(&c["rgb2"]));
        let (x, y) = (c["x"].as_i64().unwrap() as i32, c["y"].as_i64().unwrap() as i32);
        let ink: [u8; 4] = serde_json::from_value(c["ink"].clone()).unwrap();
        let (x1, y1) = (x + b.w as i32, y + b.h as i32);
        let on_a = |draw: &dyn Fn(&mut Rgba)| {
            let mut c = a.clone();
            draw(&mut c);
            c
        };
        let check = |name: &str, diff: Option<String>| assert_eq!(diff, None, "case {i}: {name}");
        let want = |name: &str| &c["out"][name];
        for (name, got) in [
            ("composite", on_a(&|c| c.composite(&b, x, y))),
            ("paste", on_a(&|c| c.paste(&b, x, y))),
            ("paste_masked", on_a(&|c| c.paste_masked(&b, &m, x, y))),
            ("fill_mask", on_a(&|c| c.fill_mask(x, y, &m, ink))),
            ("crop", a.crop(x, y, x1, y1)),
            ("solid", Rgba::solid([ink[0], ink[1], ink[2]], &m)),
            ("rgba", rgb.to_rgba()),
        ] {
            check(name, f.diff(&got, want(name)));
        }
        check("crop_rgb", f.diff(&rgb.crop(x, y, x1, y1), want("crop_rgb")));
        for t in ["0.45", "0.5", "0.58"] {
            let part: f32 = t.parse().unwrap();
            check(t, f.diff(&a.blend(&a2, part), want(&format!("blend {t}"))));
            check(t, f.diff(&rgb.blend(&rgb2, part), want(&format!("blend_rgb {t}"))));
        }
        for (name, got) in [
            ("alpha", a.alpha()),
            ("multiply", m.multiply(&m2)),
            ("lighter", m.lighter(&m2)),
            ("subtract", m.subtract(&m2)),
            ("invert", m.invert()),
        ] {
            check(name, f.diff(&got, want(name)));
        }
    }
}
