mod common;

use coverglow::draw::image::{Image, Rgba};
use coverglow::draw::painter::{Painter, Style, Ui};
use coverglow::draw::transition::Transition;

#[test]
fn transitions_match_pillow() {
    let f = common::fixture("transition");
    // with other heights Python's card turned see-through
    for c in f.cases.iter().filter(|c| c["heights"][0] == c["heights"][1]) {
        let int = |v: &serde_json::Value| v.as_u64().unwrap() as usize;
        let num = |v: &serde_json::Value| v.as_f64().unwrap();
        let (old, new): (Rgba, Rgba) = (f.image(&c["old"]), f.image(&c["new"]));
        let mut painter = Painter::new(Style::new(Ui::from_config(c["ui"].as_str().unwrap()), 1.0));
        let radii = (num(&c["radii"][0]), num(&c["radii"][1]));
        let (from, to) = (int(&c["heights"][0]), int(&c["heights"][1]));
        let t = Transition::new(&old, from, &new, to, int(&c["w"]), radii, c["bottom"] == true, 0.35, 50.0);
        let (got, done) = t.frame(&mut painter, 50.0 + num(&c["t"]));
        assert_eq!(f.diff(&got, &c["out"]), None, "{c}");
        assert_eq!(done, num(&c["t"]) >= 0.35);
        let bytes = Image { w: got.w, h: got.h, data: got.premultiplied_bgra() };
        assert_eq!(f.diff::<4>(&bytes, &c["bgra"]), None, "{c}");
    }
}

/// Two solid cards; the lower half of the taller one is another colour.
fn cards() -> (Rgba, Rgba) {
    let (red, green, blue) = ([200, 0, 0, 255], [0, 200, 0, 255], [0, 0, 200, 255]);
    let mut tall = Rgba::new(80, 100, green);
    tall.paste(&Rgba::new(80, 60, blue), 0, 40);
    (Rgba::new(80, 40, red), tall)
}

#[test]
fn a_card_stays_solid_while_its_height_changes() {
    let (mut short, tall) = cards();
    // the round corners of the short one
    for x in 0..80 {
        for y in 30..40usize {
            if !(10..70).contains(&x) {
                short.data[(y * 80 + x) * 4..][..4].copy_from_slice(&[0; 4]);
            }
        }
    }
    let mut painter = Painter::new(Style::new(Ui::Material, 1.0));
    for (opens, bottom) in [(true, false), (false, false), (true, true), (false, true)] {
        let (a, b) = if opens { ((&short, 40), (&tall, 100)) } else { ((&tall, 100), (&short, 40)) };
        let t = Transition::new(a.0, a.1, b.0, b.1, 80, (10.0, 10.0), bottom, 0.3, 0.0);
        for ms in [0.0, 0.02, 0.05, 0.1, 0.2, 0.29] {
            let (img, _) = t.frame(&mut painter, ms);
            let rows: Vec<usize> = (0..100).filter(|y| img.pixel(40, *y)[3] != 0).collect();
            let (top, end) = (rows[0], rows[rows.len() - 1] + 1);
            assert_eq!((rows.len(), if bottom { end } else { top }), (end - top, if bottom { 100 } else { 0 }));
            for y in top..end {
                assert_eq!(img.pixel(40, y)[3], 255, "see-through at {ms} s, row {y}, {opens} {bottom}");
            }
            for y in top + 10..end - 10 {
                assert_eq!(img.pixel(2, y)[3], 255, "the old corner shows at {ms} s, row {y}, {opens} {bottom}");
            }
            // what lies below the short card has its own colour, and moves along with the card
            for y in top + 40..end {
                assert_eq!(img.pixel(40, y), [0, 0, 200, 255], "{ms} s, row {y}, {opens} {bottom}");
            }
        }
    }
}
