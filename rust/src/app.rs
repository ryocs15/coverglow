//! The widget's life: what happens each tick and on each mouse event, and when to draw.

use crate::config::Config;
use crate::draw::image::{Rgb, Rgba};
use crate::draw::painter::{Painter, Style, Ui};
use crate::draw::text::FontDirs;
use crate::draw::transition::Transition;
use crate::lang::{Lang, default_lang, set_lang};
use crate::log::log;
use crate::media::Command;
use crate::motion::{ColorFade, Level, Wave, next_alpha, play_radius, target_alpha};
use crate::num::{py_round, py_round_to};
use crate::palette::accent;
use crate::paths::AppPaths;
use crate::picture::decode;
use crate::player::{LastTrack, Player, TrackState, load_last, save_last};
use crate::stats::{LiveStats, TrackRef};
use crate::timing::{FRAME_MS, next_due};
use crate::widget::{
    BAR_X0, BAR_X1, Background, CARD_R, Hit, HitBox, LAM, Look, MAIN_H, Song, Strip, TOTAL_H, Track, View, W, Widget,
};
use crate::win::desktop::{Monitor, Rect, keep_visible};
use crate::win::spotify::search_links;
use crate::win::window::Event;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};

const SCALE_MIN: f64 = 0.6;
const SCALE_MAX: f64 = 1.2;
const SCALE_STEP: f64 = 0.05;

/// A choice in the right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuChoice {
    /// A setting and its new value.
    Set(&'static str, &'static str),
    /// A setting that is on or off.
    Toggle(&'static str),
    Quit,
}

/// Everything the app asks of Windows and Spotify; made up in tests.
pub trait Desktop {
    // the window
    fn show(&mut self, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>);
    fn show_part(&mut self, img: &Rgba, x: i32, y: i32);
    fn alpha(&self) -> u8;
    fn set_alpha(&mut self, alpha: u8);
    fn position(&self) -> (i32, i32);
    fn move_to(&mut self, x: i32, y: i32);
    fn set_cursor(&mut self, hand: bool);
    /// Above all windows, or on the desktop below them.
    fn pin(&mut self, on_top: bool);
    fn keep_bottom(&mut self);
    /// The primary monitor comes first.
    fn monitors(&self) -> Vec<Monitor>;
    fn mouse_on_app(&self) -> bool;
    /// Is this part of the screen behind the window in front?
    fn covered(&self, area: Rect) -> bool;
    fn menu(&mut self, at: (i32, i32), cfg: &Config) -> Option<MenuChoice>;
    // the rest
    /// Seconds since 1970.
    fn utc(&self) -> f64;
    fn song(&mut self) -> TrackState;
    fn send(&mut self, c: Command);
    /// Spotify's volume, 0..1.
    fn volume(&mut self, now: f64) -> Option<f64>;
    fn set_volume(&mut self, now: f64, v: f64) -> f64;
    fn peak(&mut self, now: f64, names: &[&str]) -> f64;
    fn open_spotify(&mut self, uri: Option<&str>, web_url: Option<&str>);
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
    let defaults = json!({
        "scale": 0.85, "queue_rows": 3, "mode": "desktop", "theme": "system", "opacity": 100, "wave": true,
        "show_queue": true, "queue_collapsed": false, "locked": false, "hover_opaque": true,
        "idle_opacity": 60, "mini": false, "hotkeys": true, "notify": true, "toast_pos": "br",
        "toast_secs": 3.5, "toast_open": true, "list_tab": "queue", "accent": "auto", "bg": "solid",
        "fps": 60, "ui": "material", "memory": true, "startup": true, "react": true, "duck": true,
        "osd": true, "duck_apps": ["discord.exe"], "duck_level": 30, "lyrics_off": {},
        "alarm": {"on": false, "time": "08:00"}, "stats_period": "7", "stats_list": "artists",
        "lang": if default_lang() == Lang::Tr { "tr" } else { "en" },
    });
    if let Value::Object(defaults) = defaults {
        defaults.into_iter().for_each(|(k, v)| cfg.set_default(&k, v));
    }
}

/// What the picture without the progress strip was drawn from.
#[derive(PartialEq)]
struct Drawn {
    look: Look,
    track: (u8, String, String, String),
    playing: bool,
    shuffle: bool,
    repeat: u8,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    volume: Option<u8>,
    /// In tenths, as many as Python tells apart.
    play_r: i32,
    /// Counts new covers, colours and wallpapers.
    version: u32,
    /// Where the window was, if its background depends on it.
    glass_at: Option<(i32, i32)>,
}

