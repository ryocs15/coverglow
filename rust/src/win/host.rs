//! The real desktop behind the app: its window, Spotify, the volume mixer and the wallpaper.

use super::desktop::{self, Monitor, Rect, Wallpaper};
use super::{clipboard, hotkeys, spotify, startup};
use super::ask::{self, Answer, Ask};
use super::dialog::DialogWindow;
use crate::job::Job;
use crate::dialog::{Field, Kind as DialogKind};
use super::window::{Kind, LayeredWindow, next_event};
use crate::app::{App, Desktop, Installed, Pane, window_size};
use crate::update::{INSTALL_KEY, is_per_user};
use crate::draw::image::{Rgb, Rgba};
use crate::log::{log, monotonic};
use crate::media::{Command, Media};
use crate::palette::Rgb as Color;
use crate::picture::write_png;
use crate::player::TrackState;
use crate::sound::Clock;
use crate::volume::{AppVolume, CoreAudio};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::DETACHED_PROCESS;
use windows::core::Result;

pub struct Host {
    window: LayeredWindow,
    menu: Option<LayeredWindow>,
    /// Made with the first toast, then kept.
    toast: Option<LayeredWindow>,
    dialogs: Vec<(DialogKind, DialogWindow)>,
    media: Media,
    volume: AppVolume<CoreAudio>,
    wallpaper: Wallpaper,
    question: Option<Job<Answer>>,
}

impl Host {
    pub fn new(media: Media, dpi: f64) -> Result<Host> {
        let (w, h) = window_size(dpi);
        let window = LayeredWindow::new("Coverglow", Kind::Desktop, w, h)?;
        Ok(Host { window, menu: None, toast: None, dialogs: Vec::new(), media, volume: AppVolume::new(CoreAudio), wallpaper: Wallpaper::default(), question: None })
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
            Pane::Toast => self.toast.as_mut(),
            Pane::Dialog(_) => None, // not a layered one
        }
    }

    fn windows(&self) -> impl Iterator<Item = (Pane, HWND)> {
        let others = [(Pane::Menu, &self.menu), (Pane::Toast, &self.toast)];
        let others = others.into_iter().filter_map(|(pane, w)| Some((pane, w.as_ref()?.hwnd())));
        let dialog = self.dialogs.iter().map(|(kind, w)| (Pane::Dialog(*kind), w.hwnd()));
        [(Pane::Widget, self.window.hwnd())].into_iter().chain(others).chain(dialog)
    }

    fn dialog(&mut self, kind: DialogKind) -> Option<&mut DialogWindow> {
        self.dialogs.iter_mut().find(|(k, _)| *k == kind).map(|(_, w)| w)
    }

    fn own(&self) -> Vec<HWND> {
        self.windows().map(|(_, hwnd)| hwnd).collect()
    }

    fn pane_of(&self, hwnd: HWND) -> Option<Pane> {
        self.windows().find(|(_, own)| *own == hwnd).map(|(pane, _)| pane)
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
    if let Some((hwnd, e)) = next_event(Instant::now() + Duration::from_secs_f64(wait))
        && let Some(pane) = app.host().pane_of(hwnd)
    {
        app.event(pane, e, monotonic());
    }
    let now = monotonic();
    if app.due() <= now {
        app.wake(now);
    }
}

