mod common;

use coverglow::app::{App, Desktop, Pane, grow};
use coverglow::config::Config;
use coverglow::draw::image::{Rgb, Rgba};
use coverglow::media::Command;
use coverglow::paths::AppPaths;
use coverglow::player::TrackState;
use coverglow::sound::Clock;
use coverglow::store::read_json;
use coverglow::win::desktop::{Monitor, Rect};
use coverglow::dialog::alarm::Spot;
use coverglow::palette::Rgb as Color;
use coverglow::win::hotkeys::Shortcut;
use coverglow::win::window::{Event, Key};
use serde_json::{Value, json};
use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;
use std::sync::Arc;
use tempfile::TempDir;

/// What the made-up desktop saw, and what it answers.
#[derive(Default)]
struct World {
    full: u32,
    parts: u32,
    moves: Vec<(i32, i32)>,
    rows: usize,
    at: (i32, i32),
    alpha: u8,
    hand: bool,
    st: TrackState,
    commands: Vec<Command>,
    opened: Vec<Option<String>>,
    volume: Option<f64>,
    peak: f64,
    light: bool,
    covered: bool,
    /// The window of the app under the mouse; None: none.
    under_mouse: Option<Pane>,
    toast: Option<ToastWindow>,
    dialog: bool,
    raised: u32,
    /// A game or film in front, and whether it shows the mouse.
    fullscreen: Option<Rect>,
    mouse_hidden: bool,
    desktop_in_front: bool,
    shortcuts: bool,
    talk: f64,
    copied: Vec<String>,
    copying_fails: bool,
    saved: Vec<String>,
    saving_fails: bool,
    broken: bool,
    /// The menu's window: how it was shown.
    menu: Option<MenuWindow>,
    menus_opened: u32,
    cursor: (i32, i32),
    mouse_down: bool,
    menu_lost_focus: bool,
    on_top: Option<bool>,
    monitors: Vec<Monitor>,
}

#[derive(Default)]
struct MenuWindow {
    drawn: u32,
    at: (i32, i32),
    height: usize,
    alphas: Vec<u8>,
}

