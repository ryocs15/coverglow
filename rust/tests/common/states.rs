//! The widget states of tools/golden_draw.py, as the Rust widget takes them.
#![allow(dead_code)] // the test and the example each use a part

use crate::common::Fixture;
use coverglow::draw::painter::Ui;
use coverglow::draw::text::FontDirs;
use coverglow::lang::Lang;
use coverglow::palette::accent;
use coverglow::widget::{Background, Hit, Look, Song, Strip, Tab, Track, View, Widget};
use serde_json::{Value, json};

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}

pub fn hit(v: &Value) -> Option<Hit> {
    Some(match v.as_str()? {
        "art" => Hit::Art,
        "like" => Hit::Like,
        "open" => Hit::Open,
        "artist" => Hit::Artist,
        "album" => Hit::Album,
        "seek" => Hit::Seek,
        "shuffle" => Hit::Shuffle,
        "repeat" => Hit::Repeat,
        "prev" => Hit::Prev,
        "play" => Hit::Play,
        "next" => Hit::Next,
        "qcollapse" => Hit::Collapse,
        "connect" => Hit::Connect,
        "lo-" => Hit::Earlier,
        "lo0" => Hit::InTime,
        "lo+" => Hit::Later,
        other => {
            if let Some(tab) = other.strip_prefix("tab_") {
                return Some(Hit::Tab(Tab::from_config(tab)));
            }
            let n = other.trim_start_matches(char::is_alphabetic);
            let row = n.parse().unwrap_or_else(|_| panic!("{other}"));
            if other.starts_with("ly") { Hit::Line(row) } else { Hit::Row(row) }
        }
    })
}

pub fn look(v: &Value) -> Look {
    Look {
        ui: Ui::from_config(text(&v["ui"])),
        light: v["light"] == true,
        accent: accent(text(&v["accent"])),
        background: Background::from_config(text(&v["bg"])),
        scale: v["scale"].as_f64().unwrap(),
        lang: if v["lang"] == "tr" { Lang::Tr } else { Lang::En },
    }
}

pub fn widget() -> Widget {
    Widget::new(look(&json!({"ui": "material", "accent": "auto", "bg": "solid", "scale": 1.0})), FontDirs::system())
}

/// Look, cover and wallpaper of a state.
pub fn prepare(w: &mut Widget, f: &Fixture, c: &Value) {
    w.set_mini(c["look"]["mini"] == true);
    w.set_look(look(&c["look"]));
    w.set_cover((c["view"]["cover"] == true).then(|| f.image(&c["cover"])));
    w.set_glass(Some(f.image(&c["behind"])));
}

pub fn size(c: &Value) -> (usize, usize) {
    let n = |i: usize| c["size"][i].as_u64().unwrap() as usize;
    (n(0), n(1))
}

pub fn view(c: &Value) -> View<'_> {
    let v = &c["view"];
    let song = Song { title: text(&c["song"][0]), artist: text(&c["song"][1]), album: text(&c["song"][2]) };
    View {
        track: match text(&v["track"]) {
            "live" => Track::Live(song),
            "offline" => Track::Offline(song),
            _ => Track::None,
        },
        playing: v["playing"] == true,
        // with Spotify closed and nothing to show there are no modes
        shuffle: v["shuffle"] == true && v["track"] != "none",
        repeat: v["repeat"].as_u64().unwrap() as u8,
        liked: v["liked"] == true,
        can_like: v["can_like"] == true,
        hover: hit(&v["hover"]),
        pressed: hit(&v["pressed"]),
        volume: v["volume"].as_u64().map(|v| v as u8),
        sleep_min: v["sleep"].as_u64().map(|v| v as u32),
        play_r: v["play_r"].as_f64().unwrap(),
        list: None,
    }
}

pub fn strip(c: &Value) -> Strip {
    let s = &c["strip"];
    let num = |k: &str| s[k].as_f64().unwrap();
    Strip {
        frac: num("frac"),
        shown: num("shown"),
        end: num("end"),
        amp: num("amp"),
        phase: num("phase"),
        active: s["active"] == true,
    }
}

/// Shown in the side-by-side picture.
pub fn on_sheet(c: &Value) -> bool {
    let l = &c["look"];
    l["scale"] == 1.0 && l["bg"] != "clear" && c["view"]["hover"] == "next" && c["view"]["shuffle"] == true
}
