mod common;
#[path = "common/http.rs"]
mod http;

use coverglow::app::{App, Desktop, Installed, Pane, grow};
use coverglow::config::Config;
use coverglow::draw::image::{Rgb, Rgba};
use coverglow::media::Command;
use coverglow::paths::AppPaths;
use coverglow::player::TrackState;
use coverglow::sound::Clock;
use coverglow::store::read_json;
use coverglow::win::desktop::{Monitor, Rect};
use coverglow::app::dialog::Open;
use coverglow::dialog::alarm::Spot;
use coverglow::dialog::{Dialog, Field, Kind};
use coverglow::palette::Rgb as Color;
use coverglow::win::ask::{Answer, Ask, Sign};
use coverglow::win::hotkeys::{Keys, Shortcut, Shortcuts};
use coverglow::win::window::{Event, Key};
use coverglow::net::{Http, Method, Net, Request};
use coverglow::stats::StatsFile;
use coverglow::summary::Period;
use coverglow::web::Settings;
use coverglow::widget::{Hit, Tab, Top};
use http::FakeHttp;
use serde_json::{Value, json};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use tempfile::TempDir;

/// What the made-up desktop saw, and what it answers.
#[derive(Default)]
struct World {
    full: u32,
    parts: u32,
    moves: Vec<(i32, i32)>,
    /// The card's first row on the screen in each whole picture.
    tops: Vec<i32>,
    rows: usize,
    at: (i32, i32),
    alpha: u8,
    /// The places whose wallpaper was asked for.
    behind: Vec<(i32, i32)>,
    hand: bool,
    st: TrackState,
    commands: Vec<Command>,
    opened: Vec<Option<String>>,
    /// Pages shown in the browser.
    browser: Vec<String>,
    volume: Option<f64>,
    peak: f64,
    light: bool,
    /// Pictures a second the screen shows.
    hz: f64,
    covered: bool,
    /// The window of the app under the mouse; None: none.
    under_mouse: Option<Pane>,
    toast: Option<ToastWindow>,
    dialogs: HashMap<Kind, DialogWindow>,
    raised: u32,
    asked: Vec<Ask>,
    question_raised: u32,
    answer: Option<Answer>,
    /// A game or film in front, and whether it shows the mouse.
    fullscreen: Option<Rect>,
    mouse_hidden: bool,
    desktop_in_front: bool,
    shortcuts: Option<Shortcuts>,
    /// Keys another program has.
    taken: Option<Keys>,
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
    /// The folder it is installed in; None: a dev build.
    installed: Option<std::path::PathBuf>,
    /// How the installer was started, and the settings and stats on disk at that moment.
    installs: Vec<(Vec<String>, Value, Value)>,
    install_fails: bool,
    data: std::path::PathBuf,
    /// Does it start with Windows?
    startup: bool,
    on_top: Option<bool>,
    monitors: Vec<Monitor>,
}

#[derive(Default)]
struct MenuWindow {
    drawn: u32,
    at: (i32, i32),
    height: usize,
    alphas: Vec<u8>,
    /// Top edge and height of each picture.
    places: Vec<(i32, i32)>,
}

#[derive(Default)]
struct DialogWindow {
    title: String,
    drawn: u32,
    size: (usize, usize),
    /// What is in its text field; None: it has no field.
    field: Option<String>,
    in_field: bool,
}