#[derive(Default)]
struct ToastWindow {
    drawn: u32,
    alpha: u8,
    at: (i32, i32),
    through: bool,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Desktop for Fake {
    fn show(&mut self, pane: Pane, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>) {
        let mut w = self.0.borrow_mut();
        if pane == Pane::Menu {
            let m = w.menu.as_mut().expect("the menu is open");
            (m.drawn, m.at, m.height) = (m.drawn + 1, move_to.unwrap(), img.h);
            return;
        }
        if pane == Pane::Dialog {
            assert!(w.dialog);
            return;
        }
        if pane == Pane::Toast {
            w.toast.get_or_insert_default().drawn += 1;
            return;
        }
        (w.full, w.rows) = (w.full + 1, rows);
        if let Some(at) = move_to {
            w.at = at;
            w.moves.push(at);
        }
    }
    fn open_menu(&mut self, _: (usize, usize)) {
        let mut w = self.0.borrow_mut();
        assert!(w.menu.is_none(), "the old one is closed first");
        w.menu = Some(MenuWindow::default());
        w.menus_opened += 1;
    }
    fn close_menu(&mut self) {
        self.0.borrow_mut().menu = None;
    }
    fn open_dialog(&mut self, _: &str, _: (usize, usize), _: (Color, Color)) {
        let mut w = self.0.borrow_mut();
        assert!(!w.dialog, "only one at a time");
        w.dialog = true;
    }
    fn raise_dialog(&mut self) {
        self.0.borrow_mut().raised += 1;
    }
    fn close_dialog(&mut self) {
        self.0.borrow_mut().dialog = false;
    }
    fn menu_has_focus(&self) -> bool {
        !self.0.borrow().menu_lost_focus
    }
    fn cursor(&self) -> (i32, i32) {
        self.0.borrow().cursor
    }
    fn mouse_down(&self) -> bool {
        self.0.borrow().mouse_down
    }
    fn show_part(&mut self, _: &Rgba, _: i32, _: i32) {
        self.0.borrow_mut().parts += 1;
    }
    fn alpha(&self) -> u8 {
        self.0.borrow().alpha
    }
    fn set_alpha(&mut self, pane: Pane, alpha: u8) {
        let mut w = self.0.borrow_mut();
        match pane {
            Pane::Widget => w.alpha = alpha,
            Pane::Menu => w.menu.as_mut().expect("the menu is open").alphas.push(alpha),
            Pane::Toast => w.toast.as_mut().expect("drawn first").alpha = alpha,
            Pane::Dialog => panic!("it doesn't fade"),
        }
    }
    fn position(&self) -> (i32, i32) {
        self.0.borrow().at
    }
    fn move_to(&mut self, x: i32, y: i32) {
        let mut w = self.0.borrow_mut();
        w.at = (x, y);
        w.moves.push((x, y));
    }
    fn set_cursor(&mut self, _: Pane, hand: bool) {
        self.0.borrow_mut().hand = hand;
    }
    fn pin(&mut self, on_top: bool) {
        self.0.borrow_mut().on_top = Some(on_top);
    }
    fn keep_bottom(&mut self) {}
    fn monitors(&self) -> Vec<Monitor> {
        self.0.borrow().monitors.clone()
    }
    fn pane_at_cursor(&self) -> Option<Pane> {
        self.0.borrow().under_mouse
    }
    fn place_toast(&mut self, at: (i32, i32)) {
        self.0.borrow_mut().toast.as_mut().expect("drawn first").at = at;
    }
    fn click_through(&mut self, on: bool) {
        self.0.borrow_mut().toast.as_mut().expect("drawn first").through = on;
    }
    fn visible_cursor(&self) -> Option<(i32, i32)> {
        let w = self.0.borrow();
        (!w.mouse_hidden).then_some(w.cursor)
    }
    fn fullscreen(&self) -> Option<Rect> {
        self.0.borrow().fullscreen
    }
    fn front_area(&self) -> Rect {
        self.0.borrow().monitors[0].work
    }
    fn desktop_in_front(&self) -> bool {
        self.0.borrow().desktop_in_front
    }
    fn clock(&self) -> Clock {
        Clock { time: "08:00".into(), day: 5 }
    }
    fn sounding(&mut self, _: f64) -> Vec<String> {
        vec!["game.exe".into(), "spotify.exe".into(), "coverglow.exe".into()]
    }
    fn set_shortcuts(&mut self, on: bool) {
        self.0.borrow_mut().shortcuts = on;
    }
    fn copy_text(&mut self, text: &str) -> bool {
        self.0.borrow_mut().copied.push(text.into());
        !self.0.borrow().copying_fails
    }
    fn copy_picture(&mut self, img: &Rgb) -> bool {
        self.0.borrow_mut().copied.push(format!("{}x{}", img.w, img.h));
        !self.0.borrow().copying_fails
    }
    fn save_card(&mut self, name: &str, _: &Rgb) -> bool {
        self.0.borrow_mut().saved.push(name.into());
        !self.0.borrow().saving_fails
    }
    fn covered(&self, _: Rect) -> bool {
        self.0.borrow().covered
    }
    fn utc(&self) -> f64 {
        0.0
    }
    fn song(&mut self) -> TrackState {
        let mut w = self.0.borrow_mut();
        assert!(!std::mem::take(&mut w.broken), "draw error");
        let st = w.st.clone();
        w.st.art_changed = false;
        st
    }
    fn send(&mut self, c: Command) {
        self.0.borrow_mut().commands.push(c);
    }
    fn volume(&mut self, _: f64) -> Option<f64> {
        self.0.borrow().volume
    }
    fn set_volume(&mut self, _: f64, v: f64) -> f64 {
        self.0.borrow_mut().volume = Some(v.clamp(0.0, 1.0));
        v.clamp(0.0, 1.0)
    }
    fn peak(&mut self, _: f64, names: &[&str]) -> f64 {
        let w = self.0.borrow();
        if names.contains(&"spotify.exe") { w.peak } else { w.talk }
    }
    fn open_spotify(&mut self, uri: Option<&str>, _: Option<&str>) {
        self.0.borrow_mut().opened.push(uri.map(String::from));
    }
    fn prefers_light(&self) -> bool {
        self.0.borrow().light
    }
    fn wallpaper_changed(&mut self) -> bool {
        false
    }
    fn behind(&mut self, area: Rect) -> Option<Rgb> {
        Some(Rgb::new((area.right - area.left) as usize, (area.bottom - area.top) as usize, [9, 9, 9]))
    }
}

struct Test {
    app: App<Fake>,
    fake: Fake,
    now: f64,
    dir: TempDir,
}

fn song(title: &str, playing: bool) -> TrackState {
    TrackState {
        ok: true,
        title: title.into(),
        artist: "Nova Harbor".into(),
        album: "Blue Static".into(),
        playing,
        pos: 50.0,
        end: 200.0,
        art_changed: true,
        ..TrackState::default()
    }
}

/// The app at 100% size on one monitor, with these settings on top of the defaults.
fn start(settings: Value, st: TrackState) -> Test {
    let dir = tempfile::tempdir().unwrap();
    start_in(dir, settings, st)
}

fn start_in(dir: TempDir, settings: Value, st: TrackState) -> Test {
    let paths = AppPaths::in_dir(dir.path());
    let cfg = Config::load(&paths.config);
    cfg.set("scale", json!(1.0));
    cfg.set("lang", json!("en"));
    for (k, v) in settings.as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    let fake = Fake::default();
    let full = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    *fake.0.borrow_mut() =
        World { st, under_mouse: Some(Pane::Widget), alpha: 255, volume: Some(0.5), monitors: vec![Monitor { full, work: full }], ..World::default() };
    let app = App::new(paths, cfg, fake.clone(), 1.0, 100.0);
    Test { app, fake, now: 100.0, dir }
}

impl Test {
    fn w(&self) -> Ref<'_, World> {
        self.fake.0.borrow()
    }

    fn set(&self) -> RefMut<'_, World> {
        self.fake.0.borrow_mut()
    }

    /// Let the app do what is due for this long.
    fn pass(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.app.due() <= end {
            self.now = self.app.due().max(self.now);
            self.app.wake(self.now);
        }
        self.now = end;
    }

    fn event(&mut self, e: Event) {
        self.app.event(Pane::Widget, e, self.now);
    }

    fn menu_event(&mut self, e: Event) {
        self.app.event(Pane::Menu, e, self.now);
    }

    /// Right-click the widget and wait until the menu is there.
    fn open_menu(&mut self) {
        self.event(Event::RightClick { screen: (600, 100) });
        self.pass(0.3);
    }

    /// Click the menu's row with this text.
    fn choose(&mut self, row: &str) {
        let (x, y) = self.app.menu_row(row).unwrap_or_else(|| panic!("no row {row}"));
        self.menu_event(Event::Release { x, y });
        self.pass(0.3);
    }

    fn menu_open(&self) -> bool {
        self.w().menu.is_some()
    }

    fn click(&mut self, x: i32, y: i32) {
        self.event(Event::Press { x, y, screen: (x + 900, y + 900) });
        self.event(Event::Release { x, y });
    }

    fn cfg(&self, key: &str) -> Value {
        self.app.config().get(key).unwrap_or(Value::Null)
    }
}

const PLAY: (i32, i32) = (190, 228);
const NEXT: (i32, i32) = (274, 228);
const REPEAT: (i32, i32) = (338, 228);
const EMPTY: (i32, i32) = (380 - 8, 100);

#[test]
fn defaults_match_python() {
    let want = common::fixture("defaults").all;
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::in_dir(dir.path());
    let app = App::new(paths.clone(), Config::load(&paths.config), Fake::default(), 1.0, 0.0);
    for (key, value) in want.as_object().unwrap() {
        // a dev build runs next to the real app: these would get in its way
        let off = !cfg!(feature = "real-data") && ["hotkeys", "duck"].contains(&key.as_str());
        let want = if off { &json!(false) } else { value };
        assert_eq!(app.config().get(key).as_ref(), Some(want), "{key}");
    }
    assert!(["tr", "en"].contains(&app.config().get("lang").unwrap().as_str().unwrap()));
}

