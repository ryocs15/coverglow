//! The real desktop behind the app: its window, Spotify, the volume mixer and the wallpaper.

use super::desktop::{self, Monitor, Rect, Wallpaper};
use super::spotify;
use super::window::{LayeredWindow, next_event};
use crate::app::{App, Desktop, MenuChoice, window_size};
use crate::config::Config;
use crate::draw::image::{Rgb, Rgba};
use crate::lang::t;
use crate::log::monotonic;
use crate::media::{Command, Media};
use crate::player::TrackState;
use crate::volume::{AppVolume, CoreAudio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW,
    SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu, WM_NULL,
};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::core::{HSTRING, Result};

pub struct Host {
    window: LayeredWindow,
    media: Media,
    volume: AppVolume<CoreAudio>,
    wallpaper: Wallpaper,
}

impl Host {
    pub fn new(media: Media, dpi: f64) -> Result<Host> {
        let (w, h) = window_size(dpi);
        let window = LayeredWindow::new("Coverglow", w, h)?;
        Ok(Host { window, media, volume: AppVolume::new(CoreAudio), wallpaper: Wallpaper::default() })
    }
}

impl Host {
    /// Is there a picture in the window? (tests)
    pub fn drawn_something(&mut self) -> bool {
        self.window.pixels().iter().any(|v| *v != 0)
    }
}

/// Run the app until the user quits it, or until the time is up (tests).
pub fn run(app: &mut App<Host>, until: Option<Instant>) {
    while !app.quitting() && until.is_none_or(|t| Instant::now() < t) {
        let wait = (app.due() - monotonic()).max(0.0);
        if let Some((_, e)) = next_event(Instant::now() + Duration::from_secs_f64(wait)) {
            app.event(e, monotonic());
        }
        let now = monotonic();
        if app.due() <= now {
            app.wake(now);
        }
    }
    app.quit(monotonic());
}

/// Settings in the plain menu: key, its title, values with their names. Names are keys of the
/// text tables or, for the designs, the names themselves.
type Setting = (&'static str, &'static str, [(&'static str, &'static str); 3]);
const MENU: [Setting; 3] = [
    ("ui", "m_ui", [("material", "Material You"), ("shadcn", "shadcn/ui"), ("neu", "Neumorphic")]),
    ("theme", "m_theme", [("system", "th_system"), ("dark", "th_dark"), ("light", "th_light")]),
    ("bg", "m_bg", [("solid", "bg_solid"), ("glass", "bg_glass"), ("clear", "bg_clear")]),
];

impl Desktop for Host {
    fn show(&mut self, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>) {
        self.window.show(img, rows, move_to);
    }

    fn show_part(&mut self, img: &Rgba, x: i32, y: i32) {
        self.window.show_part(img, x, y);
    }

    fn alpha(&self) -> u8 {
        self.window.alpha
    }

    fn set_alpha(&mut self, alpha: u8) {
        self.window.alpha = alpha;
        self.window.apply_alpha();
    }

    fn position(&self) -> (i32, i32) {
        self.window.position()
    }

    fn move_to(&mut self, x: i32, y: i32) {
        self.window.move_to(x, y);
    }

    fn set_cursor(&mut self, hand: bool) {
        self.window.set_cursor(hand);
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

    // shortcut: a plain Windows menu, until the app's own menu is ported (stage 5)
    fn menu(&mut self, (x, y): (i32, i32), cfg: &Config) -> Option<MenuChoice> {
        let mut choices = vec![None]; // by number; 0 is "nothing chosen"
        // SAFETY: the menu is made, shown and destroyed here; strings live through each call.
        let chosen = unsafe {
            let menu = CreatePopupMenu().ok()?;
            let add = |menu: HMENU, flags, id: usize, text: &str| {
                let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text));
            };
            for (key, title, values) in MENU {
                add(menu, MF_STRING | MF_GRAYED, 0, &t(title, &[]));
                for (value, name) in values {
                    let on = cfg.get(key) == Some(value.into());
                    let flags = if on { MF_STRING | MF_CHECKED } else { MF_STRING };
                    add(menu, flags, choices.len(), &t(name, &[]));
                    choices.push(Some(MenuChoice::Set(key, value)));
                }
                add(menu, MF_SEPARATOR, 0, "");
            }
            let locked = cfg.get("locked") == Some(true.into());
            let flags = if locked { MF_STRING | MF_CHECKED } else { MF_STRING };
            add(menu, flags, choices.len(), &t("m_lock", &[]));
            choices.push(Some(MenuChoice::Toggle("locked")));
            add(menu, MF_STRING, choices.len(), &t("m_close", &[]));
            choices.push(Some(MenuChoice::Quit));
            // without these two a click elsewhere wouldn't close it
            let hwnd = self.window.hwnd();
            let _ = SetForegroundWindow(hwnd);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, x, y, None, hwnd, None);
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            chosen
        };
        choices.get(chosen.0 as usize).copied().flatten()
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
        self.wallpaper.behind(desktop::monitor_of(self.window.hwnd()).full, area)
    }
}
