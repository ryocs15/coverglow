mod common;
#[path = "common/states.rs"]
mod states;

use common::Fixture;
use coverglow::draw::image::{Image, Rgba};
use coverglow::widget::{HitBox, Body, ListRow, ListView, Hit, LyricsView, StatsView, Tab, Thumb, Top, View, Widget};
use coverglow::dialog::recap::shrink;
use coverglow::summary::{Bar, Period, Summary, YearData};
use serde_json::{Value, json};
use states::{hit, text, widget};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// Draw one state and compare picture, strip and click areas.
fn check(w: &mut Widget, f: &Fixture, c: &Value) -> Result<(), String> {
    states::prepare(w, f, c);
    if json!(w.seed()) != c["seed"] {
        return Err(format!("seed {:?}", w.seed()));
    }
    let (base, hits) = w.base(&states::view(c), states::size(c));
    if let Some(diff) = f.diff(&base, &c["out"]) {
        save(c, "base", &base);
        return Err(format!("base: {diff}"));
    }
    same_hits(&hits, &c["hits"])?;
    if json!(w.strip_y()) != c["strip_y"] {
        return Err(format!("strip at {}", w.strip_y()));
    }
    let strip = w.strip(&base, &states::strip(c));
    if let Some(diff) = f.diff(&strip, &c["out_strip"]) {
        save(c, "strip", &strip);
        return Err(format!("strip: {diff}"));
    }
    let scroll = c["scroll"].as_array().map_or(&[][..], |s| s);
    if w.marquee_offset(0.0).is_some() == scroll.is_empty() {
        return Err("the title scrolls or not".into());
    }
    for m in scroll {
        let off = w.marquee_offset(m[0].as_f64().unwrap());
        let (img, x, y) = w.marquee(&base, off.unwrap()).unwrap();
        if json!([off, x, y]) != json!([m[1], m[2], m[3]]) {
            return Err(format!("title at {off:?} {x} {y} instead of {m}"));
        }
        if let Some(diff) = f.diff(&img, &m[4]) {
            return Err(format!("title after {} s: {diff}", m[0]));
        }
    }
    Ok(())
}

/// Keep a wrong picture as target/parity/<name> <part>.pam (opens in most image viewers).
fn save(c: &Value, part: &str, img: &Image<4>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/parity");
    let name = text(&c["name"]).replace([':', '='], "");
    let head = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", img.w, img.h);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{name} {part}.pam")), [head.as_bytes(), &img.data].concat()).unwrap();
}

/// Click areas as Python has them.
fn same_hits(hits: &[HitBox], want: &Value) -> Result<(), String> {
    let want = want.as_array().unwrap();
    let same = hits.len() == want.len()
        && hits.iter().zip(want).all(|(h, w)| {
            let near = |got: f64, i: usize| (got - w[i].as_f64().unwrap()).abs() < 1e-9;
            hit(&w[0]) == Some(h.hit) && near(h.x0, 1) && near(h.y0, 2) && near(h.x1, 3) && near(h.y1, 4)
        });
    if same { Ok(()) } else { Err(format!("click areas {hits:?} instead of {want:?}")) }
}

/// The list of a case.
fn list(l: &Value, thumbs: &[Rc<Rgba>], lines: Vec<(Option<f64>, String)>) -> ListView {
    let texts = |v: &Value| v.as_str().map(String::from);
    let body = match text(&l["kind"]) {
        "rows" => Body::Rows {
            rows: l["items"].as_array().unwrap().iter().map(|r| ListRow {
                title: text(&r[0]).into(),
                sub: text(&r[1]).into(),
                right: text(&r[2]).into(),
                thumb: match &r[3] {
                    Value::Number(i) => Thumb::Cover(thumbs[i.as_u64().unwrap() as usize].clone()),
                    Value::String(_) => Thumb::Calendar,
                    _ => Thumb::Empty,
                },
            }).collect(),
            offline: l["note"] == true,
            scroll: l["scroll"].as_array().map(|s| (s[0].as_u64().unwrap() as usize, s[1].as_u64().unwrap() as usize)),
        },
        "text" => Body::Text(text(&l["text"]).into()),
        "connect" => Body::Connect([0, 1].map(|i| text(&l["text"][i]).into())),
        _ => Body::Lyrics(LyricsView {
            message: texts(&l["message"]),
            lines: Arc::new(lines),
            synced: l["synced"] == true,
            current: l["cur"].as_u64().map(|i| i as usize),
            offset: l["off"].as_f64().unwrap(),
        }),
    };
    ListView { tab: Tab::from_config(text(&l["tab"])), collapsed: l["collapsed"] == true, rows: l["rows"].as_u64().unwrap() as usize, body }
}

