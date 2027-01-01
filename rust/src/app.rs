//! The widget's life: what happens each tick and on each mouse event, and when to draw.

mod account;
pub mod dialog;
mod import;
mod list;
mod menu;
mod toast;
mod update;

use crate::config::Config;
use crate::draw::image::{Rgb, Rgba};
use crate::draw::painter::{Painter, Style, Ui};
use crate::draw::text::FontDirs;
use crate::draw::transition::Transition;
use crate::lang::{Lang, default_lang, set_lang, t_in};
use crate::media::Command;
use crate::menu::panel::{Panel, Tools};
use crate::net::Http;
use crate::motion::{ColorFade, Level, Wave, next_alpha, play_radius, target_alpha};
use crate::num::{py_round, py_round_to};
use crate::dialog::{Field, Kind};
use crate::palette::{Rgb as Color, accent};
use crate::paths::AppPaths;
use crate::picture::decode;
use crate::player::{LastTrack, Player, TrackState, load_last, save_last};
use crate::sound::{Clock, Playback, Sound, Speaker};
use crate::stats::{LiveStats, TrackRef};
use crate::store::is_unread;
use crate::timing::{FRAME_MS, frame_ms, next_due};
use crate::widget::{
    BAR_X0, BAR_X1, Background, CARD_R, Hit, HitBox, LAM, Look, MINI_H, Message, Song, Strip, TOTAL_H, Track, View, W, Widget,
};
use crate::web::Settings;
use crate::win::ask::{Answer, Ask};
use crate::win::desktop::{Monitor, Rect, keep_visible, monitor_at};
use crate::win::spotify::search_links;
use crate::win::hotkeys::Shortcuts;
use crate::win::window::Event;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

const SCALE_MIN: f64 = 0.6;
const SCALE_MAX: f64 = 1.2;
const SCALE_STEP: f64 = 0.05;

/// The app's windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Widget,
    Menu,
    Toast,
    Dialog(Kind),
}

/// Where this app is installed, and whether for this user only.
pub struct Installed {
    pub folder: PathBuf,
    pub per_user: bool,
}

/// Everything the app asks of Windows and Spotify; made up in tests.
pub trait Desktop {
    // the windows; without a pane it is the widget's
    fn show(&mut self, pane: Pane, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>);
    fn show_part(&mut self, img: &Rgba, x: i32, y: i32);
    fn alpha(&self) -> u8;
    fn set_alpha(&mut self, pane: Pane, alpha: u8);
    fn position(&self) -> (i32, i32);
    fn move_to(&mut self, x: i32, y: i32);
    fn set_cursor(&mut self, pane: Pane, hand: bool);
    /// A window that is invisible (alpha 0) at first and has the keyboard.
    fn open_menu(&mut self, size: (usize, usize));
    fn close_menu(&mut self);
    /// A normal window in these colours (back, text); it appears with its first picture.
    /// False: Windows didn't make one.
    fn open_dialog(&mut self, kind: Kind, title: &str, size: (usize, usize), colors: (Color, Color)) -> bool;
    fn raise_dialog(&mut self, kind: Kind);
    fn close_dialog(&mut self, kind: Kind);
    /// Windows' own text field in it, with a text; it has the keyboard.
    fn place_field(&mut self, kind: Kind, field: &Field, text: &str);
    fn field_text(&mut self, kind: Kind) -> String;
    /// Give the keyboard to the field, or to the rest of the window.
    fn focus_field(&mut self, kind: Kind, on: bool);
    /// Show one of Windows' own dialogs; the last one was answered before.
    fn ask(&mut self, question: Ask);
    fn raise_question(&mut self);
    /// None: not answered yet.
    fn answer(&mut self) -> Option<Answer>;
    fn menu_has_focus(&self) -> bool;
    /// The mouse on the screen, and whether its left or right button is down.
    fn cursor(&self) -> (i32, i32);
    fn mouse_down(&self) -> bool;
    /// Above all windows, or on the desktop below them.
    fn pin(&mut self, on_top: bool);
    fn keep_bottom(&mut self);
    /// The primary monitor comes first.
    fn monitors(&self) -> Vec<Monitor>;
    /// The app's window under the mouse.
    fn pane_at_cursor(&self) -> Option<Pane>;
    /// Move the toast, in front of everything.
    fn place_toast(&mut self, at: (i32, i32));
    /// Let the mouse reach what is behind the toast.
    fn click_through(&mut self, on: bool);
    /// The mouse pointer, None while it is hidden.
    fn visible_cursor(&self) -> Option<(i32, i32)>;
    /// The monitor that a game or film covers.
    fn fullscreen(&self) -> Option<Rect>;
    /// Work area of the monitor the user is on.
    fn front_area(&self) -> Rect;
    fn desktop_in_front(&self) -> bool;
    /// Is this part of the screen behind the window in front?
    fn covered(&self, area: Rect) -> bool;
    // the rest
    /// None: a dev build, which never updates itself and never starts with Windows.
    fn installed(&self) -> Option<Installed>;
    /// Start the installer: its path and arguments. It ends this app, and starts the new one.
    fn run_installer(&mut self, args: &[String]) -> std::io::Result<()>;
    fn startup(&self) -> bool;
    /// Start with Windows, or don't.
    fn set_startup(&mut self, on: bool);
    /// Seconds since 1970.
    fn utc(&self) -> f64;
    /// Local time.
    fn clock(&self) -> Clock;
    fn song(&mut self) -> TrackState;
    fn send(&mut self, c: Command);
    /// Spotify's volume, 0..1.
    fn volume(&mut self, now: f64) -> Option<f64>;
    fn set_volume(&mut self, now: f64, v: f64) -> f64;
    fn peak(&mut self, now: f64, names: &[&str]) -> f64;
    /// Names of all programs with sound.
    fn sounding(&mut self, now: f64) -> Vec<String>;
    /// The global shortcuts from now on. Returns which of them another program has.
    fn set_shortcuts(&mut self, keys: Option<&Shortcuts>) -> Vec<usize>;
    fn copy_text(&mut self, text: &str) -> bool;
    fn copy_picture(&mut self, img: &Rgb) -> bool;
    /// Save a share card among the user's pictures.
    fn save_card(&mut self, name: &str, img: &Rgb) -> bool;
    fn open_spotify(&mut self, uri: Option<&str>, web_url: Option<&str>);
    /// Show a page in the browser.
    fn open_url(&mut self, url: &str);
    /// Pictures a second the screen shows; 0 or 1: unknown.
    fn refresh_rate(&self) -> f64;
    fn prefers_light(&self) -> bool;
    fn wallpaper_changed(&mut self) -> bool;
    /// The blurred wallpaper behind a part of the screen.
    fn behind(&mut self, area: Rect) -> Option<Rgb>;
}