#[test]
fn tick_keeps_running_after_error() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    t.set().broken = true;
    let due = t.app.due();
    t.app.wake(due); // the panic is logged
    assert!(t.app.due() > due && t.app.due() < due + 1.0);
    let before = t.w().parts;
    t.now = due;
    t.pass(1.0);
    assert!(t.w().parts > before + 10);
}

#[test]
fn volume_left_low_by_a_killed_run_is_restored() {
    let mut t = start(json!({"vol_restore": 0.7, "react": false}), TrackState::default());
    t.set().volume = Some(0.02);
    t.pass(0.5);
    assert_eq!(t.w().volume, Some(0.02)); // Spotify isn't there yet
    t.set().st = song("S", false);
    t.pass(0.5);
    assert_eq!((t.w().volume, t.cfg("vol_restore")), (Some(0.7), Value::Null));
}

#[test]
fn pictures_are_drawn_only_when_something_changed() {
    let mut t = start(json!({}), song("S", false));
    t.pass(3.0);
    let (full, parts) = (t.w().full, t.w().parts);
    t.pass(20.0);
    assert_eq!((t.w().full, t.w().parts), (full, parts)); // paused: nothing moves
    t.set().st.playing = true;
    t.pass(3.0);
    let (full, parts) = (t.w().full, t.w().parts);
    t.pass(1.0);
    assert_eq!(t.w().full, full); // the wave needs only the strip
    assert!((60..=66).contains(&(t.w().parts - parts)), "{}", t.w().parts - parts);
    t.set().st = song("Another", true);
    let full = t.w().full;
    t.pass(1.0);
    let frames = t.w().full - full;
    assert!((20..=26).contains(&frames), "{frames}"); // a cross-fade of 0.35 s
    let (full, parts) = (t.w().full, t.w().parts);
    t.pass(1.0);
    assert!(t.w().full == full && t.w().parts > parts + 50);
}

#[test]
fn ticks_are_as_often_as_in_python() {
    let ticks = |settings: Value, playing: bool, covered: bool| {
        let mut t = start(settings, song("S", playing));
        t.set().covered = covered;
        t.pass(3.0);
        let due = t.app.due();
        ((t.app.tick(due) * 1000.0).round() / 1000.0, t)
    };
    assert_eq!(ticks(json!({}), true, false).0, 15.625);
    assert_eq!(ticks(json!({"fps": 30}), true, false).0, 31.25);
    assert_eq!(ticks(json!({}), true, true).0, 200.0); // nobody can see the wave
    assert_eq!(ticks(json!({"mode": "top"}), true, true).0, 15.625);
    assert_eq!(ticks(json!({"wave": false}), true, false).0, 200.0);
    let (idle, mut t) = ticks(json!({}), false, false);
    assert_eq!(idle, 450.0);
    t.event(Event::Move { x: 5, y: 5, screen: (5, 5) });
    assert_eq!(t.app.tick(t.now), 200.0); // the mouse is on it
}

#[test]
fn clicks_do_what_they_did() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    for (x, y) in [PLAY, NEXT, (106, 228), (42, 228), REPEAT] {
        t.click(x, y);
    }
    assert_eq!(t.w().commands, [
        Command::Toggle,
        Command::Next,
        Command::Prev,
        Command::Shuffle(true),
        Command::Repeat(2),
    ]);
    for (now, next) in [(2, 1), (1, 0)] {
        t.set().st.repeat = now;
        t.pass(1.0);
        t.click(REPEAT.0, REPEAT.1);
        assert_eq!(t.w().commands.last(), Some(&Command::Repeat(next)));
    }
    // pressed on a button, released somewhere else: nothing
    let sent = t.w().commands.len();
    t.event(Event::Press { x: PLAY.0, y: PLAY.1, screen: (0, 0) });
    t.event(Event::Release { x: NEXT.0, y: NEXT.1 });
    assert_eq!(t.w().commands.len(), sent);
    // a fast second click counts too
    t.event(Event::DoubleClick { x: NEXT.0, y: NEXT.1, screen: (0, 0) });
    t.event(Event::Release { x: NEXT.0, y: NEXT.1 });
    assert_eq!(t.w().commands.len(), sent + 1);

    t.click(170, 95); // artist
    t.click(170, 75); // the artist's line is lower, the title isn't clickable
    t.click(60, 60); // cover
    t.click(350, 26); // the heart needs an account: later
    assert_eq!(t.w().opened.last(), Some(&None));
    assert!(t.w().opened.iter().flatten().all(|uri| uri.starts_with("spotify:search:")));
}

#[test]
fn play_opens_a_closed_spotify() {
    let mut t = start(json!({}), TrackState::default());
    t.pass(1.0);
    t.click(PLAY.0, PLAY.1);
    assert_eq!((&t.w().commands[..], &t.w().opened[..]), (&[][..], &[None][..]));
}

#[test]
fn dragging_the_bar_seeks_once_on_release() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    t.event(Event::Press { x: 190, y: 160, screen: (0, 0) });
    for x in [150, 100, -50] {
        t.event(Event::Move { x, y: 300, screen: (x, 300) });
        t.pass(0.1);
    }
    assert!(t.w().commands.is_empty());
    t.event(Event::Move { x: 107, y: 160, screen: (107, 160) });
    t.event(Event::Release { x: 107, y: 160 });
    assert_eq!(t.w().commands, [Command::Seek((107.0 - 24.0) / 332.0 * 200.0)]);
    // without a length there is nothing to seek in
    t.set().st.end = 0.0;
    t.pass(3.0);
    t.click(190, 160);
    assert_eq!(t.w().commands.len(), 1);
}