pub struct App<D> {
    paths: AppPaths,
    cfg: Config,
    d: D,
    dpi: f64,
    widget: Widget,
    player: Player,
    stats: LiveStats,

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
    /// Volume to put back if the app was killed while it had Spotify turned down.
    volume_left: Option<f64>,

    drawn: Option<Drawn>,
    drawn_strip: Option<[i64; 6]>,
    base: Rgba,
    /// The whole picture as last shown.
    frame: Rgba,
    transition: Option<Transition>,

    last_tick: f64,
    last_saved: f64,
    last_look_around: f64,
    // when to do what next
    tick_due: f64,
    leave_due: Option<f64>,
    alpha_due: Option<f64>,
    bottom_due: f64,
    quitting: bool,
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
        lang: if text(cfg, "lang") == "en" { Lang::En } else { Lang::Tr },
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
    pub fn new(paths: AppPaths, cfg: Config, d: D, dpi: f64, now: f64) -> App<D> {
        set_defaults(&cfg);
        let light = is_light(&cfg, &d);
        let look = make_look(&cfg, dpi, light);
        set_lang(look.lang);
        let last = load_last(&paths);
        let mut widget = Widget::new(look, FontDirs::system());
        let (last, cover) = last.map_or((None, None), |(last, cover)| (Some(last), cover));
        widget.set_cover(cover.and_then(|c| decode(&c)));
        let mut app = App {
            stats: LiveStats::load(&paths.stats),
            volume_left: cfg.get("vol_restore").and_then(|v| v.as_f64()),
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
            last_tick: now,
            last_saved: 0.0,
            last_look_around: f64::NEG_INFINITY,
            tick_due: now + 0.03,
            leave_due: None,
            alpha_due: None,
            bottom_due: now + 1.5,
            quitting: false,
        };
        app.d.set_alpha(app.target_alpha());
        app.render(now);
        app.place();
        app.d.pin(text(&app.cfg, "mode") == "top");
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

    fn look(&self) -> Look {
        make_look(&self.cfg, self.dpi, self.light)
    }

    fn scale(&self) -> f64 {
        self.look().scale
    }

    /// Width and height of the card on the screen.
    fn card(&self) -> (i32, i32) {
        (py_round(W * self.scale()) as i32, py_round(MAIN_H * self.scale()) as i32)
    }

    /// Put the window at its saved place, or to the top right; where it can be reached.
    fn place(&mut self) {
        let (monitors, s) = (self.d.monitors(), self.scale());
        let right = monitors.first().map_or(1920, |m| m.full.right);
        let card = self.card();
        let saved = |key, default: f64| number(&self.cfg, key, default) as i32;
        let x = saved("x", (right - card.0) as f64 - py_round(32.0 * s));
        let y = saved("y", py_round(48.0 * s));
        let (x, y) = keep_visible((x, y), card, py_round(30.0 * s) as i32, &monitors);
        self.d.move_to(x, y);
    }

    // ---- time

    /// When wake() wants to be called next.
    pub fn due(&self) -> f64 {
        let others = [self.leave_due, self.alpha_due].into_iter().flatten();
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
        if number(&self.cfg, "fps", 60.0) >= 60.0 { FRAME_MS } else { 2.0 * FRAME_MS }
    }

    /// One round of the main loop; returns the milliseconds until the next.
    pub fn tick(&mut self, now: f64) -> f64 {
        let dt = (now - self.last_tick).clamp(0.0, 0.2);
        self.last_tick = now;
        let st = self.d.song();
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
        self.remember_song(now, pos, end);
        self.follow_volume(now, playing);

        // if Leave got lost (e.g. another window came between), the window under the mouse tells
        let dragging = self.drag_seek.is_some() || self.drag_window.is_some();
        if self.inside && self.leave_due.is_none() && !dragging && !self.d.mouse_on_app() {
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
        moving |= self.wave.step(dt, playing && is_on(&self.cfg, "wave"), level) | turning;

        self.render(now);
        moving |= self.step_transition(now);
        let top = text(&self.cfg, "mode") == "top";
        if moving && !top && !self.inside && self.drag_seek.is_none() && self.transition.is_none() {
            let ((x, y), (w, h)) = (self.d.position(), self.card());
            // nobody can see the wave: no need for 60 pictures a second
            moving = !self.d.covered(Rect { left: x, top: y, right: x + w, bottom: y + h });
        }
        if moving || self.drag_seek.is_some() {
            self.frame_ms()
        } else if playing || self.inside {
            200.0 // keeps the time current
        } else {
            450.0
        }
    }

    /// Save the song for the next start with Spotify closed.
    fn remember_song(&mut self, now: f64, pos: f64, end: f64) {
        let st = &self.player.st;
        let other = self.player.last.as_ref().is_none_or(|l| l.title != st.title);
        let due = st.art_changed || other || now - self.last_saved > 10.0;
        if !st.ok || st.title.is_empty() || !due {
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
        save_last(&self.paths, &last, cover);
        self.player.last = Some(last);
        self.last_saved = now;
    }

    /// Put back a volume left low by a killed run, and listen how loud the music is.
    fn follow_volume(&mut self, now: f64, playing: bool) {
        if let Some(v) = self.volume_left.filter(|_| self.player.st.ok)
            && self.d.volume(now).is_some()
        {
            log("restoring Spotify volume left low by the last run");
            self.d.set_volume(now, v);
            self.volume_left = None;
            self.cfg.remove("vol_restore");
            self.cfg.save();
        }
        let react = playing && is_on(&self.cfg, "react") && is_on(&self.cfg, "wave");
        let peak = react.then(|| self.d.peak(now, &["spotify.exe"]));
        self.level.step(now, peak);
    }

    /// Windows' light / dark setting and the wallpaper may have changed.
    fn look_around(&mut self) {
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

    fn choose(&mut self, key: &str, value: &str) {
        self.cfg.set(key, value.into());
        self.cfg.save();
        match key {
            "theme" | "accent" => {
                self.light = is_light(&self.cfg, &self.d);
                self.fade_colors();
            }
            _ => {
                self.colors.stop();
                self.widget.set_look(self.look());
            }
        }
        self.version += 1;
    }

    fn set_scale(&mut self, scale: f64, now: f64) {
        let scale = py_round_to(scale.clamp(SCALE_MIN, SCALE_MAX), 2);
        if (scale - number(&self.cfg, "scale", 0.85)).abs() < 0.001 {
            return;
        }
        self.cfg.set("scale", scale.into());
        self.cfg.save();
        self.transition = None; // made for the old size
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
            self.d.set_alpha(next);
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

    /// Change something big with a cross-fade from the old view to the new one.
    fn change_view(&mut self, now: f64, seconds: f64, change: impl FnOnce(&mut Self)) {
        let old = self.frame.clone();
        change(self);
        if old.data.is_empty() {
            return;
        }
        let (width, h) = self.card();
        let s = self.scale();
        let cap = if self.look().ui == Ui::Shadcn { Style::new(Ui::Shadcn, s).r } else { f64::INFINITY };
        let r = (CARD_R * s).min(cap);
        self.transition = None;
        self.compose(now);
        let (w, h) = (width as usize, h as usize);
        self.transition = Some(Transition::new(&old, h, &self.frame, h, w, (r, r), false, seconds, now));
    }

    /// Show the next picture of a cross-fade; false if there is none.
    fn step_transition(&mut self, now: f64) -> bool {
        let Some(t) = self.transition.take() else { return false };
        let mut painter = Painter::new(Style::new(self.look().ui, self.scale()));
        let (img, done) = t.frame(&mut painter, now);
        if done {
            self.show_frame();
        } else {
            self.d.show(&img, img.h, None);
            self.transition = Some(t);
        }
        true
    }

    fn rows(&self) -> usize {
        self.card().1 as usize + 4
    }

    fn show_frame(&mut self) {
        let rows = self.rows();
        self.d.show(&self.frame, rows, None);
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

    /// Bring self.frame up to date. Returns whether all of it is new, or else a new strip.
    fn compose(&mut self, now: f64) -> (bool, Option<Rgba>) {
        self.volume_shown = self.volume_shown.filter(|(_, until)| now < *until);
        let playing = self.player.playing(now);
        let look = self.look();
        let glass_at = (look.background == Background::Glass).then(|| self.d.position());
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
        let drawn = Drawn {
            look,
            track: (kind, song.title.into(), song.artist.into(), song.album.into()),
            playing,
            shuffle,
            repeat,
            hover: self.hover,
            pressed: self.pressed,
            volume,
            play_r: py_round(self.play_r * 10.0) as i32,
            version: self.version,
            glass_at,
        };
        let whole = self.drawn.as_ref() != Some(&drawn);
        if whole {
            let size = (window_size(self.dpi).0, self.rows());
            if let Some((x, y)) = glass_at {
                let area = Rect { left: x, top: y, right: x + size.0 as i32, bottom: y + size.1 as i32 };
                let behind = self.d.behind(area);
                self.widget.set_glass(behind);
            }
            let view = View {
                track,
                playing,
                shuffle,
                repeat,
                liked: false, // likes need the Spotify account
                can_like: false,
                hover: self.hover,
                pressed: self.pressed,
                volume,
                sleep_min: None,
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
        }
        self.frame.paste(&strip, 0, self.widget.strip_y());
        (whole, Some(strip))
    }

    // ---- mouse

    pub fn event(&mut self, e: Event, now: f64) {
        self.guarded(|app| app.handle(e, now));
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
                }
            }
            Event::Release { x, y } => self.release(x, y, now),
            Event::LostMouse => {
                self.drag_seek = None;
                self.pressed = None;
                self.drop_window();
                self.render(now);
            }
            Event::RightClick { screen } => match self.d.menu(screen, &self.cfg) {
                Some(MenuChoice::Set(key, value)) => {
                    self.choose(key, value);
                    self.render(now);
                }
                Some(MenuChoice::Toggle(key)) => {
                    self.cfg.set(key, (!is_on(&self.cfg, key)).into());
                    self.cfg.save();
                }
                Some(MenuChoice::Quit) => self.quitting = true,
                None => {}
            },
            Event::Wheel { x, y, up, ctrl } => self.wheel(x, y, up, ctrl, now),
            Event::DisplayChange if self.drag_window.is_none() => self.place(),
            Event::DisplayChange => {}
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

    /// The part of the song at this place of the bar.
    fn seek_at(&self, x: i32) -> f64 {
        ((self.logical(x, 0).0 - BAR_X0) / (BAR_X1 - BAR_X0)).clamp(0.0, 1.0)
    }

    fn set_hover(&mut self, hover: Option<Hit>, now: f64) {
        if hover != self.hover {
            self.hover = hover;
            self.d.set_cursor(hover.is_some());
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
        }
        self.render(now);
    }

    fn release(&mut self, x: i32, y: i32, now: f64) {
        if let Some(part) = self.drag_seek.take() {
            self.seek(part * self.player.st.end, now);
        } else if let Some(pressed) = self.pressed.take() {
            if self.hit(x, y) == Some(pressed) {
                self.act(pressed, now);
            }
        } else {
            self.drop_window();
        }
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

    fn wheel(&mut self, x: i32, y: i32, up: bool, ctrl: bool, now: f64) {
        let step = if up { 1.0 } else { -1.0 };
        if ctrl {
            return self.set_scale(number(&self.cfg, "scale", 0.85) + step * SCALE_STEP, now);
        }
        match self.hit(x, y) {
            Some(Hit::Art) => {
                if let Some(v) = self.d.volume(now) {
                    let v = self.d.set_volume(now, py_round((v + step * 0.05) * 100.0) / 100.0);
                    self.volume_shown = Some((py_round(v * 100.0) as u8, now + 1.5));
                    self.render(now);
                }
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
            // the cover will open the song's details once those exist
            Hit::Play | Hit::Open | Hit::Art => self.d.open_spotify(None, None),
            Hit::Prev => self.d.send(Command::Prev),
            Hit::Next => self.d.send(Command::Next),
            Hit::Shuffle => self.d.send(Command::Shuffle(!st.shuffle)),
            // off, the list, this song
            Hit::Repeat => self.d.send(Command::Repeat([2, 0, 1][st.repeat.min(2) as usize])),
            Hit::Artist | Hit::Album => self.open_page(hit),
            Hit::Like | Hit::Seek => {}
        }
    }

    /// The artist's or album's page in Spotify, by searching for it.
    fn open_page(&mut self, hit: Hit) {
        let (Track::Live(song) | Track::Offline(song)) = self.player.track() else { return };
        let query = if hit == Hit::Artist { song.artist.into() } else { format!("{} {}", song.album, song.artist) };
        if !song.title.is_empty() {
            let (uri, web) = search_links(query.trim());
            self.d.open_spotify(Some(&uri), Some(&web));
        }
    }

    /// Before the program ends.
    pub fn quit(&mut self, now: f64) {
        self.stats.save(true);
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