/// The window's size for a display scale: room for the largest widget.
pub fn window_size(dpi: f64) -> (usize, usize) {
    (py_round(W * dpi * SCALE_MAX) as usize, py_round(TOTAL_H * dpi * SCALE_MAX) as usize)
}

/// Settings of a first start. Later stages use the ones nothing here reads yet.
fn set_defaults(cfg: &Config) {
    // a dev build runs next to the real app: only one may lower the volume or take the keys
    let alone = cfg!(feature = "real-data");
    let defaults = json!({
        "scale": 0.85, "queue_rows": 3, "mode": "desktop", "theme": "system", "opacity": 100, "wave": true,
        "show_queue": true, "queue_collapsed": false, "locked": false, "hover_opaque": true,
        "idle_opacity": 60, "mini": false, "hotkeys": alone, "notify": true, "toast_pos": "br",
        "toast_secs": 3.5, "toast_open": true, "toast_games": true, "toast_next": false, "list_tab": "queue", "accent": "auto", "bg": "solid",
        "fps": 60, "ui": "material", "memory": true, "startup": true, "react": true, "duck": alone,
        "osd": true, "duck_apps": ["discord.exe"], "duck_level": 30, "lyrics_off": {},
        "alarm": {"on": false, "time": "08:00"}, "stats_period": "7", "stats_list": "artists",
        "lang": default_lang().code(),
    });
    if let Value::Object(defaults) = defaults {
        defaults.into_iter().for_each(|(k, v)| cfg.set_default(&k, v));
    }
}

/// What the picture without the progress strip was drawn from.
#[derive(PartialEq)]
struct Drawn {
    look: Look,
    mini: bool,
    track: (u8, String, String, String),
    playing: bool,
    shuffle: bool,
    repeat: u8,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    volume: Option<u8>,
    sleep_min: Option<u32>,
    /// In tenths, as many as Python tells apart.
    play_r: i32,
    /// Counts new covers, colours and wallpapers.
    version: u32,
    /// Where the window was, if its background depends on it.
    glass_at: Option<(i32, i32)>,
    /// Version of the account's data.
    web: u64,
    list: Option<list::ListKey>,
}

pub struct App<D> {
    paths: AppPaths,
    cfg: Arc<Config>,
    d: D,
    dpi: f64,
    widget: Widget,
    player: Player,
    stats: LiveStats,
    lists: list::Lists,
    account: account::Account,
    /// How to log in (tests use another port).
    pub login: Settings,
    /// Where a new version is downloaded to (tests use another folder).
    pub update_folder: PathBuf,
    /// Of everything shown, in logical pixels.
    height: f64,

    level: Level,
    wave: Wave,
    play_r: f64,
    colors: ColorFade,
    light: bool,
    version: u32,

    hover: Option<Hit>,
    pressed: Option<Hit>,
    hits: Vec<HitBox>,
    /// Dragging the progress bar: where, 0..1.
    drag_seek: Option<f64>,
    /// Dragging the window: from this point of it.
    drag_window: Option<(i32, i32)>,
    inside: bool,
    /// Volume in percent over the cover, until then.
    volume_shown: Option<(u8, f64)>,
    sound: Sound,
    toast: toast::Toast,
    /// Tell then that the settings couldn't be read.
    warn_due: Option<f64>,

    drawn: Option<Drawn>,
    drawn_strip: Option<[i64; 6]>,
    base: Rgba,
    /// The whole picture as last shown.
    frame: Rgba,
    transition: Option<Transition>,
    /// When the transition's picture was last drawn.
    transition_drawn: f64,
    /// Height of the card on the screen.
    shown_h: Option<i32>,
    /// Top edge and height of the card where the user put it, and where the last change of height
    /// led from there. Every change starts from it, so the card comes back.
    home: Option<(i32, i32, (i32, i32))>,
    /// Where the window has to go because of that, with the next picture that fits.
    move_to: Option<(i32, i32)>,
    /// Mini mode's scrolling title, since when it scrolls, and how far it was drawn.
    scrolling: Option<(String, f64, i32)>,
    menu: Option<menu::Menu>,
    /// The menu that is fading out, and when its next picture is due.
    closing: Option<(Panel, f64)>,
    /// Of the last menu, for the next one.
    menu_tools: Option<Tools>,
    dialogs: Vec<dialog::Open>,
    asked: Option<dialog::Asked>,
    import: Option<import::Import>,
    updates: update::Updates,
    /// Programs with sound when the menu's page about them was drawn.
    sounding: Vec<String>,

    last_tick: f64,
    last_saved: f64,
    last_look_around: f64,
    /// Pictures a second the screen shows.
    hz: f64,
    // when to do what next
    tick_due: f64,
    leave_due: Option<f64>,
    alpha_due: Option<f64>,
    bottom_due: f64,
    quitting: bool,
}