#[derive(Default)]
struct ToastWindow {
    drawn: u32,
    alpha: u8,
    at: (i32, i32),
    /// It changed its place while it could be seen; sliding in doesn't count.
    jumped: bool,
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
            m.places.push((m.at.1, img.h as i32));
            return;
        }
        if let Pane::Dialog(kind) = pane {
            let d = w.dialogs.get_mut(&kind).expect("it is open");
            (d.drawn, d.size) = (d.drawn + 1, (img.w, img.h));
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
        let top = (0..img.h).find(|y| img.pixel(100, *y)[3] > 200).unwrap_or(0);
        let top = w.at.1 + top as i32;
        w.tops.push(top);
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
    fn open_dialog(&mut self, kind: Kind, title: &str, _: (usize, usize), _: (Color, Color)) -> bool {
        let window = DialogWindow { title: title.into(), ..DialogWindow::default() };
        assert!(self.0.borrow_mut().dialogs.insert(kind, window).is_none(), "one of a kind");
        true
    }
    fn raise_dialog(&mut self, kind: Kind) {
        let mut w = self.0.borrow_mut();
        assert!(w.dialogs.contains_key(&kind));
        w.raised += 1;
    }
    fn close_dialog(&mut self, kind: Kind) {
        self.0.borrow_mut().dialogs.remove(&kind);
    }
    fn place_field(&mut self, kind: Kind, _: &Field, text: &str) {
        let mut w = self.0.borrow_mut();
        let d = w.dialogs.get_mut(&kind).unwrap();
        (d.field, d.in_field) = (Some(text.into()), true);
    }
    fn field_text(&mut self, kind: Kind) -> String {
        self.0.borrow().dialogs[&kind].field.clone().unwrap()
    }
    fn focus_field(&mut self, kind: Kind, on: bool) {
        self.0.borrow_mut().dialogs.get_mut(&kind).unwrap().in_field = on;
    }
    fn ask(&mut self, question: Ask) {
        self.0.borrow_mut().asked.push(question);
    }
    fn raise_question(&mut self) {
        self.0.borrow_mut().question_raised += 1;
    }
    fn answer(&mut self) -> Option<Answer> {
        self.0.borrow_mut().answer.take()
    }
    fn installed(&self) -> Option<Installed> {
        let folder = self.0.borrow().installed.clone()?;
        Some(Installed { folder, per_user: true })
    }
    fn run_installer(&mut self, args: &[String]) -> std::io::Result<()> {
        let mut w = self.0.borrow_mut();
        let file = |name: &str| read_json(&w.data.join(name)).unwrap_or(Value::Null);
        let on_disk = (args.to_vec(), file("config.json"), file("stats.json"));
        w.installs.push(on_disk);
        if w.install_fails { Err(std::io::ErrorKind::PermissionDenied.into()) } else { Ok(()) }
    }
    fn startup(&self) -> bool {
        self.0.borrow().startup
    }
    fn set_startup(&mut self, on: bool) {
        self.0.borrow_mut().startup = on;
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
            Pane::Dialog(_) => panic!("it doesn't fade"),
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
        let mut w = self.0.borrow_mut();
        let t = w.toast.as_mut().expect("drawn first");
        t.jumped |= t.alpha > 0 && at.0 != t.at.0;
        t.at = at;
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
    fn set_shortcuts(&mut self, keys: Option<&Shortcuts>) -> Vec<usize> {
        let mut w = self.0.borrow_mut();
        w.shortcuts = keys.copied();
        let taken = w.taken;
        keys.into_iter().flatten().enumerate().filter(|(_, k)| Some(**k) == taken).map(|(i, _)| i).collect()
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
    fn open_url(&mut self, url: &str) {
        self.0.borrow_mut().browser.push(url.into());
    }
    fn refresh_rate(&self) -> f64 {
        self.0.borrow().hz
    }
    fn prefers_light(&self) -> bool {
        self.0.borrow().light
    }
    fn wallpaper_changed(&mut self) -> bool {
        false
    }
    fn behind(&mut self, area: Rect) -> Option<Rgb> {
        self.0.borrow_mut().behind.push((area.left, area.top));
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

fn no_internet() -> Arc<FakeHttp> {
    FakeHttp::new(|_| http::dropped())
}

fn start_in(dir: TempDir, settings: Value, st: TrackState) -> Test {
    start_online(dir, settings, st, no_internet())
}

/// Without the list below the widget, unless the settings say so.
fn start_online(dir: TempDir, settings: Value, st: TrackState, http: Arc<FakeHttp>) -> Test {
    let paths = AppPaths::in_dir(dir.path());
    let cfg = Arc::new(Config::load(&paths.config));
    cfg.set("show_queue", json!(false));
    cfg.set("scale", json!(1.0));
    cfg.set("lang", json!("en"));
    for (k, v) in settings.as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    let fake = Fake::default();
    let full = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    *fake.0.borrow_mut() =
        World { st, under_mouse: Some(Pane::Widget), alpha: 255, volume: Some(0.5), monitors: vec![Monitor { full, work: full }], ..World::default() };
    let app = App::new(paths, cfg, fake.clone(), http, 1.0, 100.0);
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
        self.app.menu_open()
    }

    fn click(&mut self, x: i32, y: i32) {
        self.event(Event::Press { x, y, screen: (x + 900, y + 900) });
        self.event(Event::Release { x, y });
    }

    fn click_on(&mut self, hit: Hit) {
        let (x, y) = self.app.place_of(hit).unwrap_or_else(|| panic!("{hit:?} isn't there"));
        self.click(x, y);
    }

    /// Let the app and its threads work until this is so.
    fn wait(&mut self, what: &str, done: impl Fn(&Test) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while !done(self) {
            assert!(std::time::Instant::now() < end, "waited in vain: {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.pass(0.05);
        }
    }

    // ---- the windows with a title bar

    fn dialog_event(&mut self, kind: Kind, e: Event) {
        self.app.event(Pane::Dialog(kind), e, self.now);
    }

    fn dialog(&self, kind: Kind) -> &dyn Dialog {
        self.app.windows().iter().find(|d| d.kind() == kind).expect("it is open").any_ref()
    }

    fn is_open(&self, kind: Kind) -> bool {
        let open = self.app.windows().iter().any(|d| d.kind() == kind);
        assert_eq!(open, self.w().dialogs.contains_key(&kind));
        open
    }

    /// Is this text on the window? A wrapped one counts too.
    fn says(&self, kind: Kind, text: &str) -> bool {
        self.dialog(kind).texts().join(" ").contains(&text.replace('\n', " "))
    }

    /// Click the window's button or link with this text.
    fn press(&mut self, kind: Kind, text: &str) {
        let place = self.dialog(kind).place_of(text);
        let (x, y) = place.unwrap_or_else(|| panic!("no {text} on {:?}", self.dialog(kind).texts()));
        self.dialog_event(kind, Event::Press { x, y, screen: (0, 0) });
        if self.is_open(kind) {
            self.dialog_event(kind, Event::Release { x, y });
        }
    }

    /// Write this into the window's field.
    fn write(&mut self, kind: Kind, text: &str) {
        self.set().dialogs.get_mut(&kind).unwrap().field = Some(text.into());
        self.dialog_event(kind, Event::Typed);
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
    let app = App::new(paths.clone(), Arc::new(Config::load(&paths.config)), Fake::default(), no_internet(), 1.0, 0.0);
    for (key, value) in want.as_object().unwrap() {
        // a dev build runs next to the real app: these would get in its way
        let off = !cfg!(feature = "real-data") && ["hotkeys", "duck"].contains(&key.as_str());
        let want = if off { &json!(false) } else { value };
        assert_eq!(app.config().get(key).as_ref(), Some(want), "{key}");
    }
    assert!(["tr", "en", "es", "pl"].contains(&app.config().get("lang").unwrap().as_str().unwrap()));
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
    let (_, mut t) = ticks(json!({}), true, false);
    t.set().hz = 144.0;
    t.pass(6.0);
    let due = t.app.due();
    assert_eq!(t.app.tick(due), 15.625); // the wave never stops: not faster than it needs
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
    assert!(t.is_open(Kind::Song));
    t.click(350, 26); // the heart needs an account: later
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
fn a_paused_song_is_saved_once() {
    let mut t = start(json!({}), song("Tidal Lines", false));
    t.pass(1.0);
    let file = t.dir.path().join("last_track.json");
    std::fs::remove_file(&file).unwrap();
    t.pass(60.0);
    assert!(!file.exists());
    t.set().st = song("Tidal Lines", true); // it goes on: the place in the song is kept
    t.pass(12.0);
    assert!(file.exists());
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
        ("", "80%", "opacity", json!(80)),
        ("Widget", "Always on top", "mode", json!("top")),
        ("", "Lock position", "locked", json!(true)),
        ("", "Wavy progress bar", "wave", json!(false)),
        ("Notifications", "↖", "toast_pos", json!("tl")),
        ("", "Show in games", "toast_games", json!(false)),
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
    t.choose("Dil");
    t.choose("Polski");
    assert_eq!(t.cfg("lang"), "pl");
    t.menu_event(Event::Key(Key::Back));
    t.pass(0.3);
    assert!(t.app.menu_row("Wygląd").is_some());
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
fn the_menu_moves_without_jumps() {
    // downward and upward from the mouse: the edge at the mouse stays where it is
    for (y, up) in [(100, false), (1000, true)] {
        let mut t = start(json!({}), song("S", false));
        t.pass(1.0);
        t.event(Event::RightClick { screen: (600, y) });
        t.pass(0.4);
        let moved = |t: &Test| std::mem::take(&mut t.set().menu.as_mut().unwrap().places);
        let still = |places: &[(i32, i32)]| {
            let edge = |(top, h): (i32, i32)| if up { top + h } else { top };
            assert!(places.iter().all(|p| edge(*p) == edge(places[0])), "{places:?}");
        };
        let opening = moved(&t);
        still(&opening);
        assert!(opening.len() > 8 && opening.is_sorted_by_key(|p| p.1), "{opening:?}");
        let alphas = std::mem::take(&mut t.set().menu.as_mut().unwrap().alphas);
        assert!(alphas.is_sorted() && alphas.last() == Some(&255), "{alphas:?}");

        t.choose("Language"); // a lower page
        let turning = moved(&t);
        still(&turning);
        let main = opening.last().unwrap().1;
        assert!(turning.len() > 8 && turning[0].1 == main && turning.last().unwrap().1 < main);
        assert!(turning.is_sorted_by(|a, b| a.1 >= b.1), "{turning:?}");
        assert!(turning.windows(2).all(|p| p[0].1 - p[1].1 < main / 4), "{turning:?}");
        assert!(t.w().menu.as_ref().unwrap().alphas.is_empty(), "it stays solid");

        // it closes at once for the app, and fades out on the screen
        t.menu_event(Event::Release { x: 3, y: 3 });
        assert!(!t.menu_open());
        t.pass(0.06);
        let alphas = t.w().menu.as_ref().unwrap().alphas.clone();
        assert!(alphas.len() > 1 && alphas.is_sorted_by(|a, b| a > b), "{alphas:?}");
        t.menu_event(Event::Release { x: 100, y: 100 }); // too late
        t.pass(0.15);
        assert!(t.w().menu.is_none());
    }
}

/// The place and opacity of the menu's last picture, and the steps to the next pictures.
fn menu_steps(t: &mut Test, change: impl FnOnce(&mut Test)) -> ((i32, u8), Vec<(i32, u8)>) {
    let now = |t: &Test| {
        let w = t.w();
        let m = w.menu.as_ref().unwrap();
        (m.places.last().unwrap().1, *m.alphas.last().unwrap())
    };
    let before = now(t);
    change(t);
    let mut after = vec![now(t)];
    for _ in 0..3 {
        t.pass(0.016);
        after.push(now(t));
    }
    (before, after)
}

#[test]
fn an_interrupted_menu_goes_on_from_where_it_is() {
    let click = |t: &mut Test, row: &str| {
        let (x, y) = t.app.menu_row(row).unwrap();
        t.menu_event(Event::Release { x, y });
    };
    for y in [100, 1000] {
        let mut t = start(json!({}), song("S", false));
        t.pass(1.0);
        // closed while it opens: no leap to its full size
        t.event(Event::RightClick { screen: (600, y) });
        t.pass(0.045);
        let (before, after) = menu_steps(&mut t, |t| t.menu_event(Event::Key(Key::Escape)));
        assert!(before.1 < 255, "{before:?}");
        assert!(after.iter().all(|a| a.0 <= before.0 && a.1 <= before.1), "{before:?} {after:?}");
        t.pass(1.0);

        // a page chosen while it opens: it goes on becoming solid
        t.event(Event::RightClick { screen: (600, y) });
        t.pass(0.045);
        let (before, after) = menu_steps(&mut t, |t| click(t, "Appearance"));
        assert!(after[0].1.abs_diff(before.1) < 60 && (after[0].0 - before.0).abs() < 60, "{before:?} {after:?}");
        t.pass(1.0);
        assert_eq!(t.w().menu.as_ref().unwrap().alphas.last(), Some(&255));

        // back while a lower page comes, and closed on the way
        t.menu_event(Event::Key(Key::Escape));
        t.pass(1.0);
        click(&mut t, "Language");
        t.pass(0.045);
        let (before, after) = menu_steps(&mut t, |t| t.menu_event(Event::Key(Key::Escape)));
        assert!((after[0].0 - before.0).abs() < 60, "{before:?} {after:?}");
        assert!(after.is_sorted(), "{after:?}");
        let (before, after) = menu_steps(&mut t, |t| t.menu_event(Event::Key(Key::Escape)));
        assert!(after.iter().all(|a| a.0 <= before.0), "{before:?} {after:?}");
    }
}

#[test]
fn a_double_click_chooses_nothing_on_the_new_page() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    for page in ["Widget", "Language"] {
        let (x, y) = t.app.menu_row(page).unwrap();
        t.menu_event(Event::Release { x, y });
        t.pass(0.1);
        t.menu_event(Event::Release { x, y });
        assert!(t.menu_open() && !t.cfg("mini").as_bool().unwrap_or(false), "{page}");
        t.pass(0.5);
        t.menu_event(Event::Key(Key::Escape));
        t.pass(0.5);
    }
}

#[test]
fn a_menu_opens_while_the_last_one_fades_out() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    t.open_menu();
    t.menu_event(Event::Key(Key::Escape));
    t.pass(0.05);
    t.open_menu(); // the made-up desktop panics if both have a window
    assert!(t.menu_open() && t.w().menu.as_ref().unwrap().alphas.last() == Some(&255));
    t.pass(1.0);
    assert!(t.menu_open());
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
    // (top, old height, new height, work area) -> new top
    assert_eq!(grow(100, 80, 268, work(0, 1040)), 100);
    assert_eq!(grow(940, 80, 268, work(0, 1040)), 752);
    assert_eq!(grow(752, 268, 80, work(0, 1040)), 940);
    assert_eq!(grow(1000, 80, 268, work(0, 1040)), 772); // half under the taskbar: comes up
    assert_eq!(grow(20, 80, 268, work(60, 1080)), 60); // taskbar at the top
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
fn the_glass_fits_the_new_place_from_the_first_picture() {
    let mut t = start(json!({"x": 300, "y": 800, "bg": "glass"}), song("S", false));
    t.pass(1.0);
    for top in [988, 800] {
        t.set().behind.clear();
        t.event(Event::DoubleClick { x: 372, y: 40, screen: (0, 0) });
        t.event(Event::Release { x: 372, y: 40 });
        t.pass(1.0);
        assert_eq!(t.w().at, (300, top));
        // one that is drawn again later for another place would jump
        assert!(t.w().behind.iter().all(|at| *at == (300, top)), "{top}: {:?}", t.w().behind);
    }
}

#[test]
fn short_animations_are_as_fast_as_the_screen() {
    let pictures = |hz: f64, fps: u32| {
        let mut t = start(json!({"fps": fps}), song("S", true));
        t.set().hz = hz;
        t.pass(6.0); // it looks every five seconds
        let playing = t.app.due() - t.now;
        let full = t.w().full;
        t.event(Event::DoubleClick { x: 372, y: 40, screen: (0, 0) });
        t.event(Event::Release { x: 372, y: 40 });
        t.pass(0.29); // of 0.3 s
        assert!(playing > 0.0 && playing <= 0.0157 * if fps == 30 { 2.0 } else { 1.0 });
        t.w().full - full
    };
    assert!((40..=43).contains(&pictures(144.0, 60)), "{}", pictures(144.0, 60));
    assert!((40..=43).contains(&pictures(500.0, 60)), "{}", pictures(500.0, 60)); // not more than that
    assert!((18..=20).contains(&pictures(60.0, 60)), "{}", pictures(60.0, 60));
    assert!((9..=11).contains(&pictures(144.0, 30)), "{}", pictures(144.0, 30)); // the saver stays one
}

#[test]
fn the_glass_keeps_up_while_the_widget_is_dragged() {
    let mut t = start(json!({"mini": true, "bg": "glass", "x": 300, "y": 300}), song("S", false));
    t.pass(1.0);
    t.event(Event::Press { x: 200, y: 8, screen: (500, 308) });
    t.set().behind.clear();
    for i in 1..=100 {
        t.pass(0.01);
        t.event(Event::Move { x: 200, y: 8, screen: (500 + 5 * i, 308) });
    }
    let drawn = t.w().behind.len();
    assert!((55..=70).contains(&drawn), "{drawn}");
}

#[test]
fn a_card_without_room_below_moves_up_smoothly() {
    // stats at 100%: too high for the place below it
    let mut t = start(json!({"mini": true, "show_queue": true, "list_tab": "stats", "x": 300, "y": 500}), song("S", false));
    t.pass(1.0);
    t.set().tops.clear();
    t.event(Event::DoubleClick { x: 200, y: 8, screen: (0, 0) });
    t.event(Event::Release { x: 200, y: 8 });
    t.pass(1.0);
    let tops = t.w().tops.clone();
    assert_eq!((tops[0], tops[tops.len() - 1]), (500, 466), "{tops:?}");
    assert!(tops.windows(2).all(|p| (p[0] - p[1]).abs() <= 6), "{tops:?}");
}

#[test]
fn the_card_comes_back_to_where_it_was_put() {
    let mut t = start(json!({"mini": true, "show_queue": true, "list_tab": "stats", "x": 300, "y": 500}), song("S", false));
    t.pass(1.0);
    let toggle = |t: &mut Test| {
        t.event(Event::DoubleClick { x: 200, y: 8, screen: (0, 0) });
        t.event(Event::Release { x: 200, y: 8 });
        t.pass(1.0);
        t.w().at
    };
    assert_eq!([toggle(&mut t), toggle(&mut t)], [(300, 466), (300, 500)]);
    // also when other heights came in between
    toggle(&mut t);
    t.click_on(Hit::Collapse);
    t.pass(1.0);
    assert_eq!(toggle(&mut t), (300, 500));
    // put elsewhere while it is open: that place counts from now on
    toggle(&mut t);
    t.event(Event::Press { x: 200, y: 8, screen: (500, 508) });
    t.event(Event::Move { x: 200, y: 8, screen: (500, 108) });
    t.event(Event::Release { x: 200, y: 8 });
    assert_eq!(t.w().at, (300, 100));
    assert_eq!([toggle(&mut t), toggle(&mut t)], [(300, 100), (300, 100)]);
}

/// Every look that finds the title where it was costs power for nothing.
#[test]
fn a_scrolling_title_wakes_the_app_only_when_it_moves() {
    let long = "A title that is much too long for the small pill of the mini mode";
    let mut t = start(json!({"mini": true, "scale": 0.75}), song(long, true));
    t.pass(3.0); // it waits two seconds at the start
    let (parts, end, mut looks) = (t.w().parts, t.now + 5.0, 0);
    while t.app.due() <= end {
        t.now = t.app.due() + 0.001; // Windows is up to a millisecond late
        t.app.wake(t.now);
        looks += 1;
    }
    let moves = t.w().parts - parts;
    assert!((115..=125).contains(&moves), "{moves}"); // 24 pixels a second
    assert!(looks <= moves + 12, "{looks} looks for {moves} moves");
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

    fn on_toast(&mut self, e: Event) {
        self.app.event(Pane::Toast, e, self.now);
    }

    /// The mouse goes to a place on the toast.
    fn hover_toast(&mut self, (x, y): (i32, i32)) {
        self.set().under_mouse = Some(Pane::Toast);
        self.on_toast(Event::Move { x, y, screen: (0, 0) });
    }

    fn click_toast(&mut self, (x, y): (i32, i32)) {
        self.on_toast(Event::Press { x, y, screen: (0, 0) });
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
fn a_toast_goes_away_whatever_the_screens_rate() {
    for hz in [60.0, 75.0, 120.0, 144.0, 240.0] {
        let mut t = start(json!({}), song("First", true));
        t.set().hz = hz;
        t.pass(6.0); // it looks every five seconds
        t.next_song("Second");
        t.pass(1.0);
        assert_eq!(t.w().toast.as_ref().unwrap().alpha, 255, "{hz}");
        t.pass(5.0);
        let (alpha, at) = t.w().toast.as_ref().map(|w| (w.alpha, w.at)).unwrap();
        assert_eq!((alpha, at), (0, (-30000, -30000)), "{hz}"); // else it takes clicks, nearly unseen
    }
}

#[test]
fn a_visible_toast_is_renewed_in_place() {
    let mut t = start(json!({"osd": true}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Louder));
    t.pass(0.7);
    let at = t.w().toast.as_ref().unwrap().at;
    t.event(Event::Shortcut(Shortcut::Louder));
    assert_eq!(t.w().toast.as_ref().unwrap().at, at);
}

#[test]
fn no_song_toast_while_the_widget_is_in_view() {
    let mut t = start(json!({}), song("First", true));
    t.pass(1.0);
    t.set().desktop_in_front = true;
    t.next_song("Second");
    t.pass(1.0);
    assert_eq!(t.toast(), (false, 0));
    t.set().fullscreen = Some(GAME);
    t.next_song("Third");
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 1));
}

#[test]
fn a_song_toast_follows_play_and_pause() {
    let mut t = start(json!({}), song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.pass(1.0);
    t.set().st.playing = false;
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 2));
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 2)); // drawn once for it
}

#[test]
fn a_new_song_leaves_a_message_that_comes_once() {
    let mut t = with_memory(true);
    t.pass(9.0);
    let before = t.toast();
    assert!(before.0);
    t.next_song("Second");
    t.pass(1.0);
    assert_eq!(t.toast(), before);
    t.pass(10.0);
    t.next_song("Third");
    t.pass(1.0);
    assert_eq!(t.toast(), (true, before.1 + 1));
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

/// Places on the toast of a song: its buttons with a heart, and beside them.
const HEART: (i32, i32) = (100, 64);
const PREV: (i32, i32) = (136, 64);
const PAUSE: (i32, i32) = (172, 64);
const TITLE: (i32, i32) = (150, 30);

fn with_song_toast(settings: Value) -> Test {
    let mut t = start(settings, song("First", true));
    t.pass(1.0);
    t.next_song("Second");
    t.pass(1.0);
    assert_eq!(t.toast(), (true, 1));
    t
}

#[test]
fn a_message_over_a_songs_toast_is_never_at_the_old_place() {
    let mut t = with_song_toast(json!({}));
    t.event(Event::Shortcut(Shortcut::Louder));
    t.pass(0.5);
    let w = t.w();
    let toast = w.toast.as_ref().unwrap();
    assert!(!toast.jumped && toast.alpha == 255 && toast.drawn > 1);
}

#[test]
fn the_toasts_hover_buttons_work() {
    let (mut t, net) = online(json!({"show_queue": false}), song("First", true));
    t.pass(1.0);
    t.next_song("S");
    t.pass(1.0);
    t.hover_toast(HEART);
    t.wait("the like state", |t| t.app.liked());
    t.click_toast(HEART);
    t.wait("the request", |_| asked(&net, Method::Delete, "/me/library").len() == 1);
    for at in [PREV, PAUSE] {
        t.hover_toast(at);
        t.click_toast(at);
    }
    t.pass(1.0);
    assert_eq!(t.w().commands, [Command::Prev, Command::Toggle]);
    assert!(t.toast().0 && t.w().opened.is_empty());
}

#[test]
fn the_toast_shows_its_buttons_under_the_mouse() {
    let mut t = with_song_toast(json!({}));
    t.hover_toast(TITLE);
    assert!(t.toast().1 == 2 && !t.w().hand);
    t.hover_toast(PREV);
    assert!(t.toast().1 == 3 && t.w().hand);
    t.hover_toast((PREV.0 + 1, PREV.1));
    assert_eq!(t.toast().1, 3);
    t.set().under_mouse = None;
    t.on_toast(Event::Leave);
    assert!(t.toast().1 == 4 && !t.w().hand);
}

#[test]
fn a_still_mouse_shows_the_buttons() {
    let mut t = with_song_toast(json!({}));
    t.set().under_mouse = Some(Pane::Toast);
    t.pass(0.3);
    assert_eq!(t.toast().1, 2);
    t.set().under_mouse = None; // and Leave got lost
    t.pass(0.3);
    assert_eq!(t.toast().1, 3);
}

#[test]
fn no_hover_buttons_over_a_game() {
    let mut t = with_song_toast(json!({}));
    t.hover_toast(PREV);
    t.next_song("Third"); // they stay for the next song
    t.set().under_mouse = Some(Pane::Toast);
    t.pass(1.0);
    t.click_toast(HEART);
    assert_eq!(t.w().commands, [Command::Prev]); // without a login it stands there
    t.next_song("Fourth");
    t.set().fullscreen = Some(GAME);
    t.pass(1.0);
    let drawn = t.toast().1;
    t.hover_toast(HEART);
    t.pass(0.5);
    t.click_toast(HEART);
    assert_eq!((t.toast().1, t.w().commands.len()), (drawn, 1));
    assert!(t.w().opened.is_empty() && t.toast().0); // a click beside the skip button does nothing
}

#[test]
fn a_game_that_starts_under_a_toast_gets_the_mouse() {
    let mut t = with_song_toast(json!({}));
    t.hover_toast(HEART);
    t.set().under_mouse = Some(Pane::Toast);
    t.set().fullscreen = Some(GAME);
    t.pass(0.5);
    assert!(t.w().toast.as_ref().unwrap().through);
    t.click_toast(HEART);
    assert!(t.w().commands.is_empty());
    t.pass(6.0);
    assert!(!t.toast().0); // the mouse doesn't hold it there
}

#[test]
fn the_next_song_waits_while_the_mouse_is_on_the_toast() {
    let mut t = before_the_end(json!({"toast_secs": 60}));
    t.next_song("Other");
    t.pass(1.0);
    t.next_song("S");
    t.pass(1.0);
    t.hover_toast(PAUSE);
    t.set().under_mouse = Some(Pane::Toast);
    t.set().st.pos = 191.0;
    t.pass(1.0);
    t.click_toast(PAUSE);
    assert!(t.w().commands == [Command::Toggle] && t.w().opened.is_empty());
}

#[test]
fn without_a_login_there_is_no_heart() {
    let mut t = with_song_toast(json!({}));
    t.hover_toast(HEART);
    t.click_toast(HEART);
    assert_eq!(t.w().commands, [Command::Prev]); // it stands there instead
    assert!(!t.is_open(Kind::Connect));
}

#[test]
fn a_right_click_closes_the_toast() {
    let mut t = with_song_toast(json!({"osd": true}));
    for message in [false, true] {
        if message {
            t.event(Event::Shortcut(Shortcut::Louder));
            t.pass(0.5);
        }
        assert!(t.toast().0);
        t.on_toast(Event::RightClick { screen: (0, 0) });
        t.pass(0.6);
        assert!(!t.toast().0 && t.w().opened.is_empty());
    }
}

#[test]
fn the_toast_counts_earlier_plays() {
    let dir = tempfile::tempdir().unwrap();
    let key = "Second\tNova Harbor";
    let day = json!({"sec": 300.0, "plays": 3, "artists": {"Nova Harbor": 300.0}, "tracks": {key: 300.0}, "counts": {key: 3}});
    std::fs::write(dir.path().join("stats.json"), json!({"days": {"2025-01-01": day}}).to_string()).unwrap();
    let mut t = start_in(dir, json!({}), song("First", true));
    t.pass(1.0);
    for (title, artist, plays) in [("Second", "Nova Harbor", 3), ("Second", "Another Band", 0), ("Third", "Nova Harbor", 0)] {
        t.next_song(title);
        t.set().st.artist = artist.into();
        t.pass(1.0);
        assert!(t.toast().0);
        assert_eq!(t.app.toast_plays().unwrap_or(0), plays);
    }
}

#[test]
fn song_toasts_can_be_off_in_games() {
    let mut t = start(json!({"toast_games": false, "osd": true}), song("First", true));
    t.pass(1.0);
    t.set().fullscreen = Some(GAME);
    t.next_song("Second");
    t.pass(1.0);
    assert!(!t.toast().0);
    t.event(Event::Shortcut(Shortcut::Louder)); // this one was asked for
    t.pass(0.5);
    assert!(t.toast().0);
    t.pass(3.0);
    t.set().fullscreen = None;
    t.next_song("Third");
    t.pass(1.0);
    assert!(t.toast().0);
}

/// "S" is playing, Spotify's queue is known, and the next song may be shown early.
fn before_the_end(settings: Value) -> Test {
    let mut all = json!({"show_queue": false, "toast_next": true});
    all.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    let slow_cover = |r: &Request| {
        if r.url.contains("scdn.co/red") {
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        spotify(r)
    };
    let (mut t, _) = online_with(slow_cover, all, song("S", true));
    t.set().under_mouse = None;
    t.wait("the queue", |t| t.app.liked()); // the like state is asked for after it
    t
}

#[test]
fn showing_the_next_song_needs_a_login() {
    for login in [false, true] {
        let mut t = if login { online(json!({}), song("S", true)).0 } else { start(json!({}), song("S", true)) };
        t.pass(1.0);
        t.open_menu();
        t.choose("Notifications");
        assert_eq!(t.app.menu_row("Show the next song early").is_some(), login); // grey rows can't be clicked
    }
}

#[test]
fn whether_the_next_song_shows_is_decided_once() {
    let mut t = before_the_end(json!({}));
    t.set().desktop_in_front = true;
    t.set().st.pos = 191.0;
    t.pass(1.0);
    t.set().desktop_in_front = false;
    t.pass(1.0);
    assert!(!t.toast().0);
}

#[test]
fn the_next_song_is_shown_early() {
    let mut t = before_the_end(json!({}));
    t.set().st.pos = 189.0;
    t.pass(1.0);
    assert!(!t.toast().0);
    t.set().st.pos = 191.0;
    t.pass(0.5);
    assert!(t.toast().0);
    t.pass(6.0);
    assert!(!t.toast().0);
    t.set().st.pos = 100.0; // back, and again to the end
    t.pass(1.0);
    t.set().st.pos = 191.0;
    t.pass(1.0);
    assert!(!t.toast().0);
}

#[test]
fn no_next_song_when_it_makes_no_sense() {
    type Change = fn(&mut World);
    let cases: [(&str, Value, Change); 8] = [
        ("off", json!({"toast_next": false}), |_| {}),
        ("paused", json!({}), |w| w.st.playing = false),
        ("this song again", json!({}), |w| w.st.repeat = 1),
        ("too short", json!({}), |w| (w.st.pos, w.st.end) = (16.0, 25.0)),
        ("too late", json!({}), |w| w.st.pos = 198.0),
        ("the queue of another song", json!({}), |w| w.st.title = "T".into()),
        ("the widget is in view", json!({}), |w| w.desktop_in_front = true),
        ("a game", json!({"toast_games": false}), |w| w.fullscreen = Some(GAME)),
    ];
    for (why, settings, change) in cases {
        let mut t = before_the_end(settings);
        t.set().st.pos = 191.0;
        change(&mut t.set());
        t.pass(1.0);
        assert!(!t.toast().0, "{why}");
    }
    // the saved queue of the last run
    let t = before_the_end(json!({}));
    let mut t = start_in(t.dir, json!({"toast_next": true}), song("S", true));
    t.set().under_mouse = None;
    t.set().st.pos = 191.0;
    t.pass(1.0);
    assert!(!t.toast().0);
}

#[test]
fn the_next_toast_has_only_the_skip_button() {
    let mut t = before_the_end(json!({}));
    t.set().st.pos = 191.0;
    t.pass(0.5);
    t.wait("its cover", |t| t.toast().1 == 2); // it came later
    t.hover_toast(PREV);
    t.pass(1.0);
    assert_eq!(t.toast().1, 2);
    t.click_toast((310, 40));
    t.click_toast(HEART);
    assert_eq!(t.w().commands, [Command::Next]);
    assert_eq!(t.w().opened.len(), 1); // like anywhere on a song's toast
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
fn the_sleep_timer_can_wait_for_the_end_of_the_song() {
    let sleepy = || {
        let mut t = start(json!({"wave": false}), song("S", true)); // at 50 of 200 seconds
        t.set().st.updated = Some(0.0);
        t.pass(1.0);
        t.open_menu();
        t.choose("Sleep timer");
        t.choose("End of this song");
        t.menu_event(Event::Close);
        t
    };
    let at = |t: &mut Test, title: &str, pos: f64| {
        (t.set().st.title, t.set().st.pos) = (title.into(), pos);
        t.pass(1.0);
        (t.w().commands.clone(), t.app.sleeps())
    };
    let (waits, paused) = ((vec![], true), (vec![Command::Pause], false));
    let mut t = sleepy();
    assert_eq!(at(&mut t, "S", 190.0), waits);
    assert_eq!(t.w().volume, Some(0.5)); // the end is heard as it is
    assert_eq!(at(&mut t, "S", 199.7), paused);
    assert_eq!(at(&mut t, "Next", 199.7), paused); // once only

    // skipped: now the new song counts
    let mut t = sleepy();
    assert_eq!(at(&mut t, "Skipped to", 3.0), waits);
    assert_eq!(at(&mut t, "Skipped to", 199.7), paused);

    // Spotify blends the songs: the next one comes before the end
    let mut t = sleepy();
    assert_eq!(at(&mut t, "S", 190.0), waits);
    assert_eq!(at(&mut t, "Next", 1.0), paused);

    // paused by hand just before the end, or of unknown length: nothing to do
    let mut t = sleepy();
    t.set().st.playing = false;
    assert_eq!(at(&mut t, "S", 199.7), waits);
    let mut t = sleepy();
    t.set().st.end = 0.0;
    assert_eq!(at(&mut t, "S", 30.0), waits);

    // another choice takes its place
    let mut t = sleepy();
    t.open_menu();
    t.choose("Sleep timer");
    t.choose("Off");
    assert_eq!(at(&mut t, "S", 199.7), (vec![], false));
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
    assert!(t.w().shortcuts.is_none());
    t.open_menu();
    t.choose("Keyboard shortcuts");
    t.choose("Enable shortcuts");
    assert!(t.w().shortcuts.is_some());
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
    assert!(shown(on(), false, false, false, Shortcut::Prev)); // it may only start the same song again
    assert!(shown(json!({"osd": true, "notify": false}), false, false, false, Shortcut::Next));
}

/// The shortcut for the next song as Windows has it now.
fn next_keys(t: &Test) -> Option<String> {
    t.w().shortcuts.map(|all| all[1].to_string())
}

#[test]
fn a_shortcut_can_be_changed() {
    let press = |t: &mut Test, keys: &str| t.menu_event(Event::Keys(Keys::parse(keys).unwrap()));
    let mut t = start(json!({"hotkeys": true}), song("S", true));
    t.pass(1.0);
    assert_eq!(next_keys(&t).as_deref(), Some("Ctrl+Alt+→"));
    t.open_menu();
    t.choose("Keyboard shortcuts");
    press(&mut t, "Ctrl+Alt+N"); // no row was clicked
    assert_eq!(next_keys(&t).as_deref(), Some("Ctrl+Alt+→"));

    t.choose("Next track");
    assert_eq!(next_keys(&t), None); // or the old keys would skip the song instead of arriving here
    press(&mut t, "Alt+Shift+N");
    assert_eq!(next_keys(&t).as_deref(), Some("Alt+Shift+N"));
    assert_eq!(t.cfg("shortcuts"), json!({"hk_next": "Alt+Shift+N"}));
    press(&mut t, "Ctrl+Alt+N"); // that was all
    assert_eq!(next_keys(&t).as_deref(), Some("Alt+Shift+N"));

    // taken by Coverglow, by everybody, by another program: it goes on asking
    t.set().taken = Keys::parse("Ctrl+Alt+T");
    t.choose("Next track");
    for taken in ["Ctrl+Alt+P", "Ctrl+C", "Ctrl+Alt+T"] {
        press(&mut t, taken);
        assert_eq!(next_keys(&t), None, "{taken}");
    }
    assert_eq!(t.cfg("shortcuts"), json!({"hk_next": "Alt+Shift+N"}));
    press(&mut t, "Ctrl+Alt+N");
    assert_eq!(next_keys(&t).as_deref(), Some("Ctrl+Alt+N"));

    t.choose("Reset to default");
    assert_eq!((next_keys(&t).as_deref(), t.cfg("shortcuts")), (Some("Ctrl+Alt+→"), Value::Null));
}

/// While it waits for the keys no shortcut works, so every way out has to bring them back.
#[test]
fn shortcuts_come_back_when_no_keys_are_chosen() {
    type Way = (&'static str, fn(&mut Test));
    let ways: [Way; 5] = [
        ("Esc", |t| t.menu_event(Event::Key(Key::Escape))),
        ("another row", |t| t.choose("On-screen display for shortcuts")),
        ("closed", |t| t.menu_event(Event::Close)),
        ("opened elsewhere", |t| t.open_menu()),
        ("another window", |t| {
            t.set().menu_lost_focus = true;
            t.menu_event(Event::FocusLost);
            t.pass(0.5);
        }),
    ];
    for (way, leave) in ways {
        let mut t = start(json!({"hotkeys": true}), song("S", true));
        t.pass(1.0);
        t.open_menu();
        t.choose("Keyboard shortcuts");
        t.choose("Next track");
        assert_eq!(next_keys(&t), None, "{way}");
        leave(&mut t);
        assert_eq!(next_keys(&t).as_deref(), Some("Ctrl+Alt+→"), "{way}");
    }
    // Esc only ends the waiting
    let mut t = start(json!({"hotkeys": true}), song("S", true));
    t.open_menu();
    t.choose("Keyboard shortcuts");
    t.choose("Next track");
    t.menu_event(Event::Key(Key::Escape));
    assert!(t.menu_open() && t.app.menu_row("Next track").is_some());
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
        assert_eq!((&t.w().copied[..], &t.w().saved[..]), (&["1080x1350".to_string()][..], &["ACDC Live - Nova Harbor".to_string()][..]));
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
        assert!(t.w().dialogs.contains_key(&Kind::Alarm) && !t.menu_open());
    }
    assert_eq!(t.w().raised, 1); // it was already open
    let click = |t: &mut Test, spot| {
        let [Open::Alarm(d)] = t.app.windows() else { panic!() };
        let (x, y) = d.place_of(spot).unwrap();
        t.app.event(Pane::Dialog(Kind::Alarm), Event::Press { x, y, screen: (0, 0) }, t.now);
        t.app.event(Pane::Dialog(Kind::Alarm), Event::Release { x, y }, t.now);
    };
    click(&mut t, Spot::Step(0, 1));
    click(&mut t, Spot::Step(1, 1));
    assert_eq!(t.cfg("alarm"), json!({"on": false, "time": "07:59"})); // not before Save
    click(&mut t, Spot::Save);
    assert_eq!((t.cfg("alarm"), t.w().dialogs.len()), (json!({"on": true, "time": "08:00"}), 0));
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

// ---- the list below the widget

/// Height of the picture (rows shown to Windows) with a body this high.
fn with_body(body: usize) -> usize {
    268 + 8 + 52 + body + 4
}

fn rows_body(rows: usize) -> usize {
    with_body(rows * 56 + 10)
}

fn track_json(name: &str, cover: &str) -> Value {
    json!({"type": "track", "id": name.to_lowercase(), "name": name, "uri": format!("spotify:track:{name}"), "duration_ms": 61000,
           "artists": [{"name": "Artist", "uri": "spotify:artist:1"}],
           "album": {"name": "Album", "uri": "spotify:album:1", "images": [{"width": 64, "url": cover}]}})
}

/// A Spotify that knows a queue of A, B and C, 7 playlists, and the lyrics of every song.
fn spotify(r: &Request) -> http::Answer {
    let url = r.url.as_str();
    if http::is_token(r) {
        http::token()
    } else if url.contains("/me/player/queue") {
        let queue = ["A", "B", "C"].map(|n| track_json(n, "https://i.scdn.co/red"));
        http::ok(json!({"currently_playing": track_json("S", "https://i.scdn.co/s"), "queue": queue}))
    } else if url.contains("/me/playlists") {
        let list = |i: u64| json!({"name": format!("List {i}"), "uri": format!("spotify:playlist:{i}"), "tracks": {"total": i}, "images": []});
        http::ok(json!({"items": (0..7).map(list).collect::<Vec<_>>(), "next": null}))
    } else if url.contains("/me/player/devices") {
        let device = |id: &str, on: bool| json!({"id": id, "name": id.to_uppercase(), "type": "Speaker", "is_active": on});
        http::ok(json!({"devices": [device("pc", true), device("tv", false)]}))
    } else if url.contains("/tracks/s") {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mut t = track_json("S", "https://i.scdn.co/big");
        t["artists"] = json!([{"name": "First", "uri": "spotify:artist:1"}, {"name": "Second", "uri": "spotify:artist:2"}]);
        t["album"]["album_type"] = "single".into();
        t["album"]["release_date"] = "2025-03-14".into();
        t["album"]["release_date_precision"] = "day".into();
        t["album"]["total_tracks"] = 12.into();
        (t["track_number"], t["disc_number"], t["explicit"]) = (3.into(), 2.into(), true.into());
        t["external_ids"] = json!({"isrc": "TR123"});
        http::ok(t)
    } else if url.contains("/search?q=slow") {
        std::thread::sleep(std::time::Duration::from_millis(400));
        http::ok(json!({"tracks": {"items": [track_json("Slow", "https://i.scdn.co/x")]}}))
    } else if url.contains("/search?q=none") {
        http::ok(json!({"tracks": {"items": []}}))
    } else if url.contains("/search?q=broken") {
        http::status(502)
    } else if url.contains("/search?q=gone") {
        http::dropped()
    } else if url.contains("/search?") {
        http::ok(json!({"tracks": {"items": [track_json("Found 1", "https://i.scdn.co/x"), track_json("Found 2", "https://i.scdn.co/y")]}}))
    } else if url.contains("/me/player/play") {
        http::status(404)
    } else if url.contains("lrclib.net") {
        http::ok(json!({"syncedLyrics": "[00:10.00]one\n[00:20.00]two\n[00:48.00]three\n[00:52.00]four"}))
    } else if url.contains("i.scdn.co") {
        Ok(std::fs::read("../icon.png").unwrap())
    } else {
        http::ok(json!([true]))
    }
}

/// Stats with songs heard on two days.
fn write_listening(dir: &TempDir) {
    // (song() is by someone else: its artist may be spelled differently)
    let day = json!({"sec": 100.0, "plays": 1, "artists": {"Artist": 100.0}, "tracks": {"S\tArtist": 100.0, "Tidal\tArtist": 50.0}, "counts": {"S\tArtist": 2}});
    let stats = json!({"days": {"2024-03-05": day, "2025-01-02": day}});
    std::fs::write(dir.path().join("stats.json"), stats.to_string()).unwrap();
}

#[test]
fn the_cover_opens_the_details() {
    for mini in [false, true] {
        let mut t = start(json!({"mini": mini}), song("S", true));
        t.pass(1.0);
        t.click_on(Hit::Art);
        assert_eq!(t.w().dialogs[&Kind::Song].title, "S");
        assert!(t.w().opened.is_empty());
        t.click_on(Hit::Art);
        assert_eq!(t.w().raised, 1);
        // a_song_without_an_id_is_not_looked_up; the search does instead
        t.press(Kind::Song, &en("sd_open"));
        t.press(Kind::Song, &en("sh_link"));
        let w = t.w();
        assert!(w.opened[0].as_ref().unwrap().starts_with("spotify:search:S%20"), "{:?}", w.opened);
        assert!(w.copied[0].starts_with("https://open.spotify.com/search/S%20"));
    }
    let mut t = start(json!({}), TrackState::default()); // Spotify is closed
    t.pass(1.0);
    t.click_on(Hit::Art);
    assert!(!t.is_open(Kind::Song));
    assert_eq!(t.w().opened, [None]);
}

/// Not to those of the song that plays by then.
#[test]
fn the_details_link_to_their_own_song() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    t.click_on(Hit::Art);
    t.set().st = TrackState { artist: "Somebody Else".into(), album: "Theirs".into(), ..song("Other", true) };
    t.pass(1.0);
    t.press(Kind::Song, "Nova Harbor");
    t.press(Kind::Song, "Blue Static");
    let want = ["spotify:search:Nova%20Harbor", "spotify:search:Blue%20Static%20Nova%20Harbor"];
    assert_eq!(t.w().opened, want.map(|u| Some(u.to_string())));
}

#[test]
fn they_show_what_is_known_at_once_and_the_rest_follows() {
    let dir = tempfile::tempdir().unwrap();
    http::logged_in(dir.path()).save();
    write_listening(&dir);
    let net = FakeHttp::new(spotify);
    let mut t = start_online(dir, json!({"show_queue": true}), song("S", false), net.clone());
    t.wait("the like", |t| t.app.liked());
    t.click_on(Hit::Art);
    for text in ["Duration", "♥ Liked", "YOUR LISTENING"] {
        assert!(t.says(Kind::Song, text), "{text}: {:?}", t.dialog(Kind::Song).texts());
    }
    // my_listening_is_shown
    let mine = "Total 3 min · 4 plays · 2 different days First: 2024-03-05   ·   Last: 2025-01-02   ·   Most: 2024";
    assert!(t.says(Kind::Song, mine), "{:?}", t.dialog(Kind::Song).texts());
    assert!(!t.says(Kind::Song, "ISRC"));
    t.wait("the rest", |t| t.says(Kind::Song, "ISRC"));
    for text in ["Type Single", "Released 14 March 2025", "Track 3 / 12  ·  Disc 2", "Explicit 🅴", "ISRC TR123", "♥ Liked"] {
        assert!(t.says(Kind::Song, text), "{text}: {:?}", t.dialog(Kind::Song).texts());
    }
    // each_artist_has_a_link
    for text in ["First", "Second", "Album", &en("sd_open")] {
        t.press(Kind::Song, text);
    }
    let opened = ["artist:1", "artist:2", "album:1", "track:s"].map(|u| Some(format!("spotify:{u}")));
    assert_eq!(t.w().opened, opened);
    // the_link_is_the_songs_own_page_when_known
    t.press(Kind::Song, &en("sh_link"));
    assert!(t.says(Kind::Song, &en("sh_link_ok")));
    t.open_menu();
    t.choose("Share");
    t.choose("Copy link");
    assert_eq!(t.w().copied, ["https://open.spotify.com/track/s", "https://open.spotify.com/track/s"]);
    // a_late_answer_to_a_closed_window_is_dropped
    t.dialog_event(Kind::Song, Event::Close);
    t.click_on(Hit::Art);
    t.dialog_event(Kind::Song, Event::Close);
    std::thread::sleep(std::time::Duration::from_millis(300));
    t.pass(1.0);
    assert!(!t.is_open(Kind::Song));
}

#[test]
fn a_failed_lookup_keeps_what_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    http::logged_in(dir.path()).save();
    let net = FakeHttp::new(|r| if r.url.contains("/tracks/") { http::status(500) } else { spotify(r) });
    let mut t = start_online(dir, json!({"show_queue": true}), song("S", false), net.clone());
    t.wait("the like", |t| t.app.liked());
    t.click_on(Hit::Art);
    let before: Vec<String> = t.dialog(Kind::Song).texts().iter().map(|s| s.to_string()).collect();
    assert!(t.says(Kind::Song, "First time listening"));
    t.wait("the refusal", |_| net.count("/tracks/s") >= 1);
    std::thread::sleep(std::time::Duration::from_millis(1000)); // it tries twice
    t.pass(1.0);
    assert_eq!(t.dialog(Kind::Song).texts(), before);
}

#[test]
fn the_magnifier_opens_it() {
    let dir = tempfile::tempdir().unwrap();
    write_listening(&dir);
    let mut t = start_in(dir, json!({"show_queue": true, "list_tab": "stats"}), song("S", false));
    t.pass(1.0);
    t.click_on(Hit::SearchHistory);
    assert!(t.w().dialogs[&Kind::History].in_field);
    let full = t.w().full;
    t.write(Kind::History, "tidal");
    t.pass(0.15);
    assert!(!t.says(Kind::History, "1 results"));
    t.pass(0.1);
    assert!(t.says(Kind::History, "1 results") && t.says(Kind::History, "Tidal  ·  Artist"));
    assert!(t.w().full - full < 3);
    t.press(Kind::History, &en("hs_open"));
    assert_eq!(t.w().opened, [Some("spotify:search:Tidal%20Artist".to_string())]);
    // an old index is made anew
    t.pass(400.0);
    t.write(Kind::History, "s artist");
    t.pass(0.3);
    assert!(t.says(Kind::History, "S  ·  Artist"));
    // closing_history_cancels_its_pending_search
    t.write(Kind::History, "x");
    t.dialog_event(Kind::History, Event::Close);
    t.pass(1.0);
    t.open_menu();
    t.choose("Search history…");
    assert!(t.is_open(Kind::History) && !t.menu_open());
}

// ---- import

/// An export as Spotify sends it, and the app with its Account page's Import chosen.
fn importing(dir: TempDir, export: &str) -> (Test, std::path::PathBuf) {
    let file = dir.path().join("StreamingHistory0.json");
    std::fs::write(&file, export).unwrap();
    let mut t = start_in(dir, json!({"show_queue": true, "queue_collapsed": true}), TrackState::default());
    t.pass(1.0);
    choose_import(&mut t);
    (t, file)
}

fn choose_import(t: &mut Test) {
    t.open_menu();
    t.choose(&en("mn_account"));
    t.choose(&en("m_import"));
}

fn told(t: &Test, sign: Sign, text: &str) -> bool {
    matches!(t.w().asked.last(), Some(Ask::Tell { text: said, sign: s, .. }) if *s == sign && said.contains(text))
}

const EXPORT: &str = r#"[{"endTime": "2024-06-01 12:00", "msPlayed": 7200000, "trackName": "S", "artistName": "A"},
    {"endTime": "2025-06-01 12:00", "msPlayed": 3600000, "trackName": "Old", "artistName": "A"}]"#;

fn answer(t: &mut Test, a: Answer) {
    t.set().answer = Some(a);
}

#[test]
fn an_import_shows_the_stats() {
    let (mut t, file) = importing(tempfile::tempdir().unwrap(), EXPORT);
    assert_eq!(t.w().asked, [Ask::OpenFiles { title: en("imp_title") }]);
    // the_widget_goes_on_while_a_question_is_open, and only one is
    let full = t.w().full;
    choose_import(&mut t);
    t.click_on(Hit::Collapse);
    t.pass(1.0);
    assert!(t.w().full > full && t.w().asked.len() == 1);
    t.click_on(Hit::Collapse);
    // an open history window gets the new numbers
    t.open_menu();
    t.choose(&en("hs_menu"));
    answer(&mut t, Answer::Files(vec![file]));
    t.wait("the import", |t| t.w().asked.len() == 2);
    assert!(told(&t, Sign::Info, "Imported 2 plays (3 hours, 2024-06-01 – 2025-06-01)."), "{:?}", t.w().asked);
    assert_eq!([t.cfg("list_tab"), t.cfg("stats_period"), t.cfg("queue_collapsed")], [json!("stats"), json!("all"), json!(false)]);
    answer(&mut t, Answer::Yes);
    t.write(Kind::History, "old");
    t.pass(0.5);
    assert!(t.says(Kind::History, "1 results"));
    t.click_on(Hit::Bar(0)); // the total starts with the import
    assert_eq!(t.cfg("stats_period"), "y2024");
}

#[test]
fn a_file_without_music_says_so() {
    let (mut t, file) = importing(tempfile::tempdir().unwrap(), "[]");
    answer(&mut t, Answer::Files(vec![file]));
    t.wait("the import", |t| t.w().asked.len() == 2);
    assert!(told(&t, Sign::Warning, &format!("{}\n\n{}", en("imp_none"), en("imp_hint"))));
    assert_ne!(t.cfg("list_tab"), "stats");
}

#[test]
fn a_failed_import_changes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (earlier, zip) = (dir.path().join("stats_import.json"), dir.path().join("x.zip"));
    let good = dir.path().join("good.json");
    std::fs::write(&good, EXPORT).unwrap();
    coverglow::import::import_spotify_history(std::slice::from_ref(&good), &earlier).unwrap();
    let before = std::fs::read(&earlier).unwrap();
    std::fs::write(&zip, "no zip").unwrap();
    let (mut t, broken) = importing(dir, "[{");
    // held by another program
    let _held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&good).unwrap();
    for (i, file) in [zip, broken, good].into_iter().enumerate() {
        if i > 0 {
            choose_import(&mut t);
        }
        answer(&mut t, Answer::Files(vec![file]));
        t.wait("the import", |t| t.w().asked.len() == 2 * i + 2);
        assert!(told(&t, Sign::Error, "Import failed: "), "{:?}", t.w().asked);
        answer(&mut t, Answer::Yes);
        t.pass(0.5);
    }
    assert_eq!(std::fs::read(&earlier).unwrap(), before);
    assert_ne!(t.cfg("list_tab"), "stats");
}

#[test]
fn cancelling_does_nothing() {
    let (mut t, _) = importing(tempfile::tempdir().unwrap(), EXPORT);
    answer(&mut t, Answer::Files(vec![]));
    t.pass(1.0);
    assert_eq!(t.w().asked.len(), 1);
    choose_import(&mut t); // and it can be tried again
    assert_eq!(t.w().asked.len(), 2);
}

#[test]
fn imported_data_can_be_deleted() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (saved, export) = (dir.path().join("stats_import.json"), dir.path().join("e.json"));
    std::fs::write(&export, EXPORT).unwrap();
    coverglow::import::import_spotify_history(&[export], &saved).unwrap();
    let mut t = start_in(dir, json!({"show_queue": true, "list_tab": "stats", "stats_period": "all"}), TrackState::default());
    t.pass(1.0);
    let delete = |t: &mut Test, said: Answer| {
        t.open_menu();
        t.choose(&en("mn_account"));
        t.choose(&en("m_impdel"));
        assert_eq!(t.w().asked.last(), Some(&Ask::YesNo { title: en("imp_title"), text: en("imp_del_q") }));
        answer(t, said);
        t.pass(0.5);
    };
    delete(&mut t, Answer::No);
    assert!(saved.exists());
    // it can't be deleted: a message, and the numbers stay
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&saved).unwrap();
    delete(&mut t, Answer::Yes);
    assert!(matches!(t.w().asked.last(), Some(Ask::Tell { sign: Sign::Error, .. })));
    answer(&mut t, Answer::Yes);
    t.pass(0.5);
    drop(held);
    let full = t.w().full;
    delete(&mut t, Answer::Yes);
    assert!(!saved.exists() && t.w().full > full);
    // the menu no longer offers it
    t.open_menu();
    t.choose(&en("mn_account"));
    assert!(t.app.menu_row(&en("m_impdel")).is_none());
}

