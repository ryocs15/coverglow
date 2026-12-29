mod common;

use coverglow::motion::{ColorFade, Level, Wave, next_alpha, play_radius, target_alpha};
use coverglow::palette::{DEFAULT_SEED, build_scheme, mix_scheme};
use serde_json::Value;

#[test]
fn motion_matches_python() {
    let f = common::fixture("motion").all;
    let (mut level, mut wave, mut r) = (Level::default(), Wave::default(), 18.0);
    for (i, c) in f["frames"].as_array().unwrap().iter().enumerate() {
        let num = |k: &str| c[k].as_f64().unwrap();
        let on = |k: &str| c[k] == true;
        let react = on("react") && on("wave") && on("playing");
        level.step(num("now"), react.then(|| num("peak")));
        let (radius, turning) = play_radius(r, num("dt"), on("playing"));
        r = radius;
        let waving = wave.step(num("dt"), on("playing") && on("wave"), on("react").then_some(level.value));
        for (name, got) in [("level", level.value), ("play_r", r), ("amp", wave.amp), ("phase", wave.phase)] {
            assert!((got - num(name)).abs() < 1e-9, "frame {i}: {name} {got} instead of {}", num(name));
        }
        assert_eq!(turning || waving, on("moving"), "frame {i}");
    }
}

#[test]
fn window_fade_matches_python() {
    let f = common::fixture("motion").all;
    let int = |v: &Value| v.as_u64().unwrap() as u8;
    for c in f["fades"].as_array().unwrap() {
        assert_eq!(next_alpha(int(&c[0]), int(&c[1]), c[2].as_f64().unwrap()), int(&c[3]), "{c}");
    }
    for c in f["targets"].as_array().unwrap() {
        let [opacity, idle] = [0, 1].map(|i| c[i].as_f64().unwrap());
        assert_eq!(target_alpha(opacity, idle, c[2] == true, c[3] == true), int(&c[4]), "{c}");
    }
}

#[test]
fn colours_fade_in_half_a_second() {
    let (a, b) = (build_scheme(DEFAULT_SEED, false), build_scheme(DEFAULT_SEED, true));
    let mut fade = ColorFade::default();
    assert!(fade.step(0.1).is_none()); // nothing to do
    fade.start(a.clone(), b.clone());
    assert_eq!(fade.step(0.25).unwrap(), mix_scheme(&a, &b, 1.0 - 0.5_f64.powi(3)));
    assert_eq!(fade.step(0.3).unwrap(), b);
    assert!(fade.step(0.1).is_none());
}