#[test]
fn the_window_can_be_dragged() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    let (x, y) = t.w().at;
    t.event(Event::Press { x: EMPTY.0, y: EMPTY.1, screen: (x + EMPTY.0, y + EMPTY.1) });
    t.event(Event::Move { x: 0, y: 0, screen: (500, 400) });
    assert_eq!(t.w().at, (500 - EMPTY.0, 400 - EMPTY.1));
    t.event(Event::Release { x: EMPTY.0, y: EMPTY.1 });
    t.event(Event::Move { x: 3, y: 3, screen: (900, 900) }); // let go: it stays
    assert_eq!([t.cfg("x"), t.cfg("y")], [json!(500 - EMPTY.0), json!(400 - EMPTY.1)]);
    assert_eq!(read_json(&t.dir.path().join("config.json")).unwrap()["x"], 500 - EMPTY.0);
}

#[test]
fn a_locked_widget_does_not_move() {
    let mut t = start(json!({"locked": true}), song("S", false));
    t.pass(1.0);
    let at = t.w().at;
    t.event(Event::Press { x: EMPTY.0, y: EMPTY.1, screen: (0, 0) });
    t.event(Event::Move { x: 0, y: 0, screen: (500, 400) });
    assert_eq!(t.w().at, at);
}

#[test]
fn the_menu_unlocks_the_widget() {
    let mut t = start(json!({"locked": true}), song("S", false));
    t.pass(1.0);
    for locked in [false, true] {
        t.open_menu();
        t.choose("Lock");
        t.menu_event(Event::Key(Key::Escape));
        assert_eq!(t.cfg("locked"), json!(locked));
        let at = t.w().at;
        t.event(Event::Press { x: EMPTY.0, y: EMPTY.1, screen: (at.0 + EMPTY.0, at.1 + EMPTY.1) });
        t.event(Event::Move { x: 0, y: 0, screen: (700, 400) });
        t.event(Event::Release { x: EMPTY.0, y: EMPTY.1 });
        assert_eq!(t.w().at != at, !locked);
    }
}

#[test]
fn a_lost_mouse_ends_the_drag() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    for (x, y) in [EMPTY, (190, 160), PLAY] {
        t.event(Event::Press { x, y, screen: (x, y) });
        t.event(Event::LostMouse);
        let at = t.w().at;
        t.event(Event::Move { x: 5, y: 5, screen: (700, 700) });
        t.event(Event::Release { x, y });
        assert_eq!(t.w().at, at);
    }
    assert!(t.w().commands.is_empty());
}

#[test]
fn the_wheel_resizes_seeks_and_sets_the_volume() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    let wheel = |(x, y): (i32, i32), up, ctrl| Event::Wheel { x, y, up, ctrl };
    t.event(wheel((190, 160), true, false));
    assert_eq!(t.w().commands, [Command::Seek(55.0)]);
    t.event(wheel((190, 160), false, false)); // from where the bar already shows
    assert_eq!(t.w().commands[1], Command::Seek(50.0));

    let full = t.w().full;
    t.event(wheel((60, 60), true, false));
    assert_eq!((t.w().volume, t.w().full), (Some(0.55), full + 1)); // shown over the cover
    t.pass(1.0);
    assert_eq!(t.w().full, full + 1);
    t.pass(1.0);
    assert_eq!(t.w().full, full + 2); // and gone again
    t.set().volume = Some(0.99);
    t.event(wheel((60, 60), true, false));
    assert_eq!(t.w().volume, Some(1.0));
    t.set().volume = None; // no sound session
    t.event(wheel((60, 60), true, false));

    for (up, steps, scale) in [(true, 9, 1.2), (false, 20, 0.6)] {
        for _ in 0..steps {
            t.event(wheel(EMPTY, up, true));
        }
        assert_eq!(t.cfg("scale"), json!(scale));
        assert_eq!(t.w().rows, (268.0_f64 * scale).round() as usize + 4);
    }
}

#[test]
fn spotify_closing_and_coming_back() {
    let mut st = song("Tidal Lines", true);
    st.art = Some(Arc::new(std::fs::read("../icon.png").unwrap()));
    let mut t = start(json!({}), st.clone());
    t.pass(1.0);
    let files = |t: &Test| ["last_track.json", "last_art.img"].map(|f| std::fs::read(t.dir.path().join(f)));
    let [last, art] = files(&t).map(Result::unwrap);
    let last: Value = serde_json::from_slice(&last).unwrap();
    assert_eq!((&last["title"], &last["pos"], art.as_slice()), (&json!("Tidal Lines"), &json!(50.0), &st.art.as_ref().unwrap()[..]));

    t.set().st = TrackState::default(); // closed
    t.pass(2.0);
    t.click(170, 20); // the chip opens it
    assert_eq!(t.w().opened, [None]);

    // a new start shows the last song at once, with Spotify still closed
    let Test { dir, app, .. } = t;
    drop(app);
    let mut t = start_in(dir, json!({}), TrackState::default());
    t.pass(1.0);
    t.click(170, 20);
    assert_eq!(t.w().opened, [None]);
    st.art = None; // it comes back with a song without cover
    st.title = "New".into();
    t.set().st = st;
    t.pass(1.0);
    t.click(PLAY.0, PLAY.1);
    assert_eq!(t.w().commands, [Command::Toggle]);
    assert!(files(&t)[1].is_err()); // the old cover file is gone
}

#[test]
fn a_song_without_anything_does_not_crash() {
    let nothing = TrackState { ok: true, art_changed: true, playing: true, pos: 5.0, ..TrackState::default() };
    let mut t = start(json!({}), nothing);
    t.pass(1.0);
    t.click(190, 160);
    t.click(PLAY.0, PLAY.1);
    t.set().st.art = Some(Arc::new(b"broken picture".to_vec()));
    t.set().st.art_changed = true;
    t.pass(1.0);
    assert_eq!(t.w().commands, [Command::Toggle]);
}

