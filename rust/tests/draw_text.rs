mod common;

use coverglow::draw::bidi::visual;
use coverglow::draw::image::Rgba;
use coverglow::draw::painter::Ui;
use coverglow::draw::text::{Anchor, FontDirs, IconFont, TextFont, Weight, fit_text, wrap_text};

fn dirs() -> FontDirs {
    FontDirs::system()
}

#[test]
fn text_matches_python() {
    let f = common::fixture("text");
    let mut bad = Vec::new();
    let mut fonts: Vec<(String, TextFont)> = Vec::new();
    for c in &f.cases {
        let num = |k: &str| c[k].as_f64().unwrap();
        let mut img: Rgba = f.image(&c["src"]);
        if let Some(glyph) = c["icon"].as_str() {
            let mut font = IconFont::new(&dirs(), num("px"), num("scale"));
            font.draw(&mut img, num("x"), num("y"), glyph.chars().next().unwrap(), [250, 200, 90]);
            assert_eq!(f.diff(&img, &c["out"]), None, "{c}");
            continue;
        }
        let bold = c["bold"] == true;
        let key = format!("{} {} {} {bold}", c["ui"], c["scale"], c["px"]);
        if fonts.last().is_none_or(|(k, _)| *k != key) {
            let weight = if bold { Weight::Semibold } else { Weight::Regular };
            let ui = Ui::from_config(c["ui"].as_str().unwrap());
            fonts.push((key, TextFont::new(&dirs(), ui, weight, num("px"), num("scale"))));
        }
        let font = &mut fonts.last_mut().unwrap().1;
        let text = c["text"].as_str().unwrap();
        if text == "مرحبا" {
            continue; // Python draws it backwards
        }
        let anchor = match c["anchor"].as_str().unwrap() {
            "la" => Anchor::LA,
            "lm" => Anchor::LM,
            "mm" => Anchor::MM,
            _ => Anchor::RM,
        };
        assert_eq!((font.asc, font.desc), (num("asc") as i32, num("desc") as i32), "{c}");
        let fill = serde_json::from_value(c["fill"].clone()).unwrap();
        let what = format!("{} {} px {text:?} {}", fonts_key(c), c["px"], c["anchor"]);
        if font.length(text) != num("len") {
            bad.push(format!("{what}: {} wide instead of {}", font.length(text), num("len")));
            continue;
        }
        font.draw(&mut img, num("x"), num("y"), text, fill, anchor);
        if let Some(diff) = f.diff(&img, &c["out"]) {
            bad.push(format!("{what}: {diff}"));
        }
        for (i, w) in c["widths"].as_array().unwrap().iter().enumerate() {
            let w = w.as_f64().unwrap();
            assert_eq!(fit_text(text, font, w), c["fit"][i].as_str().unwrap(), "{what} in {w}");
            let lines: Vec<String> = serde_json::from_value(c["wrap"][i].clone()).unwrap();
            assert_eq!(wrap_text(text, font, w, 1 + i % 3), lines, "{what} in {w}");
        }
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), f.cases.len(), bad[..bad.len().min(12)].join("\n"));
}

fn fonts_key(c: &serde_json::Value) -> String {
    format!("{} x{} bold={}", c["ui"], c["scale"], c["bold"])
}

#[test]
fn a_missing_font_falls_back() {
    let empty = tempfile::tempdir().unwrap();
    let nowhere = FontDirs { windows: empty.path().into() };
    let mut img = Rgba::new(80, 30, [0; 4]);
    let mut font = TextFont::new(&nowhere, Ui::Material, Weight::Regular, 14.0, 1.0);
    font.draw(&mut img, 2.0, 2.0, "Tidal 夜 🎵", [255; 4], Anchor::LA);
    IconFont::new(&nowhere, 18.0, 1.0).draw(&mut img, 40.0, 15.0, '\u{E769}', [255; 3]);
    assert_eq!(font.length("Tidal"), 0.0);
    assert!(font.asc > 0 && img.data.iter().all(|v| *v == 0));
    assert_eq!(wrap_text("a b", &mut font, 10.0, 2), ["a b"]);

    // Geist and Poppins are part of the program
    assert!(TextFont::new(&nowhere, Ui::Neu, Weight::Regular, 14.0, 1.0).length("Tidal") > 0.0);

    // Windows 10 has no Segoe Fluent Icons; Segoe UI Semibold may be missing
    let windows = dirs().windows;
    for name in ["segoeui.ttf", "segmdl2.ttf"] {
        std::fs::copy(windows.join(name), empty.path().join(name)).unwrap();
    }
    let mut font = TextFont::new(&nowhere, Ui::Material, Weight::Semibold, 14.0, 1.0);
    let mut segoe = TextFont::new(&dirs(), Ui::Material, Weight::Regular, 14.0, 1.0);
    assert_eq!(font.length("Tidal Lines"), segoe.length("Tidal Lines"));
    IconFont::new(&nowhere, 18.0, 1.0).draw(&mut img, 40.0, 15.0, '\u{E769}', [255; 3]);
    assert!(img.data.iter().any(|v| *v != 0));
}

