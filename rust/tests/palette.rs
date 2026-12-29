use coverglow::palette::*;
use serde_json::Value;

/// Python's (Turkish) theme names; they are never stored, so the Rust table uses English ones.
fn english(python: &str) -> &'static str {
    match python {
        "" => "base",
        "kum" => "sand",
        "buz" => "ice",
        "adacayi" => "sage",
        "lavanta" => "lavender",
        "gul" => "rose",
        "nane" => "mint",
        "seftali" => "peach",
        "gece" => "night",
        "orman" => "forest",
        "kahve" => "coffee",
        "grafit" => "graphite",
        "okyanus" => "ocean",
        "erik" => "plum",
        other => panic!("unknown theme {other}"),
    }
}

fn rgb(v: &Value) -> Rgb {
    [0, 1, 2].map(|i| v[i].as_u64().unwrap() as u8)
}

fn floats(v: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| v[i].as_f64().unwrap())
}

#[test]
fn neumorphic_theme_follows_the_cover() {
    assert_eq!(pick_neu((0.58, 0.6), true), "ice"); // blue cover, light
    assert_eq!(pick_neu((0.78, 0.6), false), "plum"); // purple cover, dark
    assert_eq!(pick_neu((0.1, 0.05), true), "base");
    assert_eq!(pick_neu((0.1, 0.05), false), "graphite");
    let p = build_neu(true, (0.58, 0.6));
    assert_eq!((p["surface"], p["hi"]), ([0xe4, 0xeb, 0xf2], [0xfb, 0xfd, 0xff]));
}

#[test]
fn shadcn_from_cover_uses_the_nearest_shadcn_theme() {
    assert_eq!(pick_shadcn((0.6, 0.65)), Some("blue"));
    assert_eq!(pick_shadcn((0.0, 0.7)), Some("red"));
    assert_eq!(pick_shadcn((0.3, 0.05)), None); // grey cover: plain zinc
    let p = build_shadcn(false, None, Some("blue"));
    assert_eq!(p["primary"], oklch(0.424, 0.199, 265.638));
}

#[test]
fn accent_text_is_made_readable() {
    let (bg, tx) = (hexc("#e9eaec"), hexc("#4a4d55"));
    let c = readable(hexc("#8fb996"), bg, tx, 4.5); // RYOCS green on its light card: 1.8:1 as is
    let (lc, lb) = (lum(c), lum(bg));
    assert!((lc.max(lb) + 0.05) / (lc.min(lb) + 0.05) >= 4.5 && c != tx, "{c:?}");
    let dark = hexc("#28342a");
    assert_eq!(readable(dark, bg, tx, 4.5), dark); // already readable: unchanged
}

#[test]
fn palettes_match_python() {
    let g: Value = serde_json::from_str(include_str!("golden/palette.json")).unwrap();
    for c in g["cases"].as_array().unwrap() {
        let seed = (c["seed"][0].as_f64().unwrap(), c["seed"][1].as_f64().unwrap());
        let light = c["light"].as_bool().unwrap();
        let pick = pick_shadcn(seed);
        assert_eq!(pick, c["pick_shadcn"].as_str(), "{seed:?}");
        assert_eq!(pick_neu(seed, light), english(c["pick_neu"].as_str().unwrap()), "{seed:?} {light}");
        for (name, got) in [
            ("scheme", build_scheme(seed, light)),
            ("shadcn", build_shadcn(light, None, None)),
            ("shadcn_accent", build_shadcn(light, Some(seed), None)),
            ("shadcn_theme", build_shadcn(light, None, pick)),
            ("neu", build_neu(light, seed)),
        ] {
            let want = c[name].as_object().unwrap();
            assert_eq!(got.len(), want.len(), "{name}");
            for (key, colour) in want {
                assert_eq!(got[key.as_str()], rgb(colour), "{name} {key} {seed:?} light={light}");
            }
        }
    }
    for c in g["oklch"].as_array().unwrap() {
        let [l, ch, h] = floats(&c[0]);
        assert_eq!(oklch(l, ch, h), rgb(&c[1]));
    }
    for c in g["mix"].as_array().unwrap() {
        assert_eq!(mix(rgb(&c[0]), rgb(&c[1]), c[2].as_f64().unwrap()), rgb(&c[3]), "{c}");
    }
    for c in g["readable"].as_array().unwrap() {
        assert_eq!(readable(rgb(&c[0]), rgb(&c[1]), rgb(&c[2]), 4.5), rgb(&c[3]), "{c}");
    }
}

#[test]
fn a_mixed_scheme_has_the_keys_of_both() {
    let (neu, zinc) = (build_neu(true, DEFAULT_SEED), build_shadcn(true, None, None));
    let m = mix_scheme(&neu, &zinc, 1.0);
    assert!(!m.contains_key("hi") && m == zinc); // neu has extra hi / lo keys
}
