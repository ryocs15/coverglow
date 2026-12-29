mod common;
#[path = "common/states.rs"]
mod states;

use coverglow::widget::{Message, scheme};
use coverglow::win::desktop::{Rect, toast_xy};
use serde_json::Value;

#[test]
fn toasts_match_python() {
    let f = common::fixture("toast");
    let mut w = states::widget();
    let mut bad = Vec::new();
    for c in &f.cases {
        w.set_look(states::look(&c["look"]));
        w.set_cover((!c["cover"].is_null()).then(|| f.image(&c["cover"])));
        // with glass there is a wallpaper; only that it exists matters here
        w.set_glass(Some(coverglow::draw::image::Rgb::new(9, 9, [0; 3])));
        let size = [0, 1].map(|i| c["size"][i].as_u64().unwrap() as usize);
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        // the widget itself may be on the way to these colours
        let look = states::look(&c["look"]);
        w.set_palette(scheme(&coverglow::widget::Look { light: !look.light, ..look }, (0.3, 0.9)));
        let got = if c["song"].is_array() {
            w.track_toast(&text(&c["song"][0]), &text(&c["song"][1]), (size[0], size[1]))
        } else {
            let icon = text(&c["icon"]).chars().next().unwrap();
            let sub = c["sub"].as_str().map(String::from);
            let m = Message { icon, text: text(&c["text"]), value: c["value"].as_f64(), sub };
            w.message_toast(&m, (size[0], size[1]))
        };
        bad.extend(f.diff(&got, &c["out"]).map(|d| format!("{:.200}: {d}", c.to_string())));
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), f.cases.len(), bad[..bad.len().min(8)].join("\n"));
}

#[test]
fn toast_goes_to_the_chosen_corner() {
    let area = Rect { left: 1920, top: 0, right: 3840, bottom: 1040 }; // second monitor, taskbar 40
    let at = |corner| toast_xy(area, 300, 80, corner, 16);
    assert_eq!([at("br"), at("tl"), at("tr"), at("bl")], [(3524, 944), (1936, 16), (3524, 16), (1936, 944)]);
    assert_eq!(at("nonsense"), at("br"));
}