#[test]
fn the_window_fades_when_the_mouse_leaves() {
    let mut t = start(json!({"opacity": 100, "idle_opacity": 60}), song("S", false));
    t.pass(1.0);
    assert_eq!(t.w().alpha, 153);
    t.event(Event::Move { x: 60, y: 60, screen: (0, 0) });
    assert!(t.w().hand);
    t.pass(0.4);
    assert_eq!(t.w().alpha, 255);
    t.event(Event::Leave);
    t.pass(0.2); // it might come right back
    assert!(t.w().alpha == 255 && !t.w().hand);
    t.event(Event::Move { x: 5, y: 5, screen: (0, 0) });
    t.pass(1.0);
    assert_eq!(t.w().alpha, 255);
    t.set().under_mouse = None; // the Leave got lost
    t.pass(2.0);
    assert_eq!(t.w().alpha, 153);
}

#[test]
fn a_changed_setting_of_windows_does_not_move_the_widget() {
    let mut t = start(json!({}), song("S", false)); // never dragged: no saved place
    t.pass(1.0);
    for _ in 0..6 {
        t.event(Event::Wheel { x: EMPTY.0, y: EMPTY.1, up: false, ctrl: true });
    }
    let at = t.w().at;
    t.event(Event::DisplayChange);
    assert_eq!(t.w().at, at);
}

#[test]
fn letting_go_outside_ends_the_highlight() {
    for end in [Event::Release { x: 500, y: 400 }, Event::LostMouse] {
        let mut t = start(json!({}), song("S", true));
        t.pass(1.0);
        t.event(Event::Move { x: 190, y: 160, screen: (0, 0) });
        t.event(Event::Press { x: 190, y: 160, screen: (0, 0) });
        t.event(Event::Move { x: 500, y: 400, screen: (0, 0) });
        t.event(Event::Leave); // Windows tells it only now, not again after the release
        assert!(t.w().hand);
        t.event(end);
        assert!(!t.w().hand);
    }
}

#[test]
fn listening_is_counted() {
    let mut t = start(json!({}), song("Tidal Lines", true));
    t.pass(35.0);
    t.app.quit(t.now);
    let stats = read_json(&t.dir.path().join("stats.json")).unwrap();
    let day = stats["days"].as_object().unwrap().values().next().unwrap();
    assert!((day["sec"].as_f64().unwrap() - 35.0).abs() < 0.5, "{day}");
    assert_eq!(day["counts"], json!({"Tidal Lines\tNova Harbor": 1}));
}

#[test]
fn light_and_dark_follow_windows() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    let full = t.w().full;
    t.set().light = true;
    t.pass(7.0);
    let frames = t.w().full - full;
    assert!((10..=40).contains(&frames), "{frames}"); // the colours fade over
}

#[test]
fn each_setting_of_the_menu_takes_effect() {
    let mut t = start(json!({"opacity": 100, "theme": "dark"}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    let rows = [
        ("Appearance", "shadcn/ui", "ui", json!("shadcn")),
        ("", "Light", "theme", json!("light")),
        ("", "Translucent", "bg", json!("clear")),
        ("", "Large", "scale", json!(1.15)),
        ("", "%80", "opacity", json!(80)),
        ("Widget", "Always on top", "mode", json!("top")),
        ("", "Lock position", "locked", json!(true)),
        ("", "Wavy progress bar", "wave", json!(false)),
        ("Notifications", "↖", "toast_pos", json!("tl")),
    ];
    for (page, row, key, value) in rows {
        if !page.is_empty() {
            t.menu_event(Event::Key(Key::Back));
            t.pass(0.3);
            if !t.menu_open() {
                t.open_menu(); // it was on the main page
            }
            t.choose(page);
        }
        let (full, drawn) = (t.w().full, t.w().menu.as_ref().unwrap().drawn);
        t.choose(row);
        assert_eq!(t.cfg(key), value, "{row}");
        assert!(t.w().menu.as_ref().unwrap().drawn > drawn, "{row}: the menu shows it");
        let picture = ["ui", "theme", "bg", "scale"].contains(&key);
        assert!(!picture || t.w().full > full, "{row}: the widget shows it");
    }
    assert_eq!((t.w().on_top, t.w().alpha), (Some(true), 153));
    let due = t.app.due();
    assert_eq!(read_json(&t.dir.path().join("config.json")).unwrap()["toast_pos"], "tl");
    t.menu_event(Event::Key(Key::Escape));
    t.pass(1.0);
    t.menu_event(Event::Key(Key::Escape));
    assert!(!t.menu_open());
    t.pass(1.0);
    let due = t.app.due().max(due);
    assert_eq!(t.app.tick(due), 200.0); // no wave any more
}

#[test]
fn the_language_changes_everywhere() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    t.choose("Language");
    let full = t.w().full;
    t.choose("Türkçe");
    assert!(t.cfg("lang") == "tr" && t.w().full > full);
    t.menu_event(Event::Key(Key::Back));
    t.pass(0.3);
    assert!(t.app.menu_row("Görünüm").is_some());
}

#[test]
fn a_second_right_click_moves_the_menu() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.event(Event::RightClick { screen: (600, 100) });
    let at = t.w().menu.as_ref().unwrap().at;
    assert_eq!(at, (600 - 14 + 2, 100 - 14 + 2));
    t.event(Event::RightClick { screen: (900, 1000) });
    let w = t.w();
    let m = w.menu.as_ref().unwrap();
    assert!(w.menus_opened == 2 && m.at.0 == 888 && m.at.1 + m.height as i32 <= 1080 + 14); // opened upward
}

#[test]
fn pages_fade_over() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.event(Event::RightClick { screen: (600, 100) });
    t.pass(0.2);
    assert_eq!(t.w().menu.as_ref().unwrap().alphas, [51, 102, 153, 204, 255]);
    let main = t.w().menu.as_ref().unwrap().height;
    t.choose("Language");
    let w = t.w();
    let m = w.menu.as_ref().unwrap();
    assert_eq!(m.alphas[5..], [170, 95, 165, 220, 255]);
    assert!(m.height < main);
}

#[test]
fn escape_goes_back_then_closes() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    t.choose("Appearance");
    t.menu_event(Event::Key(Key::Escape));
    t.pass(0.3);
    assert!(t.app.menu_row("Language").is_some());
    t.menu_event(Event::Key(Key::Escape));
    assert!(!t.menu_open());
}