/// Is this text drawn with real letters? Characters without one are all the same box.
fn readable(font: &mut TextFont, letters: [&str; 2]) -> bool {
    let [a, b] = letters.map(|text| {
        let mut img = Rgba::new(60, 60, [0; 4]);
        font.draw(&mut img, 15.0, 30.0, text, [255; 4], Anchor::LM);
        img
    });
    a != b
}

#[test]
fn hebrew_arabic_and_georgian_are_readable_in_every_design() {
    for ui in [Ui::Material, Ui::Shadcn, Ui::Neu] {
        for weight in [Weight::Regular, Weight::Semibold] {
            let mut font = TextFont::new(&dirs(), ui, weight, 24.0, 1.0);
            for letters in [["ש", "ל"], ["ع", "ب"], ["ა", "ქ"]] {
                assert!(readable(&mut font, letters), "{ui:?} {weight:?} {letters:?}");
            }
        }
    }
}

#[test]
fn hebrew_and_arabic_are_drawn_from_right_to_left() {
    // what stands on the screen, from left to right
    for (text, seen) in [
        ("Song (Live)", "Song (Live)"),
        ("שלום עולם", "םלוע םולש"),
        ("Song שלום (Live)", "Song םולש (Live)"),
        ("שלום (Live) 2019", "2019 (Live) םולש"),
        ("(שלום)", "(םולש)"),
        ("שלום 3:45 עולם", "םלוע 3:45 םולש"),
        ("שלום…", "…םולש"),
        ("Song · שלום עולם", "Song · םלוע םולש"),
        ("\u{5E9}\u{5B8}\u{5C1}\u{5DC}\u{5D5}\u{5B9}\u{5DD}", "\u{5DD}\u{5B9}\u{5D5}\u{5DC}\u{5C1}\u{5B8}\u{5E9}"), // vowels go before their letter
        ("مرحبا", "\u{FE8E}\u{FE92}\u{FEA3}\u{FEAE}\u{FEE3}"),
        ("سلام", "\u{FEE1}\u{FEFC}\u{FEB3}"), // lam and alef are one sign
        ("بَب", "\u{FE90}\u{64E}\u{FE91}"),   // a vowel doesn't part two letters
        ("گچ", "\u{FB7B}\u{FB94}"),           // Persian
        ("ء", "\u{FE80}"),
    ] {
        assert_eq!(visual(text), seen, "{text}");
    }
}

/// The mark comes right after a space, which is in the design's own font.
#[test]
fn a_mark_after_a_space_is_no_box() {
    for ui in [Ui::Shadcn, Ui::Neu] {
        let mut font = TextFont::new(&dirs(), ui, Weight::Regular, 24.0, 1.0);
        let mut width = |text: &str| font.length(text);
        assert_eq!(width("\u{628}\u{64C} \u{62C}"), width("\u{628} \u{62C}"), "{ui:?}"); // a mark has no width, a box has
    }
}

#[test]
fn indian_scripts_are_readable_with_the_font_file_of_older_windows() {
    let folder = tempfile::tempdir().unwrap();
    let nirmala = ["Nirmala.ttc", "Nirmala.ttf"].map(|n| dirs().windows.join(n)).into_iter().find(|p| p.exists());
    std::fs::copy(nirmala.unwrap(), folder.path().join("Nirmala.ttf")).unwrap();
    let older = FontDirs { windows: folder.path().into() };
    assert!(readable(&mut TextFont::new(&older, Ui::Shadcn, Weight::Regular, 24.0, 1.0), ["ह", "न"]));
}