fn check_list(w: &mut Widget, f: &Fixture, c: &Value) -> Result<(), String> {
    states::prepare(w, f, c);
    let l = &c["list"];
    let thumbs: Vec<_> = c["covers"].as_array().unwrap().iter().map(|v| Rc::new(w.thumb(&f.image(v)))).collect();
    let lines: Vec<_> = l["lines"].as_array().into_iter().flatten().map(|v| (v[0].as_f64(), text(&v[1]).to_string())).collect();
    compare_card(w, f, c, &list(l, &thumbs, lines), hit(&l["hover"]))
}

fn compare_card(w: &mut Widget, f: &Fixture, c: &Value, list: &ListView, hover: Option<Hit>) -> Result<(), String> {
    let view = View { list: Some(list), hover, ..states::view(c) };
    let (base, hits) = w.base(&view, states::size(c));
    if json!(w.height(view.list)) != json!(c["height"].as_f64()) {
        return Err(format!("height {} instead of {}", w.height(view.list), c["height"]));
    }
    let [x0, y0, x1, y1] = [0, 1, 2, 3].map(|i| c["box"][i].as_i64().unwrap() as i32);
    let base = base.crop(x0, y0, x1, y1);
    if let Ok(dir) = std::env::var("COVERGLOW_SHEET") {
        // for `golden_draw.py lists`
        let part = if matches!(list.body, Body::Stats(_)) { "stats_card" } else { "list_card" };
        std::fs::write(Path::new(&dir).join(format!("{part} {}.rgba", text(&c["name"]))), &base.data).unwrap();
    }
    if let Some(diff) = f.diff(&base, &c["out"]) {
        save(c, "list", &base);
        return Err(diff);
    }
    same_hits(&hits, &c["hits"])
}

fn check_stats(w: &mut Widget, f: &Fixture, c: &Value) -> Result<(), String> {
    states::prepare(w, f, c);
    let (sum, st) = (&c["sum"], &c["stats"]);
    fn get<T: serde::de::DeserializeOwned>(v: &Value) -> T {
        serde_json::from_value(v.clone()).unwrap()
    }
    let period = |v: &Value| v.as_str().map(Period::from_config);
    let bar = |b: &Value| Bar { label: get(&b[0]), seconds: get(&b[1]), opens: period(&b[2]), now: get(&b[3]) };
    let stats = StatsView {
        sum: Summary {
            tiles: get(&sum["tiles"]),
            top_artists: get(&sum["top_a"]),
            top_tracks: get(&sum["top_t"]),
            title: get(&sum["title"]),
            up: period(&sum["up"]),
            grid: get(&sum["grid"]),
            bars: sum["bars"].as_array().unwrap().iter().map(bar).collect(),
        },
        period: period(&st["period"]).unwrap(),
        top: Top::from_config(text(&st["top"])),
        last_year: get(&c["last_year"]),
        since: get(&c["since"]),
    };
    let list = ListView { tab: Tab::Stats, collapsed: false, rows: 3, body: Body::Stats(Rc::new(stats)) };
    compare_card(w, f, c, &list, hit(&st["hover"]))
}

fn report(bad: Vec<String>, of: usize) {
    assert!(bad.is_empty(), "{} of {of}:\n{}", bad.len(), bad[..bad.len().min(15)].join("\n"));
}

#[test]
fn the_widget_matches_python() {
    all_match("widget", check);
}

#[test]
fn mini_mode_matches_python() {
    all_match("mini", check);
}

#[test]
fn the_list_matches_python() {
    all_match("list_card", check_list);
}

#[test]
fn stats_match_python() {
    all_match("stats_card", check_stats);
}

