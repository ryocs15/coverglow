mod common;
#[path = "common/states.rs"]
mod states;

use common::Fixture;
use coverglow::draw::image::Image;
use coverglow::widget::Widget;
use serde_json::{Value, json};
use states::{hit, text, widget};
use std::path::Path;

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
    let want = c["hits"].as_array().unwrap();
    let same = hits.len() == want.len()
        && hits.iter().zip(want).all(|(h, w)| {
            let near = |got: f64, i: usize| (got - w[i].as_f64().unwrap()).abs() < 1e-9;
            hit(&w[0]) == Some(h.hit) && near(h.x0, 1) && near(h.y0, 2) && near(h.x1, 3) && near(h.y1, 4)
        });
    if !same {
        return Err(format!("click areas {hits:?} instead of {want:?}"));
    }
    if json!(w.strip_y()) != c["strip_y"] {
        return Err(format!("strip at {}", w.strip_y()));
    }
    let strip = w.strip(&base, &states::strip(c));
    if let Some(diff) = f.diff(&strip, &c["out_strip"]) {
        save(c, "strip", &strip);
        return Err(format!("strip: {diff}"));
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

fn report(bad: Vec<String>, of: usize) {
    assert!(bad.is_empty(), "{} of {of}:\n{}", bad.len(), bad[..bad.len().min(15)].join("\n"));
}

#[test]
fn the_widget_matches_python() {
    let f = common::fixture("widget");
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
    // 77 has no factor in common with the number of states, so this visits each once
    let n = f.cases.len();
    assert!(!n.is_multiple_of(7) && !n.is_multiple_of(11));
    let order = (0..n).map(|i| &f.cases[i * 77 % n]);
    report(order.filter_map(|c| check(&mut w, &f, c).err().map(|e| format!("{}: {e}", c["name"]))).collect(), n);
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
