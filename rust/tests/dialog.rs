mod common;
#[path = "common/states.rs"]
mod states;

use common::fixture;
use coverglow::dialog::alarm::{AlarmDialog, Spot};
use coverglow::dialog::song::release_date;
use coverglow::dialog::history::HistoryDialog;
use coverglow::index::{Index, song_totals};
use serde_json::{Value, json};
use coverglow::dialog::Dialog;
use coverglow::dialog::connect::ConnectDialog;
use coverglow::dialog::recap::RecapDialog;
use coverglow::dialog::search::SearchDialog;
use coverglow::dialog::song::{Known, SongDialog};
use coverglow::draw::image::Rgb;
use coverglow::job::Job;
use coverglow::summary::year_data;
use coverglow::web::{FoundSong, song_info};
use std::sync::Arc;
use coverglow::summary::Days;
use coverglow::dialog::sheet::{PAD, Sheet, SheetEvent, Stop};
use coverglow::dialog::{ButtonKind, ButtonState, Deed, Kit, Outcome};
use coverglow::draw::painter::Ui;
use coverglow::lang::Lang;
use coverglow::palette::DEFAULT_SEED;
use coverglow::widget::{Background, Look, scheme};
use coverglow::win::window::{Event, Key};

const ALL: [Spot; 7] =
    [Spot::Step(0, 1), Spot::Step(0, -1), Spot::Step(1, 1), Spot::Step(1, -1), Spot::Switch, Spot::Save, Spot::Close];

fn dialog(ui: Ui, lang: Lang, time: &str) -> AlarmDialog {
    let look = Look { ui, light: false, accent: None, background: Background::Glass, scale: 1.25, lang };
    AlarmDialog::new(&look, scheme(&look, DEFAULT_SEED), 1.25, time)
}

fn click(d: &mut AlarmDialog, spot: Spot) -> Outcome {
    let (x, y) = d.place_of(spot).unwrap();
    d.event(Event::Press { x, y, screen: (0, 0) });
    d.event(Event::Release { x, y })
}