/// New top edge of a card at `top` whose height changes; in the lower half of the screen its bottom
/// edge stays.
pub fn grow(top: i32, old_h: i32, new_h: i32, work: Rect) -> i32 {
    let from_bottom = 2 * top + old_h > work.top + work.bottom;
    let to = if from_bottom { top + old_h - new_h } else { top };
    to.min(work.bottom - new_h).max(work.top)
}

/// The desktop as the sound module needs it, at this moment.
struct Ears<'a, D>(&'a mut D, f64);

impl<D: Desktop> Speaker for Ears<'_, D> {
    fn volume(&mut self) -> Option<f64> {
        self.0.volume(self.1)
    }

    fn set_volume(&mut self, v: f64) {
        self.0.set_volume(self.1, v);
    }

    fn peak(&mut self, names: &[&str]) -> f64 {
        self.0.peak(self.1, names)
    }

    fn play(&mut self) {
        self.0.send(Command::Play);
    }

    fn pause(&mut self) {
        self.0.send(Command::Pause);
    }

    fn open_spotify(&mut self) {
        self.0.open_spotify(None, None);
    }
}

fn number(cfg: &Config, key: &str, default: f64) -> f64 {
    cfg.get(key).and_then(|v| v.as_f64()).unwrap_or(default)
}

fn is_on(cfg: &Config, key: &str) -> bool {
    cfg.get(key) == Some(Value::Bool(true))
}