#[test]
fn the_menu_closes_when_it_should() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    // a mouse button goes down beside it
    t.open_menu();
    (t.set().cursor, t.set().mouse_down) = ((700, 200), true);
    t.pass(0.2);
    assert!(t.menu_open()); // on it: that's a click
    t.set().mouse_down = false;
    t.pass(0.1);
    (t.set().cursor, t.set().mouse_down) = ((50, 900), true);
    t.pass(0.1);
    assert!(!t.menu_open());
    t.set().mouse_down = false;
    // another window gets the keyboard, but not right after opening, when Windows still sorts itself out
    t.event(Event::RightClick { screen: (600, 100) });
    t.set().menu_lost_focus = true;
    t.menu_event(Event::FocusLost);
    t.pass(0.2);
    assert!(t.menu_open());
    t.pass(0.2);
    t.menu_event(Event::FocusLost);
    t.set().menu_lost_focus = false; // it came right back
    t.pass(0.2);
    assert!(t.menu_open());
    t.set().menu_lost_focus = true;
    t.menu_event(Event::FocusLost);
    t.pass(0.1);
    assert!(!t.menu_open());
    t.set().menu_lost_focus = false;
    // a click on its shadow, and things that need it out of the way
    t.open_menu();
    t.menu_event(Event::Release { x: 3, y: 3 });
    assert!(!t.menu_open());
    t.open_menu();
    t.choose("Spotify");
    assert!(!t.menu_open() && t.w().opened == [None]);
    t.open_menu();
    t.choose("Close");
    assert!(!t.menu_open() && t.app.quitting());
}

#[test]
fn closing_the_menu_cancels_its_timers() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    for wait in [0.0, 0.03, 0.3] {
        t.event(Event::RightClick { screen: (600, 100) });
        t.pass(wait);
        t.menu_event(Event::Key(Key::Escape));
        assert!(!t.menu_open());
        t.pass(1.0); // the made-up desktop panics if anything draws the closed menu
    }
    t.menu_event(Event::Leave); // a late event
    let due = t.app.due();
    assert!(due > t.now + 0.1, "nothing hurries any more: {}", due - t.now);
}

#[test]
fn the_widget_goes_on_under_the_menu() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    let parts = t.w().parts;
    t.pass(1.0);
    assert!(t.w().parts > parts + 50);
    let drawn = t.w().menu.as_ref().unwrap().drawn;
    t.pass(1.0);
    assert_eq!(t.w().menu.as_ref().unwrap().drawn, drawn); // the menu rests
    let (x, y) = t.app.menu_row("Language").unwrap();
    for _ in 0..3 {
        t.menu_event(Event::Move { x, y, screen: (0, 0) });
    }
    assert_eq!(t.w().menu.as_ref().unwrap().drawn, drawn + 1);
}

#[test]
fn the_widget_grows_upward_at_the_bottom() {
    let work = |top, bottom| Rect { left: 0, top, right: 1920, bottom };
    // (top, old height, new height, work area) -> (new top, bottom edge kept)
    assert_eq!(grow(100, 80, 268, work(0, 1040)), (100, false));
    assert_eq!(grow(940, 80, 268, work(0, 1040)), (752, true));
    assert_eq!(grow(752, 268, 80, work(0, 1040)), (940, true));
    assert_eq!(grow(1000, 80, 268, work(0, 1040)), (772, true)); // half under the taskbar: comes up
    assert_eq!(grow(20, 80, 268, work(60, 1080)), (60, false)); // taskbar at the top
}

#[test]
fn a_double_click_switches_with_a_transition() {
    let mut t = start(json!({"x": 300, "y": 900}), song("S", false));
    t.pass(1.0);
    assert_eq!(t.w().at, (300, 900)); // partly below the screen: it was left there
    let double = |t: &mut Test| {
        let (x, y) = (372, 40);
        t.event(Event::DoubleClick { x, y, screen: (0, 0) });
        t.event(Event::Release { x, y });
    };
    double(&mut t);
    t.pass(0.1);
    assert_eq!((t.w().at, t.cfg("mini")), ((300, 900), json!(true))); // still shrinking: the window waits
    t.pass(0.4);
    assert_eq!((t.w().at, t.w().rows), ((300, 1000), 84));
    assert_eq!([t.cfg("x"), t.cfg("y")], [json!(300), json!(1000)]);
    double(&mut t);
    t.pass(0.02);
    assert_eq!(t.w().at, (300, 812)); // growing: it moves with the first picture
    t.pass(0.4);
    assert_eq!((t.w().at, t.w().rows), ((300, 812), 272));
}

#[test]
fn a_long_title_scrolls_in_mini_mode() {
    let mut st = song("A Very Long Title That Never Ends (Remastered 2011) [feat. Somebody Else]", false);
    st.art_changed = false;
    let mut t = start(json!({"mini": true}), st);
    t.pass(0.5);
    let (full, parts) = (t.w().full, t.w().parts);
    t.pass(1.0);
    assert_eq!(t.w().parts, parts); // it waits two seconds
    t.pass(2.0);
    assert!(t.w().parts > parts + 20 && t.w().full == full);
    assert_eq!(t.w().rows, 84);
}

#[test]
fn resizing_keeps_the_bottom_edge_at_the_bottom() {
    let mut t = start(json!({"x": 300, "y": 800}), song("S", false));
    t.pass(1.0);
    t.event(Event::Wheel { x: EMPTY.0, y: EMPTY.1, up: false, ctrl: true });
    let h = |s: f64| (268.0 * s).round() as i32;
    assert_eq!(t.w().at, (300, 800 + h(1.0) - h(0.95)));
}

