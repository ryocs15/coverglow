mod common;

use coverglow::draw::image::{Image, Rgba};
use coverglow::draw::painter::{Painter, Style, Ui};
use coverglow::draw::transition::Transition;

#[test]
fn transitions_match_pillow() {
    let f = common::fixture("transition");
    for c in &f.cases {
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