fn saved(d: &mut AlarmDialog) -> (bool, String) {
    match click(d, Spot::Save) {
        Outcome::Do(Deed::SaveAlarm { on, time }) => (on, time),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_alarm_time_is_saved() {
    let mut d = dialog(Ui::Material, Lang::En, "23:59");
    assert_eq!(saved(&mut d), (true, "23:59".into()));
    click(&mut d, Spot::Step(0, 1)); // both wrap around, each for itself
    click(&mut d, Spot::Step(1, 1));
    assert_eq!(saved(&mut d), (true, "00:00".into()));
    let (x, y) = d.place_of(Spot::Step(0, -1)).unwrap();
    d.event(Event::Wheel { x, y, up: false, ctrl: false });
    let (x, y) = d.place_of(Spot::Step(1, 1)).unwrap();
    d.event(Event::Wheel { x, y, up: false, ctrl: false });
    d.event(Event::Wheel { x: 1, y: 1, up: false, ctrl: false });
    let (x, y) = d.place_of(Spot::Switch).unwrap();
    d.event(Event::Press { x, y, screen: (0, 0) });
    d.event(Event::Release { x, y });
    assert_eq!(saved(&mut d), (false, "23:59".into()));
    for broken in ["", "8", "a:b", "-1:00"] {
        assert_eq!(saved(&mut dialog(Ui::Neu, Lang::Tr, broken)).1, "08:00", "{broken}");
    }
}

#[test]
fn a_button_counts_only_if_released_on_it() {
    let mut d = dialog(Ui::Material, Lang::En, "10:10");
    let (x, y) = d.place_of(Spot::Close).unwrap();
    d.event(Event::Press { x, y, screen: (0, 0) });
    assert_eq!(d.event(Event::Release { x: 1, y: 1 }), Outcome::Redraw);
    assert_eq!(click(&mut d, Spot::Close), Outcome::Close);
    // two fast clicks are two steps
    let (x, y) = d.place_of(Spot::Step(1, 1)).unwrap();
    click(&mut d, Spot::Step(1, 1));
    d.event(Event::DoubleClick { x, y, screen: (0, 0) });
    d.event(Event::Release { x, y });
    assert_eq!(saved(&mut d).1, "10:12");
}

#[test]
fn it_works_with_the_keyboard() {
    let mut d = dialog(Ui::Shadcn, Lang::En, "10:10");
    let mut key = |k| d.event(Event::Key(k));
    assert_eq!(key(Key::Enter), Outcome::Nothing);
    key(Key::Tab { back: false });
    key(Key::Space);
    key(Key::Tab { back: true }); // around: Close, then Save
    key(Key::Tab { back: true });
    assert_eq!(key(Key::Enter), Outcome::Do(Deed::SaveAlarm { on: true, time: "11:10".into() }));
    assert_eq!(key(Key::Escape), Outcome::Close);
}

#[test]
fn nothing_overlaps_or_sticks_out() {
    for ui in [Ui::Material, Ui::Shadcn, Ui::Neu] {
        for lang in [Lang::En, Lang::Tr] {
            let mut d = dialog(ui, lang, "08:00");
            assert_eq!((d.draw().w, d.draw().h), d.size);
            for spot in ALL {
                let (x, y) = d.place_of(spot).unwrap();
                assert_eq!(d.at(x, y), Some(spot));
                assert!((24..d.size.0 as i32 - 24).contains(&x) && (20..d.size.1 as i32 - 20).contains(&y));
            }
        }
    }
    // Python's window at the same display scaling: 493 x 416, 524 x 416, 531 x 470
    let size = |ui| dialog(ui, Lang::En, "08:00").size;
    for (got, want) in [(size(Ui::Material), (493, 416)), (size(Ui::Shadcn), (524, 416)), (size(Ui::Neu), (531, 470))] {
        assert!(got.0.abs_diff(want.0) <= 12 && got.1.abs_diff(want.1) <= 4, "{got:?}, Python {want:?}");
    }
}

/// A window of the part "dialogs", as it is there.
fn window_of(f: &common::Fixture, c: &Value) -> Box<dyn Dialog> {
    let (look, d) = (states::look(&c["look"]), &c["data"]);
    let dpi = look.scale;
    let mut w = states::widget();
    w.set_look(look);
    let cover = f.image::<3>(&c["cover"]);
    w.set_cover(Some(cover.clone()));
    let pal = scheme(&look, w.seed());
    let days: Days = serde_json::from_value(c["days"].clone()).unwrap();
    let none = Days::new();
    let index = Index::new(&days, &none);
    match c["kind"].as_str().unwrap() {
        "connect" => Box::new(ConnectDialog::new(&look, pal, dpi, d["reauth"] == true)),
        "search" => {
            let mut s = SearchDialog::new(&look, pal, dpi, d["connected"] == true);
            if d["connected"] == true {
                let song = |(i, it): (usize, &Value)| {
                    let small = c["small"].get(i % 4).map(|v| Arc::new(f.image::<3>(v)));
                    let text = |k: &str| it[k].as_str().unwrap().to_string();
                    (FoundSong { uri: text("uri"), name: text("name"), artist: text("artist"), secs: it["dur"].as_f64().unwrap(), cover: None }, small)
                };
                let songs = c["items"].as_array().unwrap().iter().enumerate().map(song).collect();
                s.search_with(Job::start(move || Ok(songs)), 0.0);
                while s.wake(0.0) != Outcome::Redraw {}
            }
            Box::new(s)
        }
        "song" => {
            let heard = song_totals(&days, &none, "Golden Hour Drive", "The Paper Moons").unwrap().describe("", look.lang).trim().to_string();
            let known = Known {
                title: "Golden Hour Drive".into(),
                artist: "The Paper Moons".into(),
                album: "Coastline".into(),
                id: None,
                secs: 214.0,
                liked: Some(true),
                heard,
            };
            let info = song_info(&c["track"]).0;
            let lookup = (d["loaded"] == true).then(|| Job::start(move || Ok((info, None))));
            let mut s = SongDialog::new(&look, pal, dpi, known, Some(&cover), lookup, 0.0);
            while s.due().is_some() {
                s.wake(0.0);
            }
            Box::new(s)
        }
        "history" => {
            let mut s = HistoryDialog::new(&look, pal, dpi, index, false, i32::MAX, 0.0);
            s.set_text(d["query"].as_str().unwrap().into());
            s.wake(0.0);
            Box::new(s)
        }
        _ => Box::new(RecapDialog::new(&look, pal, dpi, 2025, w.recap(2025, &year_data(&days, &none, 2025)), i32::MAX)),
    }
}

#[test]
fn windows_are_as_large_as_python_s() {
    let f = fixture("dialogs");
    for c in &f.cases {
        let ours = window_of(&f, c).draw();
        let (w, h) = (c["out"]["w"].as_u64().unwrap() as usize, c["out"]["h"].as_u64().unwrap() as usize);
        // Tk hints Poppins, so its lines are a little shorter; and its table doesn't grow with the display's scale
        let (wide, high) = match c["name"].as_str().unwrap() {
            "history neu" => (60, 180),
            name if name.contains("neu") || name == "search" => (8, 2),
            _ => (2, 2),
        };
        let (dw, dh) = (ours.w.abs_diff(w), ours.h.abs_diff(h));
        assert!(dw <= wide && dh <= high, "{}: {}x{}, Python {w}x{h}", c["name"], ours.w, ours.h);
    }
}

/// target/parity/dialog_….png: Python's window beside ours, for each window.
#[test]
#[ignore = "writes pictures to look at"]
fn windows_beside_python() {
    let f = fixture("dialogs");
    let pairs: Vec<_> = f.cases.iter().map(|c| (c, f.image::<3>(&c["out"]), window_of(&f, c).draw().to_rgb())).collect();
    for (c, python, ours) in &pairs {
        println!("{:18} {}x{}, Python {}x{}", c["name"].as_str().unwrap(), ours.w, ours.h, python.w, python.h);
        let (w, h) = (python.w + ours.w + 30, python.h.max(ours.h) + 20);
        let mut img = Rgb::new(w, h, [92, 98, 110]);
        img.paste(python, 10, 10);
        img.paste(ours, python.w as i32 + 20, 10);
        let name = c["name"].as_str().unwrap().replace(' ', "_");
        coverglow::picture::write_png(std::path::Path::new(&format!("target/parity/dialog_{name}.png")), &img).unwrap();
    }
}

#[test]
#[ignore = "writes pictures to look at"]
fn pictures() {
    for (i, ui) in [Ui::Material, Ui::Shadcn, Ui::Neu].into_iter().enumerate() {
        let mut d = dialog(ui, if i == 2 { Lang::Tr } else { Lang::En }, "08:00");
        for spot in ALL {
            println!("{spot:?} {:?}", d.place_of(spot));
        }
        let path = format!("target/parity/alarm{i}.png");
        coverglow::picture::write_png(std::path::Path::new(&path), &d.draw().to_rgb()).unwrap();
    }
}

// ---- search in the listening history

fn index(songs: usize) -> Index {
    let mut days = Days::new();
    for (day, sec) in [("2023-05-01", 60.0), ("2025-02-03", 30.0)] {
        let tracks: serde_json::Map<_, _> = (0..songs).map(|i| (format!("Song {i:03}\tBand"), json!(sec * (songs - i) as f64))).collect();
        days.insert(day.into(), serde_json::from_value(json!({"tracks": tracks, "counts": {"Song 000\tBand": 2}})).unwrap());
    }
    Index::new(&days, &Days::new())
}

fn history(songs: usize) -> HistoryDialog {
    let look = Look { ui: Ui::Material, light: false, accent: None, background: Background::Solid, scale: 1.0, lang: Lang::En };
    let mut d = HistoryDialog::new(&look, scheme(&look, (0.4, 0.5)), 1.0, index(songs), songs == 0, i32::MAX, 100.0);
    d.event(Event::FieldFocus(true), 100.0);
    d
}

/// Type this, and search at once.
fn enter(d: &mut HistoryDialog, text: &str) {
    d.event(Event::FieldFocus(true), 100.0);
    d.set_text(text.into());
    d.event(Event::Typed, 100.0);
    assert_eq!(d.event(Event::Key(Key::Enter), 100.0), Outcome::Redraw);
}

fn says(d: &HistoryDialog, text: &str) -> bool {
    d.texts().join("|").contains(text)
}

#[test]
fn it_searches_220_ms_after_the_last_letter() {
    let mut d = history(30);
    assert_eq!(d.due(), None);
    d.set_text("so".into());
    d.event(Event::Typed, 100.0);
    d.set_text("song".into());
    d.event(Event::Typed, 100.1);
    assert!((d.due().unwrap() - 100.32).abs() < 1e-9 && !says(&d, "Song 000"));
    assert_eq!(d.wake(100.33), Outcome::Redraw);
    assert!(d.due().is_none() && says(&d, "Song 000") && says(&d, "30 results"));
    assert_eq!(d.chosen(), Some(0)); // the_first_row_is_chosen
    d.set_text("song 02".into());
    d.event(Event::Typed, 101.0);
    d.event(Event::Key(Key::Enter), 101.0);
    assert!(d.due().is_none() && says(&d, "11 results"));
    enter(&mut d, "nothing like it");
    assert!(says(&d, "No matches") && d.chosen().is_none() && !says(&d, "Total"));
    enter(&mut d, " ");
    assert!(!says(&d, "No matches") && d.in_view().is_empty());
    // an old index is made anew first
    d.set_text("band".into());
    d.event(Event::Typed, 500.0);
    assert_eq!(d.wake(501.0), Outcome::Do(Deed::RenewIndex));
    d.set_index(index(2), 501.0);
    assert!(says(&d, "♪  Band") && says(&d, "3 results"));
    assert!(says(&history(0), "Import your Spotify data first")); // without_data_it_says_so
}

#[test]
fn rows_can_be_chosen() {
    let mut d = history(40);
    enter(&mut d, "song");
    let ([x, y, ..], ..) = d.areas();
    d.event(Event::Press { x: x + 50, y: y + 26 * 3 + 5, screen: (0, 0) }, 100.0);
    assert!(d.chosen() == Some(3) && !d.in_field() && says(&d, "Song 003 · Band|Total"));
    // details_and_years_follow_the_row
    assert!(says(&d, "First: 2023-05-01   ·   Last: 2025-02-03   ·   Most: 2023"));
    let mut key = |k| {
        d.event(Event::Key(k), 100.0);
        (d.chosen().unwrap(), d.in_view())
    };
    assert_eq!(key(Key::Down), (4, 0..14));
    assert_eq!(key(Key::PageDown), (18, 5..19));
    assert_eq!(key(Key::PageDown), (32, 19..33));
    assert_eq!(key(Key::PageDown), (39, 26..40));
    assert_eq!(key(Key::Down), (39, 26..40));
    assert_eq!(key(Key::Up), (38, 26..40));
    assert_eq!((0..3).map(|_| key(Key::PageUp)).last().unwrap(), (0, 0..14));
    // the arrow keys belong to the table only once Tab has reached it
    d.event(Event::FieldFocus(true), 100.0);
    d.event(Event::Key(Key::Down), 100.0);
    assert_eq!(d.chosen(), Some(0));
    d.event(Event::Key(Key::Tab { back: false }), 100.0);
    d.event(Event::Key(Key::Down), 100.0);
    assert_eq!(d.chosen(), Some(1));
}

#[test]
fn the_wheel_moves_three_rows() {
    let mut d = history(20);
    enter(&mut d, "song");
    let ([x, y, _, y1], ..) = d.areas();
    let mut wheel = |y, up| {
        d.event(Event::Wheel { x: x + 9, y, up, ctrl: false }, 100.0);
        d.in_view()
    };
    assert_eq!([wheel(y + 9, false), wheel(y + 9, false), wheel(y + 9, false)], [3..17, 6..20, 6..20]);
    assert_eq!([wheel(y1 + 50, true), wheel(y + 9, true), wheel(y + 9, true)], [6..20, 3..17, 0..14]);
    assert_eq!(d.chosen(), Some(0));
}

#[test]
fn the_scrollbar_moves_the_table() {
    let mut d = history(100);
    enter(&mut d, "song");
    let (_, [x, y0, _, y1], thumb) = d.areas();
    let (top, high) = thumb.unwrap();
    assert!(top == y0 && high < (y1 - y0) / 5);
    let press = |d: &mut HistoryDialog, y| d.event(Event::Press { x: x + 5, y, screen: (0, 0) }, 100.0);
    let to = |d: &mut HistoryDialog, y| d.event(Event::Move { x: 0, y, screen: (0, 0) }, 100.0);
    press(&mut d, top + 10);
    to(&mut d, 5000);
    assert_eq!(d.in_view(), 86..100);
    to(&mut d, (y0 + y1 - high) / 2 + 10);
    assert_eq!(d.in_view(), 43..57);
    to(&mut d, -500);
    assert_eq!(d.in_view(), 0..14);
    d.event(Event::Release { x: 0, y: 0 }, 100.0);
    to(&mut d, 5000);
    assert_eq!(d.in_view(), 0..14); // let go
    press(&mut d, y1 - 2);
    assert_eq!(d.in_view(), 14..28);
    press(&mut d, y0 + 1);
    assert_eq!(d.in_view(), 0..14);
    let mut few = history(14);
    enter(&mut few, "song");
    assert_eq!(few.areas().2, None);
}

#[test]
fn a_double_click_opens_spotify() {
    let mut d = history(3);
    let ([x, y, ..], ..) = d.areas();
    let twice = |d: &mut HistoryDialog, row: i32| d.event(Event::DoubleClick { x: x + 9, y: y + 26 * row + 3, screen: (0, 0) }, 100.0);
    assert_eq!(twice(&mut d, 0), Outcome::Nothing);
    enter(&mut d, "band");
    assert_eq!(twice(&mut d, 0), Outcome::Do(Deed::SearchSpotify("Band".into())));
    assert_eq!(twice(&mut d, 2), Outcome::Do(Deed::SearchSpotify("Song 001 Band".into())));
    assert_eq!(twice(&mut d, 9), Outcome::Nothing);
    let (x, y) = d.place_of("Open in Spotify").unwrap();
    d.event(Event::Press { x, y, screen: (0, 0) }, 100.0);
    assert_eq!(d.event(Event::Release { x, y }, 100.0), Outcome::Do(Deed::SearchSpotify("Song 001 Band".into())));
}

#[test]
fn release_dates_are_written_out() {
    let (en, tr) = (Lang::En, Lang::Tr);
    assert_eq!([release_date("2025-03-14", true, en), release_date("2025-03-14", true, tr)], ["14 March 2025", "14 Mart 2025"]);
    let [es, pl] = [Lang::Es, Lang::Pl].map(|lang| release_date("2025-03-14", true, lang));
    assert_eq!([es, pl], ["14 de marzo de 2025", "14 marca 2025"]);
    for odd in ["2025", "2025-03", "2025-13-40", "?"] {
        assert_eq!([release_date(odd, true, en), release_date(odd, false, en)], [odd, odd]);
    }
    assert_eq!(release_date("2025-01-01", false, en), "2025-01-01");
}

#[test]
fn dialog_parts_match_python() {
    let f = fixture("dialog_parts");
    let mut wrong = Vec::new();
    for c in &f.cases {
        let look = states::look(&c["look"]);
        let seed = serde_json::from_value(c["seed"].clone()).unwrap();
        let mut kit = Kit::new(&look, look.scale, scheme(&look, seed));
        for b in c["buttons"].as_array().unwrap() {
            let kind = match b["kind"].as_str().unwrap() {
                "filled" => ButtonKind::Filled,
                "tonal" => ButtonKind::Tonal,
                _ => ButtonKind::Text,
            };
            for (i, state) in [ButtonState::Normal, ButtonState::Hot, ButtonState::Pressed].into_iter().enumerate() {
                let got = kit.button_picture(b["text"].as_str().unwrap(), (kind, b["small"] == true), state);
                if let Some(d) = f.diff(&got, &b["out"][i]) {
                    wrong.push(format!("{} {kind:?} small={} {state:?}: {d}", c["look"], b["small"]));
                }
            }
        }
        for b in c["fields"].as_array().unwrap() {
            for (i, focus) in [false, true].into_iter().enumerate() {
                if let Some(d) = f.diff(&kit.field_picture(b["width"].as_f64().unwrap(), focus), &b["out"][i]) {
                    wrong.push(format!("{} field focus={focus}: {d}", c["look"]));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// A window with a field, two buttons (1, 2) and a link (3).
fn sheet() -> (Sheet<u8>, Kit) {
    let look = Look { ui: Ui::Material, light: false, accent: None, background: Background::Solid, scale: 1.0, lang: Lang::En };
    let (mut s, mut kit) = (Sheet::default(), Kit::new(&look, 1.0, scheme(&look, DEFAULT_SEED)));
    let ink = kit.pal["on_surface"];
    let (x, mut y) = PAD;
    y += s.link(&mut kit, (x, y), "a link", ((10, false), ink), 300, 3).1;
    y += s.field(&kit, (x, y), 400.0).1;
    let kinds = [("One", (ButtonKind::Filled, false), 1), ("Two", (ButtonKind::Text, true), 2)];
    y += s.buttons_from_right(&mut kit, (x + 400, y), 8, &kinds).1;
    s.size = ((2 * x + 400) as usize, (y + PAD.1) as usize);
    s.draw(&mut kit);
    (s, kit)
}

#[test]
fn tab_goes_through_field_and_buttons() {
    let (mut s, _) = sheet();
    assert_eq!(s.event(Event::FieldFocus(true)), SheetEvent::Redraw);
    assert_eq!(s.event(Event::Key(Key::Enter)), SheetEvent::Submit);
    let mut tab = |back| {
        s.event(Event::Key(Key::Tab { back }));
        s.focus.unwrap()
    };
    assert_eq!([false; 3].map(&mut tab), [Stop::Act(1), Stop::Act(2), Stop::Field]);
    assert_eq!([true; 3].map(&mut tab), [Stop::Act(2), Stop::Act(1), Stop::Field]);
    tab(false);
    s.event(Event::FieldFocus(false)); // comes after the change
    assert_eq!(s.event(Event::Key(Key::Space)), SheetEvent::Chosen(1));
    assert_eq!(s.event(Event::Key(Key::Escape)), SheetEvent::Close);
}

#[test]
fn a_sheets_button_counts_only_if_released_on_it() {
    let (mut s, _) = sheet();
    let press = |s: &mut Sheet<u8>, (x, y)| s.event(Event::Press { x, y, screen: (0, 0) });
    let (one, two, link) = (s.place_of(1).unwrap(), s.place_of(2).unwrap(), s.place_of(3).unwrap());
    assert_eq!(press(&mut s, one), SheetEvent::Redraw);
    assert_eq!(s.event(Event::Release { x: two.0, y: two.1 }), SheetEvent::Redraw);
    press(&mut s, one);
    assert_eq!(s.event(Event::Release { x: one.0, y: one.1 }), SheetEvent::Chosen(1));
    assert_eq!(press(&mut s, link), SheetEvent::Chosen(3)); // a link acts at once
    assert_eq!(press(&mut s, (1, 1)), SheetEvent::Nothing);
    press(&mut s, one);
    s.event(Event::LostMouse);
    assert_eq!(s.event(Event::Release { x: one.0, y: one.1 }), SheetEvent::Nothing);
}

#[test]
fn lines_are_as_high_as_in_tk() {
    let line = |ui, s, points| {
        let look = Look { ui, light: false, accent: None, background: Background::Solid, scale: s, lang: Lang::En };
        Kit::new(&look, s, scheme(&look, DEFAULT_SEED)).line((points, true))
    };
    for (s, points, want) in [(1.0, 9, [15, 16, 22]), (1.0, 10, [17, 17, 23]), (1.5, 10, [28, 27, 36]), (1.5, 15, [41, 41, 53]), (2.0, 16, [59, 58, 76])] {
        assert_eq!([Ui::Material, Ui::Shadcn, Ui::Neu].map(|ui| line(ui, s, points)), want, "{points} pt at {s}");
    }
}

#[test]
fn long_text_stays_inside() {
    let (mut s, mut kit) = sheet();
    let long = "A very long title that goes on and on, 夜明けのうたそして続く長い物語のはじまり ".repeat(4) + &"x".repeat(200);
    let ink = kit.pal["on_surface"];
    let (w, h) = s.text(&mut kit, PAD, &long, (16, true), ink, Some(330));
    assert!(w <= 330 + 6 && h > 100, "{w} x {h}");
    let (w, h) = s.text(&mut kit, PAD, "one\ntwo", (10, false), ink, None);
    assert!(h > w / 2);
}