#[test]
fn an_unplugged_monitor_brings_the_widget_back() {
    let mut t = start(json!({"x": 2500, "y": 100}), song("S", false));
    assert_eq!(t.w().at, (1920 - 380, 100)); // saved on a monitor that isn't there
    t.app.config().set("x", json!(1000));
    let small = Rect { left: 0, top: 0, right: 800, bottom: 600 };
    t.set().monitors = vec![Monitor { full: small, work: small }];
    t.event(Event::DisplayChange);
    assert_eq!(t.w().at, (800 - 380, 100));
    assert_eq!(t.cfg("x"), json!(1000)); // the saved place counts again when the monitor is back
}

// ---- toasts

impl Test {
    /// Another song starts; the mouse is somewhere else.
    fn next_song(&mut self, title: &str) {
        let mut w = self.set();
        w.st = song(title, true);
        w.under_mouse = None;
    }

    /// (visible, drawn so often)
    fn toast(&self) -> (bool, u32) {
        self.w().toast.as_ref().map_or((false, 0), |t| (t.alpha > 0, t.drawn))
    }

    fn toast_event(&mut self, x: i32) {
        self.app.event(Pane::Toast, Event::Press { x, y: 40, screen: (0, 0) }, self.now);
    }
}

#[test]
fn a_toast_comes_for_a_new_song_only() {
    let mut t = start(json!({}), song("First", true));
    t.set().under_mouse = None;
    t.pass(1.0);
    assert_eq!(t.toast(), (false, 0)); // not for the song at the start
    t.next_song("Second");
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 1));
    assert_eq!(t.w().toast.as_ref().unwrap().at, (1920 - 340 - 16, 1080 - 88 - 16));
    t.set().st.art_changed = true; // only its cover came
    t.pass(0.5);
    assert_eq!(t.toast(), (true, 2)); // drawn again, not shown anew
    t.pass(4.0);
    assert_eq!((t.toast(), t.w().toast.as_ref().unwrap().at), ((false, 2), (-30000, -30000)));

    // the mouse is on the widget: it is seen there. But a game hides the widget
    t.next_song("Third");
    t.set().under_mouse = Some(Pane::Widget);
    t.pass(1.0);
    assert_eq!(t.toast(), (false, 2));
    let game = Rect { left: 1920, top: 0, right: 3840, bottom: 1080 };
    t.next_song("Fourth");
    (t.set().under_mouse, t.set().fullscreen) = (Some(Pane::Widget), Some(game));
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 3));
    assert_eq!(t.w().toast.as_ref().unwrap().at, (3840 - 340 - 16, 16 + 8)); // top right in games
    t.pass(5.0);

    t.app.config().set("notify", json!(false));
    t.next_song("Fifth");
    t.pass(1.0);
    assert_eq!(t.toast(), (false, 3));
}

