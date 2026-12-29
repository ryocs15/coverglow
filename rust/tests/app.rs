mod common;

use coverglow::app::{App, Desktop, MenuChoice};
use coverglow::config::Config;
use coverglow::draw::image::{Rgb, Rgba};
use coverglow::media::Command;
use coverglow::paths::AppPaths;
use coverglow::player::TrackState;
use coverglow::store::read_json;
use coverglow::win::desktop::{Monitor, Rect};
use coverglow::win::window::Event;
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
    mouse_away: bool,
    broken: bool,
    choice: Option<MenuChoice>,
    monitors: Vec<Monitor>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

impl Desktop for Fake {
    fn show(&mut self, _: &Rgba, rows: usize, _: Option<(i32, i32)>) {
        let mut w = self.0.borrow_mut();
        (w.full, w.rows) = (w.full + 1, rows);
    }
    fn show_part(&mut self, _: &Rgba, _: i32, _: i32) {
        self.0.borrow_mut().parts += 1;
    }
    fn alpha(&self) -> u8 {
        self.0.borrow().alpha
    }
    fn set_alpha(&mut self, alpha: u8) {
        self.0.borrow_mut().alpha = alpha;
    }
    fn position(&self) -> (i32, i32) {
        self.0.borrow().at
    }
    fn move_to(&mut self, x: i32, y: i32) {
        let mut w = self.0.borrow_mut();
        w.at = (x, y);
        w.moves.push((x, y));
    }
    fn set_cursor(&mut self, hand: bool) {
        self.0.borrow_mut().hand = hand;
    }
    fn pin(&mut self, _: bool) {}
    fn keep_bottom(&mut self) {}
    fn monitors(&self) -> Vec<Monitor> {
        self.0.borrow().monitors.clone()
    }
    fn mouse_on_app(&self) -> bool {
        !self.0.borrow().mouse_away
    }
    fn covered(&self, _: Rect) -> bool {
        self.0.borrow().covered
    }
    fn menu(&mut self, _: (i32, i32), _: &Config) -> Option<MenuChoice> {
        self.0.borrow_mut().choice.take()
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
    fn peak(&mut self, _: f64, _: &[&str]) -> f64 {
        self.0.borrow().peak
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
        World { st, alpha: 255, volume: Some(0.5), monitors: vec![Monitor { full, work: full }], ..World::default() };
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
        self.app.event(e, self.now);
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
        assert_eq!(app.config().get(key).as_ref(), Some(value), "{key}");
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
        t.set().choice = Some(MenuChoice::Toggle("locked"));
        t.event(Event::RightClick { screen: (5, 5) });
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
    t.set().mouse_away = true; // the Leave got lost
    t.pass(2.0);
    assert_eq!(t.w().alpha, 153);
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
fn the_menu_changes_the_look_and_quits() {
    let mut t = start(json!({}), song("S", false));
    t.pass(1.0);
    for (key, value) in [("ui", "neu"), ("theme", "light"), ("bg", "glass")] {
        let full = t.w().full;
        t.set().choice = Some(MenuChoice::Set(key, value));
        t.event(Event::RightClick { screen: (5, 5) });
        t.pass(1.0);
        assert!(t.w().full > full && t.cfg(key) == json!(value), "{key}");
    }
    assert!(!t.app.quitting());
    t.set().choice = Some(MenuChoice::Quit);
    t.event(Event::RightClick { screen: (5, 5) });
    assert!(t.app.quitting());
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
