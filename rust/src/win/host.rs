//! The real desktop behind the app: its window, Spotify, the volume mixer and the wallpaper.

use super::desktop::{self, Monitor, Rect, Wallpaper};
use super::spotify;
use super::window::{Kind, LayeredWindow, next_event};
use crate::app::{App, Desktop, Pane, window_size};
use crate::draw::image::{Rgb, Rgba};
use crate::log::monotonic;
use crate::media::{Command, Media};
use crate::player::TrackState;
use crate::volume::{AppVolume, CoreAudio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::Result;

pub struct Host {
    window: LayeredWindow,
    menu: Option<LayeredWindow>,
    media: Media,
    volume: AppVolume<CoreAudio>,
    wallpaper: Wallpaper,
}

impl Host {
    pub fn new(media: Media, dpi: f64) -> Result<Host> {
        let (w, h) = window_size(dpi);
        let window = LayeredWindow::new("Coverglow", Kind::Desktop, w, h)?;
        Ok(Host { window, menu: None, media, volume: AppVolume::new(CoreAudio), wallpaper: Wallpaper::default() })
    }
}

impl Host {
    /// (tests)
    pub fn menu_closed(&self) -> bool {
        self.menu.is_none()
    }

    /// Is there a picture in the window? (tests)
    pub fn drawn_something(&mut self) -> bool {
        self.window.pixels().iter().any(|v| *v != 0)
    }
}

impl Host {
    fn pane(&mut self, pane: Pane) -> Option<&mut LayeredWindow> {
        match pane {
            Pane::Widget => Some(&mut self.window),
            Pane::Menu => self.menu.as_mut(),
        }
    }
}

/// Run the app until the user quits it.
pub fn run(app: &mut App<Host>) {
    while !app.quitting() {
        step(app);
    }
    app.quit(monotonic());
}

/// Run it for a while (tests).
pub fn run_until(app: &mut App<Host>, until: Instant) {
    while !app.quitting() && Instant::now() < until {
        step(app);
    }
}

/// Wait for the next event or the next thing to do.
fn step(app: &mut App<Host>) {
    let wait = (app.due() - monotonic()).max(0.0);
    if let Some((hwnd, e)) = next_event(Instant::now() + Duration::from_secs_f64(wait)) {
        let pane = if hwnd == app.host().window.hwnd() { Pane::Widget } else { Pane::Menu };
        app.event(pane, e, monotonic());
    }
    let now = monotonic();
    if app.due() <= now {
        app.wake(now);
    }
}

impl Desktop for Host {
    fn show(&mut self, pane: Pane, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>) {
        if let Some(w) = self.pane(pane) {
            w.show(img, rows, move_to);
        }
    }

    fn show_part(&mut self, img: &Rgba, x: i32, y: i32) {
        self.window.show_part(img, x, y);
    }

    fn alpha(&self) -> u8 {
        self.window.alpha
    }

    fn set_alpha(&mut self, pane: Pane, alpha: u8) {
        if let Some(w) = self.pane(pane) {
            w.alpha = alpha;
            w.apply_alpha();
        }
    }

    fn position(&self) -> (i32, i32) {
        self.window.position()
    }

    fn move_to(&mut self, x: i32, y: i32) {
        self.window.move_to(x, y);
    }

    fn set_cursor(&mut self, pane: Pane, hand: bool) {
        if let Some(w) = self.pane(pane) {
            w.set_cursor(hand);
        }
    }

    fn pin(&mut self, on_top: bool) {
        let pin = if on_top { desktop::pin_on_top } else { desktop::pin_to_desktop };
        pin(self.window.hwnd());
    }

    fn keep_bottom(&mut self) {
        desktop::keep_bottom(self.window.hwnd());
    }

    fn monitors(&self) -> Vec<Monitor> {
        let mut all = desktop::monitors();
        all.sort_by_key(|m| (m.full.left, m.full.top) != (0, 0)); // the primary one starts at 0, 0
        all
    }

    fn mouse_on_app(&self) -> bool {
        desktop::own_window_at_cursor().is_some()
    }

    fn covered(&self, area: Rect) -> bool {
        desktop::covered_by_foreground(area, &[self.window.hwnd()])
    }

    fn open_menu(&mut self, (w, h): (usize, usize)) {
        self.menu = LayeredWindow::new("CoverglowMenu", Kind::Popup, w, h).ok();
        if let Some(menu) = &mut self.menu {
            menu.alpha = 0; // it fades in
            menu.focus();
        }
    }

    fn close_menu(&mut self) {
        self.menu = None;
    }

    fn menu_has_focus(&self) -> bool {
        self.menu.as_ref().is_some_and(LayeredWindow::has_focus)
    }

    fn cursor(&self) -> (i32, i32) {
        desktop::cursor()
    }

    fn mouse_down(&self) -> bool {
        desktop::mouse_down()
    }

    fn utc(&self) -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
    }

    fn song(&mut self) -> TrackState {
        self.media.snapshot()
    }

    fn send(&mut self, c: Command) {
        self.media.send(c);
    }

    fn volume(&mut self, now: f64) -> Option<f64> {
        self.volume.get(now)
    }

    fn set_volume(&mut self, now: f64, v: f64) -> f64 {
        self.volume.set(now, v)
    }

    fn peak(&mut self, now: f64, names: &[&str]) -> f64 {
        self.volume.peak(now, names)
    }

    fn open_spotify(&mut self, uri: Option<&str>, web_url: Option<&str>) {
        spotify::open_spotify(uri, web_url);
    }

    fn prefers_light(&self) -> bool {
        desktop::system_prefers_light()
    }

    fn wallpaper_changed(&mut self) -> bool {
        self.wallpaper.changed()
    }

    fn behind(&mut self, area: Rect) -> Option<Rgb> {
        let middle = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        let monitor = desktop::monitor_at(middle, &desktop::monitors())?;
        self.wallpaper.behind(monitor.full, area)
    }
}
