use coverglow::dialog::alarm::{AlarmDialog, Outcome, Spot};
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
        Outcome::Save { on, time } => (on, time),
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
    assert_eq!(key(Key::Enter), Outcome::Save { on: true, time: "11:10".into() });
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
