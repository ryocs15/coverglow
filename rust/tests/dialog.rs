mod common;
#[path = "common/states.rs"]
mod states;

use common::fixture;
use coverglow::dialog::alarm::{AlarmDialog, Spot};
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
    y += s.link(&mut kit, (x, y), "a link", (10, false), ink, 300, 3).1;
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
fn long_text_stays_inside() {
    let (mut s, mut kit) = sheet();
    let long = "A very long title that goes on and on, 夜明けのうたそして続く長い物語のはじまり ".repeat(4) + &"x".repeat(200);
    let ink = kit.pal["on_surface"];
    let (w, h) = s.text(&mut kit, PAD, &long, (16, true), ink, Some(330));
    assert!(w <= 330 + 6 && h > 100, "{w} x {h}");
    let (w, h) = s.text(&mut kit, PAD, "one\ntwo", (10, false), ink, None);
    assert!(h > w / 2);
}