fn text(cfg: &Config, key: &str) -> String {
    cfg.get(key).and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

fn make_look(cfg: &Config, dpi: f64, light: bool) -> Look {
    Look {
        ui: Ui::from_config(&text(cfg, "ui")),
        light,
        accent: accent(&text(cfg, "accent")),
        background: Background::from_config(&text(cfg, "bg")),
        scale: dpi * number(cfg, "scale", 0.85).clamp(SCALE_MIN, SCALE_MAX),
        lang: Lang::from_code(&text(cfg, "lang")),
    }
}

fn is_light(cfg: &Config, d: &impl Desktop) -> bool {
    match text(cfg, "theme").as_str() {
        "system" => d.prefers_light(),
        theme => theme == "light",
    }
}

impl<D: Desktop> App<D> {
    /// `now`: the clock of log::monotonic, as in every call below.
    pub fn new(paths: AppPaths, cfg: Arc<Config>, d: D, http: Arc<dyn Http>, dpi: f64, now: f64) -> App<D> {
        set_defaults(&cfg);
        let light = is_light(&cfg, &d);
        let look = make_look(&cfg, dpi, light);
        set_lang(look.lang);
        let last = load_last(&paths);
        let mut widget = Widget::new(look, FontDirs::system());
        let (last, cover) = last.map_or((None, None), |(last, cover)| (Some(last), cover));
        widget.set_mini(is_on(&cfg, "mini"));
        widget.set_cover(cover.and_then(|c| decode(&c)));
        let mut app = App {
            stats: LiveStats::load(&paths.stats),
            updates: update::Updates::new(http.clone()),
            lists: list::Lists::new(&paths, &cfg, http),
            account: account::Account::new(now),
            login: Settings::default(),
            update_folder: std::env::temp_dir().join("Coverglow-update"),
            height: widget.height(None),
            sound: Sound::new(&cfg),
            toast: toast::Toast::default(),
            warn_due: is_unread(&paths.config).then_some(now + 2.0),
            paths,
            cfg,
            d,
            dpi,
            widget,
            player: Player::new(TrackState::default(), last),
            level: Level::default(),
            wave: Wave::default(),
            play_r: 18.0,
            colors: ColorFade::default(),
            light,
            version: 0,
            hover: None,
            pressed: None,
            hits: Vec::new(),
            drag_seek: None,
            drag_window: None,
            inside: false,
            volume_shown: None,
            drawn: None,
            drawn_strip: None,
            base: Rgba::new(0, 0, [0; 4]),
            frame: Rgba::new(0, 0, [0; 4]),
            transition: None,
            transition_drawn: f64::NEG_INFINITY,
            shown_h: None,
            home: None,
            move_to: None,
            scrolling: None,
            menu: None,
            closing: None,
            menu_tools: None,
            dialogs: Vec::new(),
            asked: None,
            import: None,
            sounding: Vec::new(),
            last_tick: now,
            last_saved: 0.0,
            last_look_around: f64::NEG_INFINITY,
            hz: 0.0,
            tick_due: now + 0.03,
            leave_due: None,
            alpha_due: None,
            bottom_due: now + 1.5,
            quitting: false,
        };
        let alpha = app.target_alpha();
        app.d.set_alpha(Pane::Widget, alpha);
        app.render(now);
        app.place(true);
        app.d.pin(text(&app.cfg, "mode") == "top");
        app.use_shortcuts();
        app
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn host(&mut self) -> &mut D {
        &mut self.d
    }

    pub fn quitting(&self) -> bool {
        self.quitting
    }

    /// A text in the chosen language.
    fn t(&self, key: &str) -> String {
        self.t_with(key, &[])
    }

    fn t_with(&self, key: &str, values: &[(&str, &str)]) -> String {
        t_in(self.look().lang, key, values)
    }

    /// What the last message said (tests).
    pub fn last_message(&self) -> &str {
        &self.toast.last_message
    }

    /// Title and artist on the screen (tests).
    pub fn shown(&self) -> (String, String) {
        match self.player.track() {
            Track::Live(s) | Track::Offline(s) => (s.title.into(), s.artist.into()),
            Track::None => Default::default(),
        }
    }

    fn look(&self) -> Look {
        make_look(&self.cfg, self.dpi, self.light)
    }

    fn scale(&self) -> f64 {
        self.look().scale
    }

    /// Width and height of the card on the screen.
    fn card(&self) -> (i32, i32) {
        (py_round(W * self.scale()) as i32, py_round(self.height * self.scale()) as i32)
    }

    /// Put the window at its saved place, or at first to the top right; where it can be reached.
    fn place(&mut self, first: bool) {
        let (monitors, s) = (self.d.monitors(), self.scale());
        let right = monitors.first().map_or(1920, |m| m.full.right);
        let card = self.card();
        let saved = |key, default: f64| number(&self.cfg, key, default) as i32;
        let usual = if first {
            ((right - card.0) as f64 - py_round(32.0 * s), py_round(48.0 * s))
        } else {
            let (x, y) = self.d.position();
            (x as f64, y as f64)
        };
        let (x, y) = (saved("x", usual.0), saved("y", usual.1));
        let (x, y) = keep_visible((x, y), card, py_round(30.0 * s) as i32, &monitors);
        self.d.move_to(x, y);
    }

    // ---- time

    /// When wake() wants to be called next.
    pub fn due(&self) -> f64 {
        let menu = self.menu.as_ref().map(menu::Menu::due);
        let closing = self.closing.as_ref().map(|(_, due)| *due);
        let others = [closing, self.leave_due, self.alpha_due, self.lists.refresh_due, menu, self.toast.due, self.warn_due, self.dialogs_due()].into_iter().flatten();
        others.fold(self.tick_due.min(self.bottom_due), f64::min)
    }

    /// Do what is due. A panic in it is logged (see main) and doesn't stop the widget.
    pub fn wake(&mut self, now: f64) {
        self.guarded(|app| {
            if app.leave_due.is_some_and(|t| t <= now) {
                app.leave_due = None;
                app.inside = false;
                app.step_alpha(now);
            }
            if app.alpha_due.is_some_and(|t| t <= now) {
                app.step_alpha(now);
            }
            if app.bottom_due <= now {
                app.bottom_due = now + 1.5;
                if text(&app.cfg, "mode") == "desktop" {
                    app.d.keep_bottom();
                }
            }
            app.wake_menu(now);
            app.wake_lists(now);
            app.wake_toast(now);
            app.wake_dialogs(now);
            if app.warn_due.take_if(|t| *t <= now).is_some() {
                let (text, sub) = (app.t("cfg_unread"), Some(app.t("cfg_unread2")));
                app.say(Message { icon: '\u{E711}', text, sub, value: None }, 8.0, None, now);
            }
            if app.tick_due <= now {
                let due = app.tick_due;
                app.tick_due = next_due(due, now, 200.0); // stands if this tick fails
                let ms = app.tick(now);
                app.tick_due = next_due(due, now, ms);
            }
        });
    }

    fn guarded(&mut self, f: impl FnOnce(&mut Self)) {
        // after a panic the app goes on with whatever was changed until then, as in Python
        let _ = catch_unwind(AssertUnwindSafe(|| f(self)));
    }

    fn frame_ms(&self) -> f64 {
        if number(&self.cfg, "fps", 60.0) >= 60.0 { frame_ms(self.hz) } else { 2.0 * FRAME_MS }
    }

    /// One round of the main loop; returns the milliseconds until the next.
    pub fn tick(&mut self, now: f64) -> f64 {
        let dt = (now - self.last_tick).clamp(0.0, 0.2);
        self.last_tick = now;
        let st = self.player.check(self.d.song(), now);
        if st.art_changed {
            self.change_view(now, 0.35, |app| {
                let cover = st.art.as_ref().and_then(|c| decode(c));
                app.player.st = st.clone();
                app.set_cover(cover);
            });
        }
        self.player.st = st;
        let playing = self.player.playing(now);
        let (pos, end) = self.player.position(now, self.d.utc());
        let st = &self.player.st;
        let heard = (playing && st.ok).then_some(TrackRef { title: &st.title, artist: &st.artist });
        self.stats.tick(now, heard, Some(pos));
        self.feed_lists(now, playing);
        self.remember_song(now, pos, end);
        self.toast_song(now);
        self.toast_next_song(now, playing, pos, end);
        self.sleep_after_song(now, playing, pos, end);
        self.follow_login(now);
        self.follow_question(now);
        self.follow_import(now);
        self.follow_update(now);
        self.remember_last_year(now, playing);
        self.follow_volume(now, playing);

        // if Leave got lost (e.g. another window came between), the window under the mouse tells
        let dragging = self.drag_seek.is_some() || self.drag_window.is_some();
        if self.inside && self.leave_due.is_none() && !dragging && self.d.pane_at_cursor().is_none() {
            self.set_inside(false, now);
        }
        if now - self.last_look_around > 5.0 {
            self.last_look_around = now;
            self.look_around();
        }

        let mut moving = false;
        if let Some(colors) = self.colors.step(dt) {
            self.widget.set_palette(colors);
            self.version += 1;
            moving = true;
        }
        let (r, turning) = play_radius(self.play_r, dt, playing);
        self.play_r = r;
        let level = is_on(&self.cfg, "react").then_some(self.level.value);
        let waving = playing && is_on(&self.cfg, "wave") && !is_on(&self.cfg, "mini");
        moving |= self.wave.step(dt, waving, level) | turning;

        self.render(now);
        moving |= self.step_transition(now);
        let mut title = self.scroll_title(now);
        let top = text(&self.cfg, "mode") == "top";
        if (moving || title.is_some()) && !top && !self.inside && self.drag_seek.is_none() && self.transition.is_none() {
            let ((x, y), (w, h)) = (self.d.position(), self.card());
            // nobody can see the wave: no need for 60 pictures a second
            if self.d.covered(Rect { left: x, top: y, right: x + w, bottom: y + h }) {
                (moving, title) = (false, None);
            }
        }
        if self.transition.is_some() || self.drag_seek.is_some() {
            self.frame_ms()
        } else if moving || (self.drag_window.is_some() && text(&self.cfg, "bg") == "glass") {
            self.frame_ms().max(FRAME_MS) // the wave moves for hours: more pictures only cost power
        } else {
            // 200 keeps the time current
            let rest = if playing || self.inside || self.sound.busy() { 200.0 } else { 450.0 };
            title.map_or(rest, |ms| ms.clamp(self.frame_ms().max(FRAME_MS), rest))
        }
    }

    /// Save the song for the next start with Spotify closed.
    fn remember_song(&mut self, now: f64, pos: f64, end: f64) {
        let st = &self.player.st;
        let other = self.player.last.as_ref().is_none_or(|l| l.title != st.title);
        let due = st.art_changed || other || now - self.last_saved > 10.0;
        if !st.ok || st.title.is_empty() || !due || self.player.skipping() {
            return;
        }
        let last = LastTrack {
            title: st.title.clone(),
            artist: st.artist.clone(),
            album: st.album.clone(),
            pos,
            end,
            shuffle: Some(st.shuffle),
            repeat: Some(st.repeat),
        };
        let cover = st.art_changed.then(|| st.art.as_ref().map(|c| c.as_slice()));
        if cover.is_some() || self.player.last.as_ref() != Some(&last) {
            save_last(&self.paths, &last, cover);
            self.player.last = Some(last);
        }
        self.last_saved = now;
    }

    /// The sleep timer that waits for the end of the song.
    fn sleep_after_song(&mut self, now: f64, playing: bool, pos: f64, end: f64) {
        let st = &self.player.st;
        let p = Playback { ok: st.ok, playing: st.playing, shown_playing: playing };
        let left = if end > 0.0 { end - pos } else { f64::INFINITY }; // Spotify hasn't told yet
        let song = format!("{}\n{}", st.title, st.artist);
        self.sound.tick_song(&song, left, p, &mut Ears(&mut self.d, now));
    }

    /// Is the sleep timer on? (tests)
    pub fn sleeps(&self) -> bool {
        self.sound.sleep_minutes(self.last_tick).is_some()
    }

    /// Lowering, sleep timer and alarm; and listen how loud the music is.
    fn follow_volume(&mut self, now: f64, playing: bool) {
        let st = &self.player.st;
        let p = Playback { ok: st.ok, playing: st.playing, shown_playing: playing };
        let clock = self.d.clock();
        if self.sound.tick(now, &clock, p, &self.cfg, &mut Ears(&mut self.d, now)) {
            let (fullscreen, text) = (self.d.fullscreen(), self.t("al_fired"));
            self.say(Message { icon: '\u{EA8F}', text, ..Message::default() }, 1.4, fullscreen, now);
        }
        let on = |key| is_on(&self.cfg, key);
        let react = playing && on("react") && on("wave") && !on("mini");
        let peak = react.then(|| self.d.peak(now, &["spotify.exe"]));
        self.level.step(now, peak);
    }

    /// Windows' light / dark setting and the wallpaper may have changed.
    fn look_around(&mut self) {
        self.hz = self.d.refresh_rate();
        self.cfg.save_again();
        let light = is_light(&self.cfg, &self.d);
        if light != self.light {
            self.light = light;
            self.fade_colors();
        }
        if text(&self.cfg, "bg") == "glass" && self.d.wallpaper_changed() {
            self.version += 1;
        }
    }

    // ---- look

    fn set_cover(&mut self, cover: Option<Rgb>) {
        // no colour fade: the cross-fade to the new song does it
        self.colors.stop();
        self.widget.set_cover(cover);
        self.version += 1;
    }

    /// After a change of settings: go to the new colours in half a second.
    fn fade_colors(&mut self) {
        let old = self.widget.palette().clone();
        self.widget.set_look(self.look());
        let new = self.widget.palette().clone();
        self.widget.set_palette(old.clone());
        self.colors.start(old, new);
    }

    fn set_scale(&mut self, scale: f64, now: f64) {
        let scale = py_round_to(scale.clamp(SCALE_MIN, SCALE_MAX), 2);
        if (scale - number(&self.cfg, "scale", 0.85)).abs() < 0.001 {
            return;
        }
        self.finish_transition(); // made for the old size
        self.cfg.set("scale", scale.into());
        self.cfg.save();
        self.widget.set_look(self.look());
        self.render(now);
    }

    fn target_alpha(&self) -> u8 {
        let percent = |key, default| number(&self.cfg, key, default);
        target_alpha(percent("opacity", 100.0), percent("idle_opacity", 60.0), is_on(&self.cfg, "hover_opaque"), self.inside)
    }

    fn step_alpha(&mut self, now: f64) {
        let (target, current, ms) = (self.target_alpha(), self.d.alpha(), self.frame_ms());
        let due = self.alpha_due.take();
        if current != target {
            let next = next_alpha(current, target, ms);
            self.d.set_alpha(Pane::Widget, next);
            if next != target {
                self.alpha_due = Some(next_due(due.unwrap_or(now), now, ms));
            }
        }
    }

    fn set_inside(&mut self, inside: bool, now: f64) {
        self.leave_due = None;
        if inside && !self.inside {
            self.inside = true;
            self.step_alpha(now);
        } else if !inside && self.inside {
            self.leave_due = Some(now + 0.25); // no flicker when the mouse only crosses the edge
        }
    }

    // ---- drawing

    /// Corner radius of the card on the screen.
    fn corner(&self) -> f64 {
        let look = self.look();
        let r = if is_on(&self.cfg, "mini") { MINI_H / 2.0 } else { CARD_R } * look.scale;
        if look.ui == Ui::Shadcn { r.min(Style::new(look.ui, look.scale).r) } else { r }
    }

    /// Let the next tick come at once.
    fn hurry(&mut self, now: f64) {
        self.tick_due = self.tick_due.min(now);
    }

    fn toggle_mini(&mut self, now: f64) {
        self.change_view(now, 0.26, |app| {
            let mini = !is_on(&app.cfg, "mini");
            app.cfg.set("mini", mini.into());
            app.cfg.save();
            app.hover = None;
            app.widget.set_mini(mini);
        });
        self.render(now);
    }

    /// Change something big with a cross-fade from the old view to the new one.
    fn change_view(&mut self, now: f64, seconds: f64, change: impl FnOnce(&mut Self)) {
        self.finish_transition();
        let (old, old_h, old_r) = (self.frame.clone(), self.shown_h, self.corner());
        change(self);
        let Some(old_h) = old_h else { return };
        self.compose(now);
        let (width, h) = self.card();
        let radii = (old_r, self.corner());
        let sizes = (old_h as usize, h as usize);
        // how much of the change happens at the top edge: 1 if the bottom one stays, and something
        // between when there isn't enough room below
        let moves = self.next_place().1 - self.d.position().1;
        let at_top = if h == old_h { 0.0 } else { (moves as f64 / (old_h - h) as f64).clamp(0.0, 1.0) };
        let seconds = if h == old_h { seconds } else { f64::max(seconds, 0.3) }; // it also moves
        let t = Transition::new(&old, sizes.0, &self.frame, sizes.1, width as usize, radii, at_top, seconds, now);
        self.transition = Some(t);
        self.step_transition(now);
        self.hurry(now);
    }

    /// Show the next picture of a cross-fade; false if there is none.
    fn step_transition(&mut self, now: f64) -> bool {
        let Some(t) = &self.transition else { return false };
        if self.transition_drawn == now {
            return true;
        }
        self.transition_drawn = now;
        let mut painter = Painter::new(Style::new(self.look().ui, self.scale()));
        let (img, done) = t.frame(&mut painter, now);
        if done {
            self.finish_transition();
        } else {
            // a growing card is at its new place from the first picture, a shrinking one with the last
            let to = if t.grows() { self.take_move() } else { None };
            self.d.show(Pane::Widget, &img, img.h + 2, to);
        }
        true
    }

    fn finish_transition(&mut self) {
        if self.transition.take().is_some() {
            self.show_frame();
        }
    }

    /// The place the window has to go to, which is then its saved one.
    fn take_move(&mut self) -> Option<(i32, i32)> {
        let to = self.move_to.take()?;
        self.cfg.set("x", to.0.into());
        self.cfg.set("y", to.1.into());
        self.cfg.save();
        Some(to)
    }

    /// Where the window is, or will be after a cross-fade that still runs.
    fn next_place(&self) -> (i32, i32) {
        self.move_to.unwrap_or_else(|| self.d.position())
    }

    fn rows(&self) -> usize {
        self.card().1 as usize + 4
    }

    fn show_frame(&mut self) {
        let (rows, to) = (self.rows(), self.take_move());
        self.d.show(Pane::Widget, &self.frame, rows, to);
    }

    /// Draw what changed since the last time.
    fn render(&mut self, now: f64) {
        let (whole, strip) = self.compose(now);
        if self.transition.is_some() {
            return; // it shows the pictures
        }
        if whole {
            self.show_frame();
        } else if let Some(strip) = strip {
            self.d.show_part(&strip, 0, self.widget.strip_y());
        }
    }

    /// The card has another height: in the lower half of the screen it keeps its bottom edge, and
    /// it never goes under the taskbar.
    fn note_height(&mut self) {
        let h = self.card().1;
        let old = self.shown_h.replace(h);
        let Some(old) = old.filter(|old| *old != h && self.drag_window.is_none()) else { return };
        let at = self.d.position();
        let (x, y) = self.next_place();
        // somewhere else by now: it was moved
        let home = self.home.filter(|(.., led_to)| *led_to == (x, y));
        let (y, old) = home.map_or((y, old), |(y, h, _)| (y, h));
        if let Some(m) = monitor_at((x + self.card().0 / 2, y + old / 2), &self.d.monitors()) {
            let top = grow(y, old, h, m.work);
            self.home = Some((y, old, (x, top)));
            self.move_to = ((x, top) != at).then_some((x, top));
        }
    }

    /// Move mini mode's long title on. Returns when to do it again (ms); None if there is none.
    fn scroll_title(&mut self, now: f64) -> Option<f64> {
        let (_, since, drawn) = self.scrolling.as_mut()?;
        let to = self.widget.marquee_offset(now - *since).unwrap_or(0);
        if to != *drawn && self.transition.is_none() {
            *drawn = to;
            if let Some((img, x, y)) = self.widget.marquee(&self.base, to) {
                self.frame.paste(&img, x, y);
                self.d.show_part(&img, x, y);
            }
        }
        // a bit after the move: timers are not exact, and a look before it would be for nothing
        self.widget.marquee_wait(now - *since).map(|s| s * 1000.0 + 2.0)
    }

    /// Bring self.frame up to date. Returns whether all of it is new, or else a new strip.
    fn compose(&mut self, now: f64) -> (bool, Option<Rgba>) {
        self.volume_shown = self.volume_shown.filter(|(_, until)| now < *until);
        let playing = self.player.playing(now);
        let look = self.look();
        let list = self.list_key(now);
        let glass_at = (look.background == Background::Glass).then(|| self.next_place());
        let st = &self.player.st;
        let last = self.player.last.as_ref().filter(|_| !st.ok);
        let track = self.player.track();
        let (kind, song) = match track {
            Track::Live(s) => (0, s),
            Track::Offline(s) => (1, s),
            Track::None => (2, Song { title: "", artist: "", album: "" }),
        };
        let shuffle = last.map_or(st.shuffle, |l| l.shuffle.unwrap_or(false));
        let repeat = last.map_or(st.repeat, |l| l.repeat.unwrap_or(0));
        let volume = self.volume_shown.map(|(v, _)| v);
        let sleep_min = self.sound.sleep_minutes(now);
        let mut drawn = Drawn {
            look,
            mini: is_on(&self.cfg, "mini"),
            track: (kind, song.title.into(), song.artist.into(), song.album.into()),
            playing,
            shuffle,
            repeat,
            hover: self.hover,
            pressed: self.pressed,
            volume,
            sleep_min,
            play_r: py_round(self.play_r * 10.0) as i32,
            version: self.version,
            glass_at,
            web: self.lists.web.version(),
            list,
        };
        let whole = self.drawn.as_ref() != Some(&drawn);
        if whole {
            let list = self.list_view(now);
            self.height = self.widget.height(list.as_ref());
            self.note_height();
            let size = (window_size(self.dpi).0, self.rows());
            drawn.glass_at = glass_at.map(|_| self.next_place()); // the new height may move it
            if let Some((x, y)) = drawn.glass_at {
                let area = Rect { left: x, top: y, right: x + size.0 as i32, bottom: y + size.1 as i32 };
                let behind = self.d.behind(area);
                self.widget.set_glass(behind);
            }
            let view = View {
                list: list.as_ref(),
                track: self.player.track(),
                playing,
                shuffle,
                repeat,
                liked: self.liked(),
                can_like: self.lists.web.can_like(),
                hover: self.hover,
                pressed: self.pressed,
                volume,
                sleep_min,
                play_r: self.play_r,
            };
            (self.base, self.hits) = self.widget.base(&view, size);
            self.drawn = Some(drawn);
        }

        let (pos, end) = self.player.position(now, self.d.utc());
        let frac = self.drag_seek.unwrap_or(if end > 0.0 { (pos / end).clamp(0.0, 1.0) } else { 0.0 });
        let strip = Strip {
            frac,
            shown: if self.drag_seek.is_some() { frac * end } else { pos },
            end,
            amp: self.wave.amp,
            phase: self.wave.phase,
            active: self.hover == Some(Hit::Seek) || self.drag_seek.is_some(),
        };
        let key = [
            py_round(frac * (BAR_X1 - BAR_X0) * look.scale) as i64,
            strip.shown as i64,
            end as i64,
            py_round(strip.amp * 100.0) as i64,
            py_round(strip.phase.rem_euclid(LAM) * 10.0) as i64,
            strip.active as i64,
        ];
        if !whole && self.drawn_strip == Some(key) {
            return (false, None);
        }
        self.drawn_strip = Some(key);
        let strip = self.widget.strip(&self.base, &strip);
        if whole {
            self.frame = self.base.clone();
            self.start_scrolling(now);
        }
        self.frame.paste(&strip, 0, self.widget.strip_y());
        (whole, Some(strip))
    }

    /// After a new base: the title goes on scrolling where it was, if it is the same.
    fn start_scrolling(&mut self, now: f64) {
        let title = match self.player.track() {
            Track::Live(s) | Track::Offline(s) => s.title.to_string(),
            Track::None => String::new(),
        };
        let since = self.scrolling.take().filter(|(old, ..)| *old == title).map_or(now, |(_, since, _)| since);
        if let Some(offset) = self.widget.marquee_offset(now - since) {
            if let Some((img, x, y)) = self.widget.marquee(&self.base, offset) {
                self.frame.paste(&img, x, y);
            }
            self.scrolling = Some((title, since, offset));
        }
    }

    // ---- mouse

    pub fn event(&mut self, pane: Pane, e: Event, now: f64) {
        self.guarded(|app| match pane {
            _ if e == Event::SessionEnds => app.stats.save(true),
            Pane::Widget => app.handle(e, now),
            Pane::Menu => app.menu_event(e, now),
            Pane::Toast => app.toast_event(e, now),
            Pane::Dialog(kind) => app.dialog_event(kind, e, now),
        });
    }

    fn handle(&mut self, e: Event, now: f64) {
        match e {
            Event::Move { x, y, screen } => {
                self.set_inside(true, now);
                if self.drag_seek.is_some() {
                    self.drag_seek = Some(self.seek_at(x));
                } else if let Some((dx, dy)) = self.drag_window {
                    self.d.move_to(screen.0 - dx, screen.1 - dy);
                } else {
                    self.set_hover(self.hit(x, y), now);
                }
            }
            Event::Leave => {
                self.set_inside(false, now);
                if self.drag_seek.is_none() && self.drag_window.is_none() {
                    self.set_hover(None, now);
                }
            }
            Event::Press { x, y, screen } => self.press(x, y, screen, now),
            Event::DoubleClick { x, y, screen } => {
                // a fast second click on a button counts as another one
                if self.hit(x, y).is_some() {
                    self.press(x, y, screen, now);
                } else {
                    self.toggle_mini(now);
                }
            }
            Event::Release { x, y } => self.release(x, y, now),
            Event::LostMouse => {
                self.drag_seek = None;
                self.pressed = None;
                self.drop_window();
                self.set_hover(None, now);
                self.render(now);
            }
            Event::RightClick { screen } => self.open_menu(screen, now),
            Event::Wheel { x, y, up, ctrl } => self.wheel(x, y, up, ctrl, now),
            Event::DisplayChange if self.drag_window.is_none() => self.place(false),
            Event::Shortcut(s) => self.shortcut(s, now),
            Event::DisplayChange | Event::Key(_) | Event::Keys(_) | Event::FocusLost | Event::Paint | Event::Typed | Event::FieldFocus(_) | Event::SessionEnds => {}
            Event::Close => self.quitting = true,
        }
    }

    /// Window pixels to logical ones.
    fn logical(&self, x: i32, y: i32) -> (f64, f64) {
        (x as f64 / self.scale(), y as f64 / self.scale())
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let (x, y) = self.logical(x, y);
        let on = |b: &&HitBox| (b.x0..=b.x1).contains(&x) && (b.y0..=b.y1).contains(&y);
        self.hits.iter().find(on).map(|b| b.hit)
    }

    /// The middle of a clickable area, in pixels of the window (tests).
    pub fn place_of(&self, hit: Hit) -> Option<(i32, i32)> {
        let b = self.hits.iter().find(|b| b.hit == hit)?;
        let middle = |from: f64, to: f64| ((from + to) / 2.0 * self.scale()) as i32;
        Some((middle(b.x0, b.x1), middle(b.y0, b.y1)))
    }

    /// The part of the song at this place of the bar.
    fn seek_at(&self, x: i32) -> f64 {
        ((self.logical(x, 0).0 - BAR_X0) / (BAR_X1 - BAR_X0)).clamp(0.0, 1.0)
    }

    fn set_hover(&mut self, hover: Option<Hit>, now: f64) {
        if hover != self.hover {
            self.hover = hover;
            self.d.set_cursor(Pane::Widget, hover.is_some());
            self.render(now);
        }
    }

    fn press(&mut self, x: i32, y: i32, screen: (i32, i32), now: f64) {
        let hit = self.hit(x, y);
        if hit == Some(Hit::Seek) && self.player.st.ok && self.player.st.end > 0.0 {
            self.drag_seek = Some(self.seek_at(x));
        } else if hit.is_some() {
            self.pressed = hit;
        } else if !is_on(&self.cfg, "locked") {
            let at = self.d.position();
            self.drag_window = Some((screen.0 - at.0, screen.1 - at.1));
            self.hurry(now);
        }
        self.render(now);
    }

    fn release(&mut self, x: i32, y: i32, now: f64) {
        if let Some(part) = self.drag_seek.take() {
            self.seek(part * self.player.st.end, now);
        } else if let Some(pressed) = self.pressed.take() {
            if self.hit(x, y) == Some(pressed) {
                if self.is_animated(pressed) {
                    self.act_animated(pressed, now);
                } else {
                    self.act(pressed, now);
                }
            }
        } else {
            self.drop_window();
        }
        self.set_hover(self.hit(x, y), now); // outside: Windows doesn't tell again that it left
        self.render(now);
    }

    /// The end of moving the window: remember its place.
    fn drop_window(&mut self) {
        if self.drag_window.take().is_some() {
            let (x, y) = self.d.position();
            self.cfg.set("x", x.into());
            self.cfg.set("y", y.into());
            self.cfg.save();
        }
    }

    /// The user makes Spotify louder or softer.
    fn change_volume(&mut self, by: f64, now: f64) {
        if let Some(v) = self.d.volume(now) {
            let v = self.d.set_volume(now, py_round((v + by) * 100.0) / 100.0);
            self.volume_shown = Some((py_round(v * 100.0) as u8, now + 1.5));
            self.sound.user_changed_volume(&self.cfg);
        }
    }

    fn wheel(&mut self, x: i32, y: i32, up: bool, ctrl: bool, now: f64) {
        let step = if up { 1.0 } else { -1.0 };
        if ctrl {
            return self.set_scale(number(&self.cfg, "scale", 0.85) + step * SCALE_STEP, now);
        }
        if self.scroll_list(self.logical(x, y).1, up, now) {
            return;
        }
        match self.hit(x, y) {
            Some(Hit::Art) => {
                self.change_volume(step * 0.05, now);
                self.render(now);
            }
            Some(Hit::Seek) if self.player.st.ok => {
                let (pos, end) = self.player.position(now, self.d.utc());
                self.seek((pos + step * 5.0).min(end).max(0.0), now);
            }
            _ => {}
        }
    }

    fn seek(&mut self, to: f64, now: f64) {
        self.player.hold_seek(to, now);
        self.d.send(Command::Seek(to));
    }

    fn act(&mut self, hit: Hit, now: f64) {
        let st = &self.player.st;
        match hit {
            Hit::Play if st.ok => {
                let playing = !self.player.playing(now);
                self.player.hold_playing(playing, now);
                self.d.send(Command::Toggle);
            }
            Hit::Art if st.ok && !st.title.is_empty() => self.open_song(now),
            Hit::Play | Hit::Open | Hit::Art => self.d.open_spotify(None, None),
            Hit::Prev => self.d.send(Command::Prev),
            Hit::Next => self.d.send(Command::Next),
            Hit::Shuffle => self.d.send(Command::Shuffle(!st.shuffle)),
            // off, the list, this song
            Hit::Repeat => self.d.send(Command::Repeat([2, 0, 1][st.repeat.min(2) as usize])),
            Hit::Artist | Hit::Album => self.open_page(hit),
            Hit::Like => _ = self.like(),
            Hit::Connect => self.open_connect(),
            Hit::Seek => {}
            _ => self.act_list(hit, now),
        }
    }

    /// The artist's or album's page in Spotify; without its address, a search for it.
    fn open_page(&mut self, hit: Hit) {
        let (Track::Live(song) | Track::Offline(song)) = self.player.track() else { return };
        if song.title.is_empty() {
            return;
        }
        let known = self.lists.web.current().filter(|c| c.name == song.title);
        let (query, uri) = if hit == Hit::Artist {
            (song.artist.into(), known.and_then(|c| c.artist_uri))
        } else {
            (format!("{} {}", song.album, song.artist), known.and_then(|c| c.album_uri))
        };
        match uri {
            Some(uri) => self.d.open_spotify(Some(&uri), Some(&search_links(&query).1)),
            None => self.search(&query),
        }
    }

    /// Before the program ends.
    pub fn quit(&mut self, now: f64) {
        self.dialogs.iter().for_each(|d| self.d.close_dialog(d.kind()));
        self.dialogs.clear();
        self.stats.save(true);
        self.cfg.save_again();
        // turned down right now: put the volume back
        if let Some(v) = self.cfg.get("vol_restore").and_then(|v| v.as_f64())
            && self.d.volume(now).is_some()
        {
            self.d.set_volume(now, v);
            self.cfg.remove("vol_restore");
            self.cfg.save();
        }
    }
}