#[test]
fn hovering_keeps_the_toast() {
    let mut t = start(json!({"toast_secs": 2}), song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.pass(1.0);
    t.set().under_mouse = Some(Pane::Toast);
    t.pass(10.0);
    assert!(t.toast().0);
    t.set().under_mouse = None;
    t.pass(0.8);
    assert!(t.toast().0); // and a moment after
    t.pass(1.5);
    assert!(!t.toast().0);
}

#[test]
fn the_toasts_buttons_work() {
    let mut t = start(json!({}), song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.pass(1.0);
    t.toast_event(310); // skip
    assert_eq!(t.w().commands, [Command::Next]);
    t.app.event(Pane::Toast, Event::DoubleClick { x: 310, y: 40, screen: (0, 0) }, t.now);
    assert_eq!(t.w().commands, [Command::Next, Command::Next]);
    t.pass(1.5);
    assert!(!t.toast().0); // it stays only briefly
    for (opens, times) in [(true, 1), (false, 1)] {
        t.app.config().set("toast_open", json!(opens));
        t.next_song(if opens { "Third" } else { "Fourth" });
        t.pass(1.0);
        t.toast_event(100);
        t.pass(0.6);
        assert_eq!((t.w().opened.len(), t.toast().0), (times, false));
    }
}

#[test]
fn toast_over_a_game_only_takes_clicks_on_next() {
    let mut t = start(json!({}), song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.set().fullscreen = Some(Rect { left: 0, top: 0, right: 456, bottom: 800 }); // the toast is at 100, 24
    t.pass(1.0);
    assert_eq!(t.w().toast.as_ref().unwrap().at, (100, 24));
    for (at, hidden, through) in
        [((420, 60), false, false), ((200, 60), false, true), ((420, 300), false, true), ((420, 60), true, true)]
    {
        (t.set().cursor, t.set().mouse_hidden) = (at, hidden);
        t.pass(0.25);
        assert_eq!(t.w().toast.as_ref().unwrap().through, through, "{at:?}");
    }
}

#[test]
fn the_menu_shows_a_sample_toast() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    t.choose("Notifications");
    t.choose("Preview notification");
    assert!(t.toast().0 && t.menu_open());
}

// ---- sleep timer, alarm, lower while talking

#[test]
fn the_sleep_timer_shows_and_pauses() {
    let mut t = start(json!({"wave": false}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    t.choose("Sleep timer");
    let full = t.w().full;
    t.choose("15 minutes");
    assert!(t.w().full > full); // the widget shows it
    t.menu_event(Event::Key(Key::Back));
    t.pass(0.3);
    t.menu_event(Event::Key(Key::Back));
    t.pass(14.0 * 60.0);
    assert!(t.w().volume == Some(0.5) && t.w().commands.is_empty());
    t.pass(50.0);
    assert!(t.w().volume.unwrap() < 0.4);
    t.pass(15.0);
    assert_eq!((t.w().volume, &t.w().commands[..]), (Some(0.5), &[Command::Pause][..]));
}

#[test]
fn the_alarm_says_so_and_plays() {
    let mut t = start(json!({"alarm": {"on": false, "time": "08:00"}}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    t.choose("Alarm");
    t.choose("Alarm on");
    assert_eq!(t.cfg("alarm"), json!({"on": true, "time": "08:00"}));
    t.pass(1.0);
    assert!(t.toast().0 && t.w().commands == [Command::Play] && t.w().volume.unwrap() < 0.05);
    t.pass(60.0);
    assert_eq!((t.w().volume, t.cfg("vol_restore")), (Some(0.5), Value::Null));
}

#[test]
fn spotify_is_lowered_while_someone_talks() {
    let mut t = start(json!({"duck": false}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    t.choose("Lower while talking");
    t.choose("Lower Spotify during calls");
    t.choose("Game"); // a program that has sound now
    assert_eq!(t.cfg("duck_apps"), json!(["discord.exe", "game.exe"]));
    t.choose("Discord");
    assert_eq!(t.cfg("duck_apps"), json!(["game.exe"]));
    assert!(t.app.menu_row("Coverglow").is_none() && t.app.menu_row("Spotify").is_none());
    t.set().talk = 0.4;
    t.pass(0.5);
    assert_eq!((t.w().volume, t.cfg("vol_restore")), (Some(0.15), json!(0.5)));
    // the program ends while it is lowered
    t.app.quit(t.now);
    assert_eq!((t.w().volume, t.cfg("vol_restore")), (Some(0.5), Value::Null));
}

// ---- shortcuts

#[test]
fn shortcuts_do_what_the_buttons_do() {
    let mut t = start(json!({"hotkeys": false}), song("S", true));
    t.pass(1.0);
    assert!(!t.w().shortcuts);
    t.open_menu();
    t.choose("Keyboard shortcuts");
    t.choose("Enable shortcuts");
    assert!(t.w().shortcuts);
    let press = |t: &mut Test, s| t.event(Event::Shortcut(s));
    for s in [Shortcut::Play, Shortcut::Next, Shortcut::Prev, Shortcut::Louder] {
        press(&mut t, s);
    }
    assert_eq!(t.w().commands, [Command::Toggle, Command::Next, Command::Prev]);
    assert_eq!(t.w().volume, Some(0.55));
    press(&mut t, Shortcut::Softer);
    assert_eq!(t.w().volume, Some(0.5));
}

#[test]
fn a_shortcut_shows_what_it_did() {
    let shown = |settings: Value, desktop: bool, game: bool, inside: bool, s| {
        let mut t = start(settings, song("S", true));
        t.pass(1.0);
        t.set().desktop_in_front = desktop;
        t.set().fullscreen = game.then_some(Rect { left: 0, top: 0, right: 1920, bottom: 1080 });
        if inside {
            t.event(Event::Move { x: 372, y: 100, screen: (0, 0) });
        }
        t.event(Event::Shortcut(s));
        t.pass(0.5);
        t.toast().0
    };
    let on = || json!({"osd": true});
    assert!(shown(on(), false, false, false, Shortcut::Louder)); // another window covers the widget
    assert!(shown(on(), false, true, false, Shortcut::Play));
    assert!(!shown(on(), true, false, false, Shortcut::Louder)); // the widget is in view
    assert!(!shown(on(), false, false, true, Shortcut::Louder));
    assert!(!shown(json!({"osd": true, "mode": "top"}), false, false, false, Shortcut::Louder));
    assert!(!shown(json!({"osd": false}), false, false, false, Shortcut::Louder));
    assert!(!shown(on(), false, false, false, Shortcut::Next)); // the new song's toast says it
    assert!(shown(json!({"osd": true, "notify": false}), false, false, false, Shortcut::Next));
}

// ---- sharing

#[test]
fn the_link_is_copied() {
    let mut t = start(json!({}), song("50% & more", false));
    t.pass(1.0);
    t.open_menu();
    t.choose("Share");
    t.choose("Copy link");
    assert_eq!(t.w().copied, ["https://open.spotify.com/search/50%25%20%26%20more%20Nova%20Harbor"]);
    assert!(t.toast().0 && !t.menu_open());
}

#[test]
fn share_card_says_copied_only_if_it_was() {
    let expected = [(false, false, "sh_card_ok"), (true, false, "sh_card_file"), (false, true, "wr_copied"), (true, true, "sh_card_fail")];
    for (copying_fails, saving_fails, text) in expected {
        let mut t = start(json!({}), song("AC/DC: Live?", false));
        t.pass(1.0);
        (t.set().copying_fails, t.set().saving_fails) = (copying_fails, saving_fails);
        t.open_menu();
        t.choose("Share");
        t.choose("Copy share card");
        assert_eq!((&t.w().copied[..], &t.w().saved[..]), (&["1080x1350".to_string()][..], &["ACDC Live".to_string()][..]));
        assert_eq!(t.app.last_message(), coverglow::lang::t_in(coverglow::lang::Lang::En, text, &[]));
    }
}

#[test]
fn the_alarm_window_sets_the_time() {
    let mut t = start(json!({"alarm": {"on": false, "time": "07:59"}}), song("S", false));
    t.pass(1.0);
    for _ in 0..2 {
        t.open_menu();
        t.choose("Alarm");
        t.choose("Set time…  (07:59)");
        assert!(t.w().dialog && !t.menu_open());
    }
    assert_eq!(t.w().raised, 1); // it was already open
    let click = |t: &mut Test, spot| {
        let (x, y) = t.app.dialog().unwrap().place_of(spot).unwrap();
        t.app.event(Pane::Dialog, Event::Press { x, y, screen: (0, 0) }, t.now);
        t.app.event(Pane::Dialog, Event::Release { x, y }, t.now);
    };
    click(&mut t, Spot::Step(0, 1));
    click(&mut t, Spot::Step(1, 1));
    assert_eq!(t.cfg("alarm"), json!({"on": false, "time": "07:59"})); // not before Save
    click(&mut t, Spot::Save);
    assert_eq!((t.cfg("alarm"), t.w().dialog), (json!({"on": true, "time": "08:00"}), false));
    t.pass(1.0);
    assert_eq!(t.w().commands, [Command::Play]); // it is 08:00
}

#[test]
fn a_clicked_toast_goes_at_once() {
    let mut t = start(json!({}), song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.pass(1.0);
    t.toast_event(100);
    t.pass(0.1);
    let alpha = t.w().toast.as_ref().unwrap().alpha;
    assert!(alpha < 120, "{alpha}"); // it does not wait for the next look at the mouse
}