fn all_match(part: &str, check: fn(&mut Widget, &Fixture, &Value) -> Result<(), String>) {
    let f = common::fixture(part);
    let one = |c: &Value| check(&mut widget(), &f, c).err().map(|e| format!("{}: {e}", c["name"]));
    // a new widget opens every font again, so spread the states over a few threads
    let bad = std::thread::scope(|s| {
        let parts: Vec<_> = f.cases.chunks(f.cases.len().div_ceil(6)).collect();
        let jobs: Vec<_> =
            parts.into_iter().map(|p| s.spawn(move || p.iter().filter_map(one).collect::<Vec<_>>())).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    report(bad, f.cases.len());
}

#[test]
fn one_painter_draws_all_states_in_any_order() {
    let f = common::fixture("widget");
    let mut w = widget();
    let mini = common::fixture("mini");
    // 77 has no factor in common with the number of states, so this visits each once
    let n = f.cases.len();
    assert!(!n.is_multiple_of(7) && !n.is_multiple_of(11));
    let mut bad = Vec::new();
    for i in 0..n {
        // normal and mini in turn
        for (f, c) in [(&f, &f.cases[i * 77 % n]), (&mini, &mini.cases[i % mini.cases.len()])] {
            bad.extend(check(&mut w, f, c).err().map(|e| format!("{}: {e}", c["name"])));
        }
    }
    report(bad, n);
}

#[test]
fn an_impossible_progress_does_not_crash() {
    let f = common::fixture("widget");
    let c = &f.cases[0];
    let mut w = widget();
    states::prepare(&mut w, &f, c);
    let (base, _) = w.base(&states::view(c), states::size(c));
    let mut strip = |frac| w.strip(&base, &coverglow::widget::Strip { frac, ..states::strip(c) });
    let (empty, full) = (strip(0.0), strip(1.0));
    assert!(strip(f64::INFINITY) == full && strip(7.0) == full && strip(-3.0) == empty);
    strip(f64::NAN);
}

#[test]
fn the_recap_matches_python() {
    let f = common::fixture("recap");
    let one = |c: &Value| {
        fn get<T: serde::de::DeserializeOwned>(v: &Value) -> T {
            serde_json::from_value(v.clone()).unwrap()
        }
        let mut w = states::widget();
        w.set_look(states::look(&c["look"]));
        w.set_cover(Some(f.image(&c["cover"])));
        let d = &c["data"];
        let data = YearData {
            total: d["total"].as_f64().unwrap(),
            plays: get(&d["plays"]),
            months: get(&d["months"]),
            weekdays: get(&d["wdays"]),
            hours: get(&d["hours"]),
            streak: get(&d["streak"]),
            artists: get(&d["artists"]),
            songs: get(&d["tracks"]),
        };
        let got = w.recap(2025, &data);
        assert_eq!(f.diff(&got, &c["out"]), None, "{:.300}", c.to_string());
        assert_eq!(f.diff(&shrink(&got, 720), &c["small"]), None, "small {:.300}", c.to_string());
    };
    std::thread::scope(|s| f.cases.chunks(3).for_each(|part| _ = s.spawn(move || part.iter().for_each(one))));
}

/// The empty cards are kept between two drawings: after any change they have to be new ones.
#[test]
fn a_kept_card_never_shows_an_old_look() {
    let f = common::fixture("widget");
    for c in f.cases.iter().filter(|c| c["look"]["bg"] == "glass").take(12) {
        let fresh = |change: &dyn Fn(&mut Widget)| {
            let mut w = widget();
            states::prepare(&mut w, &f, c);
            change(&mut w);
            w.base(&states::view(c), states::size(c)).0
        };
        let mut kept = widget();
        states::prepare(&mut kept, &f, c);
        let pink = kept.palette().iter().map(|(k, _)| (*k, [250, 40, 160])).collect::<coverglow::palette::Palette>();
        let behind = f.image::<3>(&c["behind"]).map(|v| 255 - v);
        let mut look = states::look(&c["look"]);
        look.light = !look.light;
        let same = |w: &mut Widget, change: &dyn Fn(&mut Widget), what: &str| {
            for _ in 0..2 {
                assert!(w.base(&states::view(c), states::size(c)).0 == fresh(change), "{what}: {c:.200}");
            }
        };
        same(&mut kept, &|_| {}, "as it was");
        kept.set_palette(pink.clone());
        same(&mut kept, &|w| w.set_palette(pink.clone()), "colours");
        kept.set_glass(Some(behind.clone()));
        same(&mut kept, &|w| { w.set_palette(pink.clone()); w.set_glass(Some(behind.clone())) }, "wallpaper");
        kept.set_look(look);
        same(&mut kept, &|w| { w.set_glass(Some(behind.clone())); w.set_look(look) }, "light or dark");
    }
}