/// Search for this in the song search, with Enter.
fn search_for(t: &mut Test, text: &str) {
    t.write(Kind::Search, text);
    t.dialog_event(Kind::Search, Event::FieldFocus(true));
    t.dialog_event(Kind::Search, Event::Key(Key::Enter));
}

#[test]
fn enter_searches() {
    let (mut t, net) = online(json!({}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    t.choose("Search");
    assert!(!t.menu_open() && t.w().dialogs[&Kind::Search].in_field);
    search_for(&mut t, "  "); // empty_text_does_not_search
    assert_eq!(net.count("/search?"), 0);
    let small = t.w().dialogs[&Kind::Search].size;
    search_for(&mut t, " found ");
    assert!(t.says(Kind::Search, &en("loading")));
    t.wait("the songs", |t| t.says(Kind::Search, "Found 2"));
    assert_eq!((net.count("/search?q=found&type=track&limit=8"), net.count("/search?")), (1, 1));
    assert!(!t.says(Kind::Search, &en("loading")));
    let high = t.w().dialogs[&Kind::Search].size;
    assert!(high.1 > small.1 + 80, "{small:?} {high:?}"); // results_make_the_window_higher
    search_for(&mut t, "none");
    t.wait("no songs", |t| t.says(Kind::Search, &en("s_none")));
    assert!(t.w().dialogs[&Kind::Search].size.1 <= small.1);
    // errors_are_shown
    search_for(&mut t, "broken");
    t.wait("the error", |t| t.says(Kind::Search, "(502)"));
    search_for(&mut t, "gone");
    t.wait("the error", |t| t.says(Kind::Search, "(?)"));
}

#[test]
fn the_newest_search_wins() {
    let (mut t, _) = online(json!({}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Search)); // the_search_shortcut_opens_the_window
    search_for(&mut t, "slow");
    search_for(&mut t, "fast");
    t.wait("the songs", |t| t.says(Kind::Search, "Found 1"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    t.pass(1.0);
    assert!(t.says(Kind::Search, "Found 1") && !t.says(Kind::Search, "Slow"));
    // a_late_answer_to_a_closed_window_is_dropped
    search_for(&mut t, "slow");
    t.dialog_event(Kind::Search, Event::Close);
    t.event(Event::Shortcut(Shortcut::Search));
    std::thread::sleep(std::time::Duration::from_millis(500));
    t.pass(1.0);
    assert!(t.is_open(Kind::Search) && !t.says(Kind::Search, "Slow"));
}

#[test]
fn without_an_account_it_offers_to_connect() {
    let mut t = start(json!({}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Search));
    assert!(t.says(Kind::Search, &en("s_need")));
    search_for(&mut t, "found");
    assert!(!t.says(Kind::Search, &en("loading")));
    t.press(Kind::Search, &en("connect_btn"));
    assert!(!t.is_open(Kind::Search) && t.is_open(Kind::Connect));
}

#[test]
fn an_open_search_works_after_connecting_elsewhere() {
    let (mut t, _) = online(json!({"client_id": ""}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Search));
    assert!(t.says(Kind::Search, &en("s_need")));
    t.app.config().set("client_id", json!("c"));
    search_for(&mut t, "found");
    t.wait("the songs", |t| t.says(Kind::Search, "Found 1"));
    assert!(!t.says(Kind::Search, &en("connect_btn")));
}

#[test]
fn without_permission_it_offers_to_reconnect() {
    let (mut t, net) = online(json!({"scopes": "user-read-playback-state"}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Search));
    search_for(&mut t, "found");
    t.wait("the songs", |t| t.says(Kind::Search, "Found 1"));
    t.press(Kind::Search, "＋ Add to queue");
    assert!(t.says(Kind::Search, &en("need_scope")) && t.w().opened.is_empty());
    t.press(Kind::Search, "▶ Play");
    assert_eq!(t.w().opened, [Some("spotify:track:Found 1".to_string())]);
    t.pass(1.0);
    assert_eq!(net.count("/me/player/play") + net.count("queue?uri"), 0);
    t.press(Kind::Search, &en("connect_btn"));
    assert!(t.says(Kind::Connect, &en("dlg_reauth")));
}

#[test]
fn without_premium_spotify_opens_the_song() {
    let (mut t, net) = online(json!({}), song("S", true));
    t.pass(1.0);
    t.event(Event::Shortcut(Shortcut::Search));
    search_for(&mut t, "found");
    t.wait("the songs", |t| t.says(Kind::Search, "Found 1"));
    t.press(Kind::Search, "▶ Play"); // the made-up Spotify answers 404
    t.wait("the refusal", |t| t.says(Kind::Search, &en("s_premium")));
    assert_eq!(t.w().opened, [Some("spotify:track:Found 1".to_string())]);
    assert_eq!(net.seen.lock().unwrap().iter().find(|r| r.1.ends_with("/me/player/play")).unwrap().2, r#"{"uris":["spotify:track:Found 1"]}"#);
    // queueing_says_so
    t.press(Kind::Search, "＋ Add to queue");
    t.wait("the news", |t| t.says(Kind::Search, &en("s_queued")));
    assert_eq!(net.count("queue?uri=spotify%3Atrack%3AFound+1"), 1);
}

/// Logged in, with the list switched on.
fn online(settings: Value, st: TrackState) -> (Test, Arc<FakeHttp>) {
    online_with(spotify, settings, st)
}

fn online_with(answer: impl Fn(&Request) -> http::Answer + Send + Sync + 'static, settings: Value, st: TrackState) -> (Test, Arc<FakeHttp>) {
    let dir = tempfile::tempdir().unwrap();
    http::logged_in(dir.path()).save();
    let net = FakeHttp::new(answer);
    let mut all = json!({"show_queue": true});
    all.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    (start_online(dir, all, st, net.clone()), net)
}

fn write_history(dir: &TempDir, songs: usize) {
    let list: Vec<_> = (0..songs).map(|i| json!({"title": format!("Old {i}"), "artist": "B", "t": 0})).collect();
    std::fs::write(dir.path().join("history.json"), json!(list).to_string()).unwrap();
}

#[test]
fn tabs_switch_with_a_transition() {
    let mut t = start(json!({"show_queue": true, "queue_collapsed": true}), song("S", false));
    t.pass(1.0);
    assert_eq!(t.w().rows, with_body(0));
    let full = t.w().full;
    t.click_on(Hit::Tab(Tab::Stats));
    t.pass(0.5);
    let frames = t.w().full - full;
    assert!((18..=23).contains(&frames), "{frames}"); // 0.3 s
    assert_eq!((t.cfg("list_tab"), t.cfg("queue_collapsed")), (json!("stats"), json!(false)));
    assert_eq!(t.w().rows, with_body(286));
    assert_eq!(read_json(&t.dir.path().join("config.json")).unwrap()["list_tab"], "stats");
    t.click_on(Hit::Collapse);
    t.pass(0.5);
    assert_eq!((t.w().rows, t.cfg("queue_collapsed")), (with_body(0), json!(true)));
    // not logged in: the button is offered
    t.click_on(Hit::Tab(Tab::Queue));
    t.pass(0.5);
    assert_eq!(t.w().rows, with_body(86));
    assert!(t.app.place_of(Hit::Connect).is_some());
}

#[test]
fn the_list_grows_upward_at_the_bottom() {
    let mut t = start(json!({"show_queue": true, "queue_collapsed": true, "x": 300, "y": 740}), song("S", false));
    t.pass(1.0);
    t.click_on(Hit::Tab(Tab::Stats));
    t.pass(0.5);
    assert_eq!(t.w().at, (300, 740 - 286));
    t.click_on(Hit::Collapse);
    t.pass(0.5);
    assert_eq!((t.w().at, t.cfg("y")), ((300, 740), json!(740)));
}

#[test]
fn the_wheel_scrolls_history_and_playlists() {
    let dir = tempfile::tempdir().unwrap();
    write_history(&dir, 5);
    let mut t = start_in(dir, json!({"show_queue": true, "list_tab": "recent", "queue_rows": 3}), TrackState::default());
    t.pass(1.0);
    assert_eq!(t.w().rows, rows_body(3));
    let wheel = |t: &mut Test, y, up| t.event(Event::Wheel { x: 100, y, up, ctrl: false });
    let top_row = |t: &mut Test| {
        t.click_on(Hit::Row(0));
        t.w().opened.last().unwrap().clone().unwrap()
    };
    assert_eq!(top_row(&mut t), "spotify:search:Old%200%20B");
    for _ in 0..4 {
        wheel(&mut t, 400, false);
    }
    assert_eq!(top_row(&mut t), "spotify:search:Old%202%20B"); // the last three
    let full = t.w().full;
    wheel(&mut t, 400, false);
    assert_eq!(t.w().full, full);
    wheel(&mut t, 400, true);
    assert_eq!(top_row(&mut t), "spotify:search:Old%201%20B");
    assert_eq!(t.w().volume, Some(0.5));
    wheel(&mut t, 80, true); // over the cover it still changes the volume
    assert_eq!(t.w().volume, Some(0.55));
    // another tab begins at the top again
    t.click_on(Hit::Tab(Tab::Stats));
    t.click_on(Hit::Tab(Tab::Recent));
    assert_eq!(top_row(&mut t), "spotify:search:Old%200%20B");

    let (mut t, _) = online(json!({"list_tab": "lists"}), song("S", true));
    t.wait("the playlists", |t| t.w().rows == rows_body(3));
    wheel(&mut t, 400, false);
    t.click_on(Hit::Row(1));
    t.wait("a refused playlist opens in Spotify", |t| !t.w().opened.is_empty()); // 404: no device
    assert_eq!(t.w().opened, [Some("spotify:playlist:2".into())]);
}

#[test]
fn a_picked_song_shows_at_once() {
    let (mut t, net) = online(json!({"react": false}), song("S", true));
    t.wait("the queue", |t| t.w().rows == rows_body(3));
    t.wait("its covers", |_| net.count("scdn.co/red") == 1);
    t.pass(1.0);
    let asked = net.count("/me/player/queue");
    t.click_on(Hit::Row(1));
    assert_eq!(t.w().commands, [Command::Skip(2)]);
    t.pass(0.4);
    assert_eq!(t.w().rows, rows_body(1)); // A and B left the list
    assert_eq!(t.app.shown(), ("B".into(), "Artist".into()));
    // the song in between counts as nothing
    t.set().under_mouse = None;
    t.set().st = song("A", true);
    t.pass(0.4);
    assert_eq!(t.app.shown().0, "B");
    assert!(t.w().toast.is_none());
    http::until("the new queue", || net.count("/me/player/queue") > asked); // the app's clock stands still
    t.set().st = song("B", true);
    t.pass(1.0);
    assert_eq!(t.app.shown().0, "B");
    assert!(t.w().toast.is_some());
    let history = read_json(&t.dir.path().join("history.json")).unwrap();
    let titles: Vec<_> = history.as_array().unwrap().iter().map(|s| s["title"].clone()).collect();
    assert_eq!(titles, ["B", "S"]);
}

#[test]
fn a_pick_that_fails_goes_back() {
    let (mut t, _) = online(json!({}), song("S", true));
    t.wait("the queue", |t| t.w().rows == rows_body(3));
    t.click_on(Hit::Row(0));
    t.pass(3.3);
    assert_eq!(t.app.shown().0, "A");
    t.pass(0.4);
    assert_eq!(t.app.shown().0, "S");
}

#[test]
fn a_row_of_the_saved_queue_does_not_skip() {
    let dir = tempfile::tempdir().unwrap();
    http::logged_in(dir.path()).save();
    std::fs::create_dir(dir.path().join("cache")).unwrap();
    let saved = json!([{"id": "1", "name": "Old", "sub": "A", "url": null, "dur": 10.0}]);
    std::fs::write(dir.path().join("cache/queue.json"), saved.to_string()).unwrap();
    let mut t = start_online(dir, json!({"show_queue": true}), song("S", true), no_internet());
    t.pass(0.5);
    assert_eq!(t.w().rows, with_body(56 + 10 + 16)); // and it says that it is the saved one
    t.click_on(Hit::Row(0));
    t.pass(0.5);
    assert!(t.w().commands.is_empty());
    assert_eq!(t.app.shown().0, "S");
}

#[test]
fn a_playlist_without_permission_opens_in_spotify() {
    let (mut t, net) = online(json!({"list_tab": "lists", "scopes": "playlist-read-private"}), song("S", true));
    t.wait("the playlists", |t| t.w().rows == rows_body(3));
    t.click_on(Hit::Row(0));
    assert_eq!(t.w().opened, [Some("spotify:playlist:0".into())]);
    assert_eq!(net.count("/me/player/play"), 0);
}

#[test]
fn a_lyrics_line_seeks() {
    let (mut t, net) = online(json!({"list_tab": "lyrics"}), song("S", false)); // at 50 s
    t.wait("the lyrics", |t| t.app.place_of(Hit::Line(2)).is_some());
    t.click_on(Hit::Line(3));
    assert_eq!(t.w().commands, [Command::Seek(52.0)]);
    t.pass(3.0);
    // lyrics_timing_is_per_song
    t.click_on(Hit::Later);
    t.click_on(Hit::Later);
    assert_eq!(t.cfg("lyrics_off"), json!({"S\tNova Harbor": 0.5}));
    t.click_on(Hit::Line(3));
    assert_eq!(t.w().commands.last(), Some(&Command::Seek(52.5)));
    t.set().st = song("Other", false);
    t.wait("the other lyrics", |_| net.count("track_name=Other") == 1);
    t.wait("and them on the screen", |t| t.app.place_of(Hit::Line(3)).is_some());
    t.click_on(Hit::Line(3));
    assert_eq!(t.w().commands.last(), Some(&Command::Seek(52.0)));
    t.set().st = song("S", false);
    t.pass(1.0);
    t.click_on(Hit::InTime);
    assert_eq!(t.cfg("lyrics_off"), json!({}));
}

#[test]
fn opening_a_bar_and_going_up() {
    let dir = tempfile::tempdir().unwrap();
    let day = json!({"sec": 100.0, "plays": 1, "artists": {"A": 100.0}, "tracks": {"T\tA": 100.0}});
    let year = chrono::Datelike::year(&chrono::Local::now()) - 1;
    let stats = json!({"days": {format!("{year}-03-05"): day}});
    serde_json::from_value::<StatsFile>(stats.clone()).unwrap();
    std::fs::write(dir.path().join("stats.json"), stats.to_string()).unwrap();
    let mut t = start_in(dir, json!({"show_queue": true, "list_tab": "stats"}), song("S", false));
    t.pass(1.0);
    let period = |t: &Test| t.cfg("stats_period");
    t.click_on(Hit::Period(Period::All));
    assert_eq!(period(&t), "all");
    t.click_on(Hit::Bar(0));
    assert_eq!(period(&t), format!("y{year}"));
    t.click_on(Hit::Bar(2));
    assert_eq!(period(&t), format!("m{year}-03"));
    t.click_on(Hit::TopRow(0));
    t.click_on(Hit::Top(Top::Tracks));
    t.click_on(Hit::TopRow(0));
    let opened = ["spotify:search:A", "spotify:search:T%20A"].map(|u| Some(u.to_string()));
    assert_eq!(t.w().opened, opened);
    t.click_on(Hit::PeriodUp);
    assert_eq!(period(&t), format!("y{year}"));
    t.click_on(Hit::PeriodUp);
    assert_eq!(period(&t), "all");
}

/// The Stats tab with an opened year, and that year.
fn opened_year() -> (Test, i32) {
    let dir = tempfile::tempdir().unwrap();
    let year = chrono::Datelike::year(&chrono::Local::now()) - 1;
    let day = json!({"sec": 100.0, "plays": 1, "artists": {"A": 100.0}, "tracks": {"T\tA": 100.0}});
    let stats = json!({"days": {format!("{year}-03-05"): day}});
    std::fs::write(dir.path().join("stats.json"), stats.to_string()).unwrap();
    let cfg = json!({"show_queue": true, "list_tab": "stats", "stats_period": format!("y{year}")});
    let mut t = start_in(dir, cfg, song("S", false));
    t.pass(1.0);
    (t, year)
}

#[test]
fn the_yearly_box_opens_the_recap() {
    let (mut t, year) = opened_year();
    t.click_on(Hit::Recap);
    assert_eq!(t.w().dialogs[&Kind::Recap].title, format!("{year} Recap"));
    let first = t.w().dialogs[&Kind::Recap].size;
    assert!(first.1 > 720 && first.1 < 850, "{first:?}");
    t.click_on(Hit::Recap);
    assert_eq!(t.w().raised, 1);
    t.dialog_event(Kind::Recap, Event::Key(Key::Escape));
    assert!(!t.is_open(Kind::Recap));
}

#[test]
fn copying_says_so_only_if_it_worked() {
    for fails in [true, false] {
        let (mut t, _) = opened_year();
        t.set().copying_fails = fails;
        t.click_on(Hit::Recap);
        t.press(Kind::Recap, &en("wr_copy"));
        assert_eq!(t.says(Kind::Recap, &en("wr_copied")), !fails);
        assert_eq!(t.w().copied.len(), 1);
    }
}

#[test]
fn the_saved_recap_is_named() {
    let (mut t, year) = opened_year();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("şarkı.png");
    t.click_on(Hit::Recap);
    t.press(Kind::Recap, &en("wr_save"));
    t.press(Kind::Recap, &en("wr_save")); // one question at a time
    assert_eq!(t.w().asked, [Ask::SaveFile { name: format!("spotify-{year}.png") }]);
    assert_eq!(t.w().question_raised, 1); // the click shows which one is waiting
    t.set().answer = Some(Answer::Files(vec![])); // cancelled
    t.pass(1.0);
    assert!(!t.says(Kind::Recap, "✓"));
    t.press(Kind::Recap, &en("wr_save"));
    t.set().answer = Some(Answer::Files(vec![path.clone()]));
    t.pass(1.0);
    assert!(t.says(Kind::Recap, "✓ şarkı.png"));
    assert_eq!(coverglow::picture::decode_file(&path).unwrap().w, 840);
}

#[test]
fn the_recap_fits_on_a_small_screen() {
    let (mut t, _) = opened_year();
    t.set().monitors[0].work = Rect { left: 0, top: 0, right: 1366, bottom: 728 };
    t.click_on(Hit::Recap);
    let (_, high) = t.w().dialogs[&Kind::Recap].size;
    assert!((600..=728 - 39).contains(&high), "{high}, and the title bar on top"); // 31 and the edges
}

#[test]
fn the_history_search_fits_on_a_low_screen() {
    for ui in ["material", "shadcn", "neu"] {
        let mut t = start(json!({"ui": ui}), TrackState::default());
        t.set().monitors[0].work = Rect { left: 0, top: 0, right: 1366, bottom: 600 };
        t.open_menu();
        t.choose("Search history…");
        let (_, high) = t.w().dialogs[&Kind::History].size;
        assert!((450..=600 - 39).contains(&high), "{ui}: {high}, and the title bar on top"); // 31 and the edges
    }
}

#[test]
fn a_failed_recap_save_says_so() {
    let (mut t, _) = opened_year();
    let dir = tempfile::tempdir().unwrap();
    t.click_on(Hit::Recap);
    t.press(Kind::Recap, &en("wr_save"));
    t.set().answer = Some(Answer::Files(vec![dir.path().join("no folder/x.png")]));
    t.pass(1.0);
    let status = t.dialog(Kind::Recap).texts().join(" ");
    assert!(status.contains("0x80070003") && !status.contains('✓'), "{status}");
    // the window was closed while the user looked for a place
    t.press(Kind::Recap, &en("wr_save"));
    t.dialog_event(Kind::Recap, Event::Close);
    t.set().answer = Some(Answer::Files(vec![dir.path().join("late.png")]));
    t.pass(1.0);
    assert!(!dir.path().join("late.png").exists());
}

#[test]
fn the_queue_is_refreshed_when_it_comes_into_view() {
    let (mut t, net) = online(json!({"list_tab": "stats"}), song("S", false));
    t.wait("the first queue", |_| net.count("/me/player/queue") >= 1);
    let asked = net.count("/me/player/queue");
    t.click_on(Hit::Tab(Tab::Queue));
    t.wait("another one", |_| net.count("/me/player/queue") > asked);
}

#[test]
fn an_idle_list_is_not_redrawn() {
    for tab in ["queue", "recent", "lists", "lyrics", "stats"] {
        let dir = tempfile::tempdir().unwrap();
        write_history(&dir, 5);
        let mut t = start_in(dir, json!({"show_queue": true, "list_tab": tab}), song("S", false));
        t.pass(2.0);
        std::thread::sleep(std::time::Duration::from_millis(50)); // the lyrics' answer
        t.pass(2.0);
        let (full, parts) = (t.w().full, t.w().parts);
        t.pass(10.0);
        assert_eq!((t.w().full, t.w().parts), (full, parts), "{tab}");
    }
}

#[test]
fn a_new_song_enters_the_history_once() {
    let mut t = start(json!({}), song("S", true));
    t.pass(2.0);
    t.set().st = song("T", true);
    t.pass(2.0);
    t.set().st = song("T", true); // its cover came
    t.pass(2.0);
    let history = read_json(&t.dir.path().join("history.json")).unwrap();
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(history[0]["title"], "T");
}

// ---- the account

fn en(key: &str) -> String {
    coverglow::lang::t_in(coverglow::lang::Lang::En, key, &[])
}

/// The addresses asked for with this method (and what was sent).
fn asked(net: &FakeHttp, method: Method, part: &str) -> Vec<String> {
    let seen = net.seen.lock().unwrap();
    seen.iter().filter(|(m, url, _)| *m == method && url.contains(part)).map(|(_, url, body)| format!("{url}{body}")).collect()
}

const GAME: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

#[test]
fn connecting_opens_the_browser_and_tells_how_it_went() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let settings = json!({"client_id": "0123456789abcdef", "show_queue": true});
    let net = FakeHttp::new(|r| match http::is_token(r) {
        true => http::ok(json!({"access_token": "a", "refresh_token": "rt", "scope": coverglow::web::SCOPES})),
        false => spotify(r),
    });
    let mut t = start_online(tempfile::tempdir().unwrap(), settings, song("S", true), net);
    t.app.login = Settings { port, patience: std::time::Duration::from_secs(20) };
    t.pass(1.0);
    t.click_on(Hit::Connect);
    assert_eq!(t.w().dialogs[&Kind::Connect].title, en("dlg_title"));
    assert_eq!(t.w().dialogs[&Kind::Connect].field.as_deref(), Some("0123456789abcdef")); // the_client_id_is_filled_in
    assert!(!t.says(Kind::Connect, &en("dlg_reauth")));
    t.press(Kind::Connect, &en("dlg_connect"));
    assert!(t.says(Kind::Connect, &en("auth_wait")));
    t.wait("the page", |t| t.w().browser.len() == 1);
    let state = t.w().browser[0].split("state=").nth(1).unwrap().split('&').next().unwrap().to_string();
    let visit = |path: String| Net::new().send(&Request::get(format!("http://127.0.0.1:{port}{path}"))).unwrap();
    visit(format!("/callback?error=access_denied&state={state}"));
    t.wait("the refusal", |t| t.says(Kind::Connect, &en("auth_denied")));
    t.dialog_event(Kind::Connect, Event::Key(Key::Escape));
    assert!(!t.is_open(Kind::Connect));

    // once more, from the menu
    t.open_menu();
    t.choose(&en("mn_account"));
    t.choose(&en("m_connect"));
    assert!(!t.menu_open());
    t.dialog_event(Kind::Connect, Event::FieldFocus(true));
    t.dialog_event(Kind::Connect, Event::Key(Key::Enter)); // enter_connects
    t.wait("the page again", |t| t.w().browser.len() == 2);
    let state = t.w().browser[1].split("state=").nth(1).unwrap().split('&').next().unwrap().to_string();
    visit(format!("/callback?code=c&state={state}"));
    t.wait("the good end", |t| t.says(Kind::Connect, &en("dlg_ok")));
    t.pass(0.7);
    assert!(t.is_open(Kind::Connect));
    t.pass(0.3);
    assert!(!t.is_open(Kind::Connect));
    t.wait("the queue", |t| t.app.place_of(Hit::Row(0)).is_some());
    t.open_menu();
    t.choose(&en("mn_account"));
    t.choose(&en("m_disconnect"));
    assert!(t.menu_open() && t.app.menu_row(&en("m_connect")).is_some());
    assert_eq!(t.cfg("refresh_token"), Value::Null);
}

#[test]
fn a_short_client_id_is_refused() {
    let mut t = start(json!({"show_queue": true}), song("S", true));
    t.app.login = Settings { port: 0, ..Settings::default() };
    t.pass(1.0);
    t.click_on(Hit::Connect);
    for text in ["", "  0123456789abcde  "] {
        t.write(Kind::Connect, text);
        t.press(Kind::Connect, &en("dlg_connect"));
        assert!(t.says(Kind::Connect, &en("dlg_invalid")));
    }
    t.pass(1.0);
    assert!(t.w().browser.is_empty());
    t.write(Kind::Connect, " 0123456789abcdef\n");
    t.press(Kind::Connect, &en("dlg_connect"));
    assert!(t.says(Kind::Connect, &en("auth_wait")) && !t.says(Kind::Connect, &en("dlg_invalid")));
    // closing_it_does_not_stop_the_login
    t.press(Kind::Connect, &en("dlg_close"));
    assert!(!t.is_open(Kind::Connect));
    t.wait("the page", |t| t.w().browser.len() == 1);
    assert!(t.w().browser[0].contains("client_id=0123456789abcdef&"));
}

#[test]
fn the_redirect_address_is_copied() {
    for fails in [false, true] {
        let mut t = start(json!({"show_queue": true}), song("S", true));
        t.set().copying_fails = fails;
        t.pass(1.0);
        t.click_on(Hit::Connect);
        t.press(Kind::Connect, &en("dlg_copy"));
        assert_eq!(t.w().copied, [coverglow::web::REDIRECT_URI]);
        assert_eq!(t.says(Kind::Connect, &en("dlg_copied")), !fails);
        t.press(Kind::Connect, &en("dlg_dev"));
        assert_eq!(t.w().browser, ["https://developer.spotify.com/dashboard"]);
    }
}

#[test]
fn two_kinds_of_windows_are_open_together() {
    let mut t = start(json!({"show_queue": true}), song("S", true));
    t.pass(1.0);
    for _ in 0..2 {
        t.click_on(Hit::Connect);
    }
    t.open_menu();
    t.choose("Alarm");
    t.choose("Set time…  (08:00)");
    assert!(t.is_open(Kind::Connect) && t.is_open(Kind::Alarm) && t.w().raised == 1);
    // the keyboard goes from the field to the buttons
    t.dialog_event(Kind::Connect, Event::FieldFocus(true));
    t.dialog_event(Kind::Connect, Event::Key(Key::Tab { back: false }));
    assert!(!t.w().dialogs[&Kind::Connect].in_field);
    t.dialog_event(Kind::Connect, Event::Key(Key::Tab { back: true }));
    assert!(t.w().dialogs[&Kind::Connect].in_field);
    t.dialog_event(Kind::Connect, Event::Close);
    assert!(!t.is_open(Kind::Connect) && t.is_open(Kind::Alarm));
    let now = t.now;
    t.app.quit(now);
    assert!(t.w().dialogs.is_empty());
}

#[test]
fn the_heart_likes_and_unlikes() {
    let (mut t, net) = online(json!({}), song("S", true)); // liked, says Spotify
    t.wait("the like state", |t| t.app.liked());
    t.pass(1.0);
    let full = t.w().full;
    t.click_on(Hit::Like);
    assert!(!t.app.liked() && t.w().full > full); // at once
    t.wait("the request", |_| asked(&net, Method::Delete, "/me/library").len() == 1);
    t.click_on(Hit::Like);
    assert!(t.app.liked());
    t.wait("the second request", |_| asked(&net, Method::Put, "/me/library").len() == 1);
    assert!(asked(&net, Method::Put, "/me/library")[0].ends_with("spotify%3Atrack%3As"));
}

#[test]
fn the_like_shortcut_shows_a_heart() {
    let (mut t, net) = online(json!({"osd": false}), song("S", true));
    t.wait("the like state", |t| t.app.liked());
    t.event(Event::Shortcut(Shortcut::Like));
    assert_eq!(t.app.last_message(), format!("{} · S", en("osd_unliked")));
    t.set().fullscreen = Some(GAME);
    t.event(Event::Shortcut(Shortcut::Like));
    assert_eq!(t.app.last_message(), format!("{} · S", en("osd_liked")));
    t.pass(0.5);
    assert!(t.toast().0 && t.w().toast.as_ref().unwrap().through);
    // Spotify doesn't tell yet that this song is playing
    t.set().st = song("New", true);
    t.pass(1.0);
    let before = net.count("/me/player/queue");
    t.event(Event::Shortcut(Shortcut::Like));
    assert_eq!(t.app.last_message(), en("like_wait"));
    t.wait("the question", |_| net.count("/me/player/queue") > before);
}

#[test]
fn liking_without_permission_connects_again() {
    let settings = json!({"client_id": "0123456789abcdef", "scopes": "user-read-currently-playing"});
    let (mut t, net) = online(settings, song("S", true));
    t.app.login = Settings { port: 0, ..Settings::default() };
    t.pass(1.0);
    for shortcut in [false, true] {
        if shortcut { t.event(Event::Shortcut(Shortcut::Like)) } else { t.click_on(Hit::Like) }
        assert!(t.says(Kind::Connect, &en("dlg_reauth"))); // reconnecting_says_why
        t.press(Kind::Connect, &en("dlg_connect"));
        t.wait("the page", |t| t.w().browser.len() == 1 + shortcut as usize);
        t.press(Kind::Connect, &en("dlg_close"));
    }
    assert_eq!(net.count("/me/library"), 0);
}

#[test]
fn a_device_gets_the_music() {
    let (mut t, net) = online(json!({}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    t.choose(&en("m_devices"));
    t.wait("the devices", |t| t.app.menu_row("TV").is_some());
    let drawn = t.w().menu.as_ref().unwrap().drawn;
    assert!(drawn >= 3, "the page, and again with the devices: {drawn}");
    assert_eq!(net.count("/me/player/devices"), 1); // devices_load_when_the_page_opens
    t.choose("TV");
    assert!(!t.menu_open());
    t.wait("the request", |_| !asked(&net, Method::Put, "/me/player").is_empty());
    let sent = &asked(&net, Method::Put, "/me/player")[0];
    assert!(sent.contains(r#""device_ids":["tv"]"#) && sent.contains(r#""play":true"#), "{sent}");
}

#[test]
fn a_device_that_does_not_take_over_says_so() {
    let refuse = |r: &Request| if r.method == Method::Put { http::status(404) } else { spotify(r) };
    let (mut t, _) = online_with(refuse, json!({}), song("S", true));
    t.pass(1.0);
    t.open_menu();
    t.choose(&en("m_devices"));
    t.wait("the devices", |t| t.app.menu_row("TV").is_some());
    t.choose("TV");
    t.wait("the message", |t| t.app.last_message() == "Couldn't switch devices");
}

#[test]
fn a_device_without_permission_connects_again() {
    let settings = json!({"client_id": "0123456789abcdef", "scopes": "user-read-playback-state"});
    let (mut t, net) = online(settings, song("S", true));
    t.app.login = Settings { port: 0, ..Settings::default() };
    t.pass(1.0);
    t.open_menu();
    t.choose(&en("m_devices"));
    t.wait("the devices", |t| t.app.menu_row("TV").is_some());
    t.choose("TV");
    assert!(t.says(Kind::Connect, &en("dlg_reauth")));
    assert!(asked(&net, Method::Put, "/me/player").is_empty());
}

#[test]
fn the_artist_page_opens_directly_when_linked() {
    let (mut t, _) = online(json!({}), song("S", true));
    t.wait("the like state", |t| t.app.liked()); // then it also knows the song
    t.click_on(Hit::Artist);
    t.click_on(Hit::Album);
    t.set().st = song("Other", true); // Spotify still tells about the old song
    t.pass(1.0);
    t.click_on(Hit::Artist);
    let want = ["spotify:artist:1", "spotify:album:1", "spotify:search:Nova%20Harbor"];
    assert_eq!(t.w().opened, want.map(|u| Some(u.to_string())));
}

/// A song was heard a year ago today.
fn with_memory(playing: bool) -> Test {
    let dir = tempfile::tempdir().unwrap();
    let today = chrono::Local::now().date_naive();
    let day = chrono::Datelike::with_year(&today, chrono::Datelike::year(&today) - 1).unwrap_or(today - chrono::Days::new(366));
    let heard = json!({"sec": 100.0, "plays": 1, "artists": {"A": 100.0}, "tracks": {"T\tA": 100.0}});
    std::fs::write(dir.path().join("stats.json"), json!({"days": {day.to_string(): heard}}).to_string()).unwrap();
    start_in(dir, json!({"wave": false}), song("S", playing)) // nothing moves: long waits are quick
}

#[test]
fn on_this_day_shows_once_a_day() {
    let title = en("lastyear").to_uppercase();
    let mut t = with_memory(false);
    t.pass(60.0);
    assert_eq!(t.app.last_message(), ""); // only while music plays
    let mut t = with_memory(true);
    t.pass(7.0);
    assert_eq!(t.app.last_message(), ""); // not right at the start
    t.pass(2.0);
    assert_eq!(t.app.last_message(), title);
    let today = chrono::Local::now().date_naive().to_string();
    assert_eq!(read_json(&t.dir.path().join("config.json")).unwrap()["memory_day"], today);
    let drawn = t.toast().1;
    t.pass(120.0);
    assert_eq!(t.toast(), (false, drawn));

    let mut t = with_memory(true);
    t.app.config().set("memory", json!(false));
    t.pass(60.0);
    assert_eq!(t.app.last_message(), "");

    // it waits for a good moment
    let mut t = with_memory(true);
    t.set().fullscreen = Some(GAME);
    t.pass(20.0);
    t.set().fullscreen = None;
    t.event(Event::Move { x: 372, y: 100, screen: (0, 0) });
    t.pass(40.0);
    assert_eq!(t.app.last_message(), "");
    t.event(Event::Leave);
    t.pass(40.0);
    assert_eq!(t.app.last_message(), title);
}

#[test]
fn a_click_on_it_searches_the_song() {
    let mut t = with_memory(true);
    t.pass(9.0);
    t.toast_event(100);
    assert_eq!(t.w().opened, [Some("spotify:search:T%20A".into())]);
    t.pass(2.0);
    // another message doesn't inherit it
    t.open_menu();
    t.choose("Share");
    t.choose("Copy link");
    t.toast_event(100);
    assert_eq!(t.w().opened.len(), 1);
}

#[test]
fn a_second_change_during_the_fade_keeps_the_bottom_edge() {
    let (mut t, net) = online(json!({"list_tab": "stats", "x": 300, "y": 5000}), song("S", false));
    t.pass(1.0);
    let bottom = |t: &Test| t.w().at.1 + t.w().rows as i32;
    let before = bottom(&t);
    t.click_on(Hit::Tab(Tab::Lists)); // "Loading", which is smaller
    t.pass(0.02);
    http::until("the playlists", || net.count("/me/playlists") == 1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    t.pass(1.0); // the rows came during the fade
    assert_eq!((t.w().rows, bottom(&t)), (rows_body(3), before));
    assert_eq!(t.cfg("y"), json!(t.w().at.1));
}

#[test]
fn settings_that_could_not_be_saved_are_saved_later() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut t = start(json!({}), song("S", false));
    t.app.config().save();
    let path = t.dir.path().join("config.json");
    let change = |t: &Test, value: i32| {
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        t.app.config().set("test", json!(value));
        t.app.config().save();
        drop(lock);
        assert_ne!(read_json(&path).unwrap()["test"], json!(value));
    };
    change(&t, 1);
    t.pass(6.0);
    assert_eq!(read_json(&path).unwrap()["test"], json!(1));
    change(&t, 2);
    t.app.quit(t.now);
    assert_eq!(read_json(&path).unwrap()["test"], json!(2));
}

// ---- updates

const LATEST: &str = "releases/latest";

/// A release of this version; its installer is the text "installer".
fn release(tag: &str) -> Value {
    let url = format!("{}{tag}/CoverglowSetup.exe", coverglow::update::UPDATE_PREFIX);
    let digest = "sha256:9c0d294c05fc1d88d698034609bb81c0c69196327594e4c69d2915c80fd9850c";
    json!({"tag_name": tag, "assets": [{"name": "CoverglowSetup.exe", "size": 9, "digest": digest, "browser_download_url": url}]})
}

/// The installed app; GitHub's answers can be changed.
fn installed(http: Arc<FakeHttp>) -> Test {
    let mut t = start_online(tempfile::tempdir().unwrap(), json!({}), song("S", true), http);
    t.set().installed = Some(r"C:\Apps\Coverglow".into());
    t.set().data = t.dir.path().into();
    t.app.update_folder = t.dir.path().join("update");
    t
}

const ROW: &str = "Update to v99.0.0";

#[test]
fn an_update_shows_in_the_menu() {
    let mut t = installed(FakeHttp::new(|_| http::ok(release("v99.0.0"))));
    t.open_menu();
    t.wait("the_open_menu_gets_the_row", |t| t.app.menu_row(ROW).is_some());
    let drawn = t.w().menu.as_ref().unwrap().drawn;
    let (update, close) = (t.app.menu_row(ROW).unwrap(), t.app.menu_row("Close").unwrap());
    assert!(update.1 < close.1);
    t.pass(1.0);
    assert_eq!(t.w().menu.as_ref().unwrap().drawn, drawn, "drawn once");
}

#[test]
fn it_looks_again_after_six_hours() {
    let tags = Arc::new(std::sync::Mutex::new(vec!["v1.0.0", "v99.0.0"]));
    let http = FakeHttp::new(move |_| http::ok(release(tags.lock().unwrap().pop().unwrap())));
    let mut t = installed(http.clone());
    t.open_menu();
    t.wait("the update", |t| t.app.menu_row(ROW).is_some());
    t.app.config().set("fps", json!(30));
    t.now += 6.0 * 3600.0 - 10.0;
    t.pass(1.0);
    assert_eq!(http.count(LATEST), 1);
    t.pass(10.0);
    t.wait("the second look", |_| http.count(LATEST) == 2);
    t.wait("an_update_that_was_withdrawn_goes_away", |t| t.app.menu_row(ROW).is_none());
}

#[test]
fn no_internet_no_message() {
    let http = no_internet();
    let mut t = installed(http.clone());
    t.wait("the look", |_| http.count(LATEST) > 0);
    t.pass(3.0);
    t.open_menu();
    assert!(t.app.menu_row(ROW).is_none() && t.app.last_message().is_empty());
    assert!(http.count(LATEST) <= 2, "one look, and once more after a dropped connection");
}

#[test]
fn a_failed_look_is_repeated_soon() {
    let http = no_internet();
    let mut t = installed(http.clone());
    t.wait("the look", |_| http.count(LATEST) >= 2); // it tries twice
    std::thread::sleep(std::time::Duration::from_millis(50));
    t.now += 500.0;
    t.pass(1.0);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(http.count(LATEST), 2);
    t.now += 200.0;
    t.wait("another look", |_| http.count(LATEST) >= 3);
}

#[test]
fn a_dev_build_never_looks() {
    let http = FakeHttp::new(|_| http::ok(release("v99.0.0")));
    let mut t = start_online(tempfile::tempdir().unwrap(), json!({}), song("S", true), http.clone());
    t.pass(5.0);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(http.count(LATEST), 0);
    // nor may it start with Windows
    t.open_menu();
    t.choose(&en("mn_widget"));
    assert_eq!(t.app.menu_row(&en("m_startup")), None); // greyed out
}

#[test]
fn start_with_windows_can_be_switched() {
    let mut t = installed(no_internet());
    t.open_menu();
    t.choose(&en("mn_widget"));
    for on in [true, false] {
        t.choose(&en("m_startup"));
        assert_eq!((t.w().startup, t.cfg("startup")), (on, json!(on)));
        assert_eq!(read_json(&t.dir.path().join("config.json")).unwrap()["startup"], on);
    }
}

/// GitHub with the release, and this download.
fn github(file: fn() -> http::Answer) -> Arc<FakeHttp> {
    FakeHttp::new(move |r| if r.url.contains(LATEST) { http::ok(release("v99.0.0")) } else { file() })
}

fn choose_update(t: &mut Test) {
    t.open_menu();
    t.wait("the update", |t| t.app.menu_row(ROW).is_some());
    t.choose(ROW);
    assert!(!t.menu_open());
}

#[test]
fn a_click_installs_the_update() {
    let http = github(|| Ok(b"installer".to_vec()));
    let mut t = installed(http.clone());
    t.pass(5.0); // some listening that isn't saved yet
    t.app.config().set("scale", json!(0.95)); // nor is this
    choose_update(&mut t);
    t.wait("the installer", |t| !t.w().installs.is_empty());
    assert_eq!(t.app.last_message(), en("upd_inst"));
    let file = t.dir.path().join("update").join("CoverglowSetup-v99.0.0.exe");
    let (args, config, stats) = t.w().installs[0].clone();
    assert_eq!(args[0], file.to_str().unwrap());
    assert_eq!(std::fs::read(&file).unwrap(), b"installer");
    for arg in ["/VERYSILENT", "/RELAUNCH=1", r"/DIR=C:\Apps\Coverglow", "/CURRENTUSER"] {
        assert!(args.iter().any(|a| a == arg), "{arg} in {args:?}");
    }
    // everything_is_saved_before_the_installer_starts: it ends the app by force
    assert_eq!(config["scale"], 0.95);
    assert!(stats.to_string().contains("Nova Harbor"), "{stats}");
    // a_second_click_does_nothing, until it is clear that it didn't start
    assert!(!t.app.quitting());
    choose_update(&mut t);
    t.now += 100.0;
    t.pass(1.0);
    assert_eq!((t.w().installs.len(), http.count("CoverglowSetup")), (1, 1));
    t.now += 30.0;
    t.pass(1.0);
    choose_update(&mut t);
    t.wait("the installer again", |t| t.w().installs.len() == 2);
}

/// Windows ends the program right after its question whether it may shut down.
#[test]
fn a_shutdown_keeps_the_stats() {
    for pane in [Pane::Widget, Pane::Toast] {
        let mut t = start(json!({}), song("S", true));
        t.pass(5.0);
        let file = t.dir.path().join("stats.json");
        assert!(!file.exists());
        t.app.event(pane, Event::SessionEnds, t.now);
        assert!(std::fs::read_to_string(&file).unwrap().contains("Nova Harbor"));
        assert!(!t.app.quitting()); // another program may still stop the shutdown
    }
}

#[test]
fn a_failed_download_says_so() {
    let http = github(|| Ok(b"something else".to_vec()));
    let mut t = installed(http.clone());
    choose_update(&mut t);
    t.wait("the message", |t| t.app.last_message() == en("upd_fail"));
    choose_update(&mut t); // the row works again at once
    t.wait("another download", |_| http.count("CoverglowSetup") == 2);
    assert!(t.w().installs.is_empty());
}

#[test]
fn a_refused_installer_changes_nothing() {
    let mut t = installed(github(|| Ok(b"installer".to_vec())));
    t.set().install_fails = true;
    choose_update(&mut t);
    t.wait("the message", |t| t.app.last_message() == en("upd_fail"));
    t.pass(5.0);
    assert!(!t.app.quitting());
    t.set().install_fails = false;
    choose_update(&mut t);
    t.wait("the installer", |t| t.w().installs.len() == 2);
}
