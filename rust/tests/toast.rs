mod common;
#[path = "common/states.rs"]
mod states;

use coverglow::draw::image::Rgba;
use coverglow::draw::painter::Ui;
use coverglow::widget::{Hit, Message, SongToast, TOAST, ToastButtons, ToastLabel, Widget, scheme, toast_buttons};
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
            let (title, artist) = (text(&c["song"][0]), text(&c["song"][1]));
            w.track_toast(&song(&title, &artist), (size[0], size[1]))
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

/// A playing song, the mouse somewhere else.
fn song<'a>(title: &'a str, artist: &'a str) -> SongToast<'a> {
    SongToast { title, artist, label: ToastLabel::Playing, plays: None, next_cover: None, buttons: None }
}

fn widget(ui: Ui, scale: f64) -> Widget {
    let mut w = states::widget();
    w.set_look(coverglow::widget::Look { ui, scale, ..states::look(&serde_json::json!({"ui": "material", "light": false, "accent": "auto", "bg": "solid", "scale": 1, "lang": "en"})) });
    w
}

fn draw(w: &mut Widget, t: &SongToast, scale: f64) -> Rgba {
    w.track_toast(t, ((TOAST.0 * scale).round() as usize, (TOAST.1 * scale).round() as usize))
}

/// Left, top, right and bottom of what differs.
fn difference(a: &Rgba, b: &Rgba) -> Option<[usize; 4]> {
    let mut all: Option<[usize; 4]> = None;
    for (i, _) in a.data.chunks(4).zip(b.data.chunks(4)).enumerate().filter(|(_, (a, b))| a != b) {
        let (x, y) = (i % a.w, i / a.w);
        let [l, t, r, d] = all.unwrap_or([x, y, x, y]);
        all = Some([l.min(x), t.min(y), r.max(x), d.max(y)]);
    }
    all
}

#[test]
fn toast_buttons_are_where_they_are_drawn() {
    for ui in [Ui::Material, Ui::Shadcn, Ui::Neu] {
        for scale in [0.6, 1.0, 1.5] {
            let mut w = widget(ui, scale);
            let mut with = |hover| {
                let buttons = Some(ToastButtons { like: Some(false), hover });
                draw(&mut w, &SongToast { buttons, ..song("T", "A") }, scale)
            };
            let plain = with(None);
            for b in toast_buttons(true) {
                assert!(b.x0 >= 0.0 && b.y0 >= 0.0 && b.x1 <= TOAST.0 && b.y1 <= TOAST.1, "{b:?}");
                let [l, t, r, d] = difference(&plain, &with(Some(b.hit))).expect("a highlight").map(|v| v as f64);
                let inside = l >= b.x0 * scale - 1.0 && t >= b.y0 * scale - 1.0 && r <= b.x1 * scale + 1.0 && d <= b.y1 * scale + 1.0;
                assert!(inside, "{ui:?} x{scale} {b:?}: {l} {t} {r} {d}");
            }
        }
    }
}

#[test]
fn without_a_heart_the_others_move_left() {
    let hits = |like| toast_buttons(like).iter().map(|b| b.hit).collect::<Vec<_>>();
    assert_eq!(hits(true), [Hit::Like, Hit::Prev, Hit::Play, Hit::Next]);
    assert_eq!(hits(false), [Hit::Prev, Hit::Play, Hit::Next]);
    assert_eq!(toast_buttons(false)[0].x0, toast_buttons(true)[0].x0);
}

#[test]
fn the_play_count_is_never_cut() {
    let (mut w, artist) = (widget(Ui::Material, 1.0), "A very long name ".repeat(12));
    let mut with = |plays| draw(&mut w, &SongToast { plays, ..song("T", &artist) }, 1.0);
    let [none, one, many, more] = [None, Some(1), Some(37), Some(38)].map(&mut with);
    assert!(difference(&none, &one).is_none()); // one time isn't worth a word
    assert!(difference(&none, &many).is_some() && difference(&many, &more).is_some());
}

/// An artist written from right to left doesn't turn the count around.
#[test]
fn the_play_count_comes_after_a_hebrew_artist() {
    let (mut w, artist) = (widget(Ui::Material, 1.0), "\u{5E9}\u{5DC}\u{5D5}\u{5DD}");
    let [none, many] = [None, Some(37)].map(|plays| draw(&mut w, &SongToast { plays, ..song("T", artist) }, 1.0));
    let [left, ..] = difference(&none, &many).unwrap();
    assert!(left > 100, "{left}"); // the artist, from 88 on, stays where it is
}

#[test]
fn toast_goes_to_the_chosen_corner() {
    let area = Rect { left: 1920, top: 0, right: 3840, bottom: 1040 }; // second monitor, taskbar 40
    let at = |corner| toast_xy(area, 300, 80, corner, 16);
    assert_eq!([at("br"), at("tl"), at("tr"), at("bl")], [(3524, 944), (1936, 16), (3524, 16), (1936, 944)]);
    assert_eq!(at("nonsense"), at("br"));
}