impl Desktop for Host {
    fn show(&mut self, pane: Pane, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>) {
        if pane == Pane::Toast && self.toast.is_none() {
            self.toast = LayeredWindow::new("CoverglowToast", Kind::Overlay, img.w, img.h).ok();
            self.set_alpha(pane, 0); // it fades in
        }
        if let Pane::Dialog(kind) = pane {
            self.dialog(kind).into_iter().for_each(|w| w.show(img));
        } else if let Some(w) = self.pane(pane) {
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
        if let Pane::Dialog(kind) = pane {
            self.dialog(kind).into_iter().for_each(|w| w.set_cursor(hand));
        } else if let Some(w) = self.pane(pane) {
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

    fn pane_at_cursor(&self) -> Option<Pane> {
        self.pane_of(desktop::own_window_at_cursor()?)
    }

    fn place_toast(&mut self, at: (i32, i32)) {
        if let Some(w) = &self.toast {
            w.raise_to(at);
        }
    }

    fn click_through(&mut self, on: bool) {
        if let Some(w) = &self.toast {
            w.click_through(on);
        }
    }

    fn visible_cursor(&self) -> Option<(i32, i32)> {
        desktop::visible_cursor()
    }

    fn fullscreen(&self) -> Option<Rect> {
        desktop::fullscreen(&self.own())
    }

    fn front_area(&self) -> Rect {
        desktop::front_area(self.window.hwnd(), &self.own())
    }

    fn desktop_in_front(&self) -> bool {
        desktop::desktop_in_front()
    }

    fn clock(&self) -> Clock {
        let now = chrono::Local::now();
        Clock { time: now.format("%H:%M").to_string(), day: chrono::Datelike::ordinal(&now) }
    }

    fn sounding(&mut self, now: f64) -> Vec<String> {
        self.volume.programs(now)
    }

    fn set_shortcuts(&mut self, on: bool) {
        let set = if on { hotkeys::register_all } else { hotkeys::unregister_all };
        set(self.window.hwnd());
    }

    fn copy_text(&mut self, text: &str) -> bool {
        clipboard::copy_text(text)
    }

    fn copy_picture(&mut self, img: &Rgb) -> bool {
        clipboard::copy_picture(img)
    }

    fn save_card(&mut self, name: &str, img: &Rgb) -> bool {
        let Some(home) = std::env::var_os("USERPROFILE") else { return false };
        let folder = Path::new(&home).join("Pictures").join("Coverglow");
        let saved = std::fs::create_dir_all(&folder)
            .and_then(|()| write_png(&folder.join(format!("{name}.png")), img));
        saved.map_err(|e| log(&format!("could not save card: {e}"))).is_ok()
    }

    fn covered(&self, area: Rect) -> bool {
        desktop::covered_by_foreground(area, &self.own())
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

    fn open_dialog(&mut self, kind: DialogKind, title: &str, size: (usize, usize), colors: (Color, Color)) -> bool {
        match DialogWindow::new(title, size, colors) {
            Ok(w) => self.dialogs.push((kind, w)),
            Err(e) => {
                log(&format!("could not open a window: {e:?}"));
                return false;
            }
        }
        true
    }

    fn raise_dialog(&mut self, kind: DialogKind) {
        self.dialog(kind).into_iter().for_each(|w| w.focus());
    }

    fn close_dialog(&mut self, kind: DialogKind) {
        self.dialogs.retain(|(k, _)| *k != kind);
    }

    fn place_field(&mut self, kind: DialogKind, field: &Field, text: &str) {
        if let Some(Err(e)) = self.dialog(kind).map(|w| w.place_field(field, text)) {
            log(&format!("could not make a text field: {e:?}"));
        }
    }

    fn field_text(&mut self, kind: DialogKind) -> String {
        self.dialog(kind).map(|w| w.field_text()).unwrap_or_default()
    }

    fn focus_field(&mut self, kind: DialogKind, on: bool) {
        self.dialog(kind).into_iter().for_each(|w| w.focus_field(on));
    }

    fn ask(&mut self, question: Ask) {
        // over its window, which is always on top and would hide it; the widget lies below everything
        let over = matches!(question, Ask::SaveFile { .. }).then_some(DialogKind::Recap);
        let over = over.and_then(|kind| self.dialog(kind)).map(|w| w.hwnd());
        self.question = Some(ask::start(question, over));
    }

    fn raise_question(&mut self) {
        ask::raise();
    }

    fn answer(&mut self) -> Option<Answer> {
        let answer = self.question.as_ref()?.take()?;
        self.question = None;
        Some(answer.unwrap_or(Answer::No))
    }

    fn installed(&self) -> Option<Installed> {
        let exe = std::env::current_exe().ok().filter(|_| cfg!(feature = "real-data"))?;
        let folder = exe.parent()?.to_path_buf();
        let (local, noted) = (std::env::var("LOCALAPPDATA").ok(), startup::read(INSTALL_KEY, "InstallLocation"));
        let per_user = is_per_user(&folder.to_string_lossy(), local.as_deref(), noted.as_deref());
        Some(Installed { folder, per_user })
    }

    fn run_installer(&mut self, args: &[String]) -> std::io::Result<()> {
        let mut command = std::process::Command::new(&args[0]);
        command.args(&args[1..]).creation_flags(DETACHED_PROCESS.0).spawn().map(|_| ())
    }

    fn startup(&self) -> bool {
        startup::read(startup::RUN_KEY, "Coverglow").is_some()
    }

    fn set_startup(&mut self, on: bool) {
        if cfg!(feature = "real-data")
            && let Ok(exe) = std::env::current_exe()
        {
            startup::set(startup::RUN_KEY, on, &format!("\"{}\"", exe.display()));
        }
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

    fn open_url(&mut self, url: &str) {
        spotify::open_url(url);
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
