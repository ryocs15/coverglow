//! Monitors, where the widget sits among the windows, light / dark, and the wallpaper.

use super::startup::read_number;
use crate::draw::image::Rgb;
use crate::draw::painter::glass_crop;
use crate::draw::scale::{Filter, gaussian_blur, resize};
use crate::num::py_round;
use crate::picture::decode_file;
use std::path::PathBuf;
use std::time::SystemTime;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetDC, GetDeviceCaps, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ReleaseDC,
    VREFRESH,
};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Threading::{
    GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, PROCESS_SYSTEM_DPI_AWARE, SetProcessDpiAwareness};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GA_ROOT, GWLP_HWNDPARENT, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetWindowThreadProcessId, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, SPI_GETDESKWALLPAPER,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowLongPtrW, SetWindowPos,
    SystemParametersInfoW, WindowFromPoint,
};
use windows::Win32::UI::Shell::{
    QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetDesktopWindow, GetWindowRect,
};
use windows::core::{BOOL, w};

/// Physical screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Rect {
        Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Monitor {
    pub full: Rect,
    /// Without the taskbar.
    pub work: Rect,
}

/// Tell Windows the app draws at the display's real resolution; returns the display's scale.
pub fn prepare_dpi() -> f64 {
    // SAFETY: plain calls; the first fails harmlessly if it was already set.
    unsafe {
        let _ = SetProcessDpiAwareness(PROCESS_SYSTEM_DPI_AWARE);
        GetDpiForSystem() as f64 / 96.0
    }
}

/// Pictures a second the screen shows; 0 or 1: unknown.
/// shortcut: the main screen's, when somebody has screens with different rates.
pub fn refresh_rate() -> f64 {
    // SAFETY: the screen's own context, given back right away.
    unsafe {
        let screen = GetDC(None);
        let hz = GetDeviceCaps(Some(screen), VREFRESH);
        ReleaseDC(None, screen);
        hz as f64
    }
}

/// Let the program wait to the millisecond, so animations don't stutter: by default Windows' timer
/// ticks every 15.6 ms. Ends with the program.
pub fn exact_timers() {
    let rules = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0, // don't ignore it
    };
    // SAFETY: rules lives through the call and its size is given. Windows 10 doesn't know this rule
    // and refuses it, but always keeps the timer.
    unsafe {
        timeBeginPeriod(1);
        let size = size_of_val(&rules) as u32;
        let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const rules).cast(), size);
    }
}

fn info(monitor: HMONITOR) -> Option<Monitor> {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: mi is a valid MONITORINFO with its size set.
    let ok = unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool();
    ok.then(|| Monitor { full: mi.rcMonitor.into(), work: mi.rcWork.into() })
}

/// The monitor a window is on, or the nearest one.
pub fn monitor_of(hwnd: HWND) -> Monitor {
    // SAFETY: any handle is allowed, also one of a closed window.
    info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }).unwrap_or_default()
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: list is the Vec below, borrowed for the length of EnumDisplayMonitors only.
        let list = unsafe { &mut *(list.0 as *mut Vec<Monitor>) };
        list.extend(info(m));
        true.into()
    }
    let mut list: Vec<Monitor> = Vec::new();
    // SAFETY: add gets a pointer to list, which outlives the call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    list
}

/// A saved window position (on any monitor); moved into the nearest monitor if less than `margin`
/// pixels of the window would show, e.g. because its monitor was unplugged.
pub fn keep_visible((x, y): (i32, i32), (w, h): (i32, i32), margin: i32, all: &[Monitor]) -> (i32, i32) {
    let (left, top, right, bottom) = (x + margin, y + margin, x + w - margin, y + h - margin);
    // how far the window is from a monitor, across and down
    let gap = |m: &Monitor| {
        let across = (m.full.left - right + 1).max(left - m.full.right + 1).max(0) as i64;
        let down = (m.full.top - bottom + 1).max(top - m.full.bottom + 1).max(0) as i64;
        across * across + down * down
    };
    match all.iter().min_by_key(|m| gap(m)) {
        Some(m) if gap(m) > 0 => {
            let a = m.work;
            (x.min(a.right - w).max(a.left), y.min(a.bottom - h).max(a.top))
        }
        _ => (x, y),
    }
}

/// The monitor a point is on, or the nearest one.
pub fn monitor_at((x, y): (i32, i32), all: &[Monitor]) -> Option<Monitor> {
    let off = |m: &&Monitor| {
        let across = (m.full.left - x).max(x - m.full.right + 1).max(0) as i64;
        let down = (m.full.top - y).max(y - m.full.bottom + 1).max(0) as i64;
        across * across + down * down
    };
    all.iter().min_by_key(off).copied()
}

/// The mouse on the screen.
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: p is a valid place for the result.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Is the left or right mouse button down, wherever the mouse is?
pub fn mouse_down() -> bool {
    // SAFETY: plain calls.
    [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

// ---- place among the windows

fn restack(hwnd: HWND, after: HWND) {
    // SAFETY: only the order changes; a closed window gives an error.
    let _ = unsafe { SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

/// Windows owned by Progman (the desktop) aren't hidden by Win+D and stay at the bottom.
pub fn pin_to_desktop(hwnd: HWND) {
    // SAFETY: hwnd is the app's own window; without a desktop window it gets no owner.
    unsafe {
        let desktop = FindWindowW(w!("Progman"), None).unwrap_or_default();
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, desktop.0 as isize);
    }
    restack(hwnd, HWND_NOTOPMOST);
    restack(hwnd, HWND_BOTTOM);
}

pub fn keep_bottom(hwnd: HWND) {
    restack(hwnd, HWND_BOTTOM);
}

pub fn pin_on_top(hwnd: HWND) {
    // SAFETY: as in pin_to_desktop.
    unsafe { SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, 0) };
    restack(hwnd, HWND_TOPMOST);
}

/// The desktop and the taskbars.
fn is_shell(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    // SAFETY: the buffer's length goes with it.
    let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..len]);
    ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&name.as_str())
}

/// Is the area fully behind the foreground window? Catches the common case (a big app window over
/// the widget); a partial overlap counts as visible.
pub fn covered_by_foreground(area: Rect, own: &[HWND]) -> bool {
    let mut r = RECT::default(); // the visible frame, without the invisible resize border
    // SAFETY: r is as large as the size given.
    let window = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() || own.contains(&hwnd) || IsIconic(hwnd).as_bool() || is_shell(hwnd) {
            return false;
        }
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size)
    };
    window.is_ok()
        && r.left <= area.left
        && r.top <= area.top
        && r.right >= area.right
        && r.bottom >= area.bottom
}

/// The window under the mouse if it belongs to this app.
pub fn own_window_at_cursor() -> Option<HWND> {
    let (mut at, mut pid) = (POINT::default(), 0);
    // SAFETY: both are valid places for the results.
    unsafe {
        GetCursorPos(&mut at).ok()?;
        let hwnd = WindowFromPoint(at);
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (pid == std::process::id()).then(|| GetAncestor(hwnd, GA_ROOT))
    }
}

pub fn system_prefers_light() -> bool {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    read_number(key, "AppsUseLightTheme") == Some(1)
}

// ---- wallpaper

/// The wallpaper of one monitor at a quarter of its size, blurred.
pub fn small_wallpaper(src: &Rgb, monitor: Rect, stretch: bool) -> Rgb {
    let (w, h) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
    let (qw, qh) = (w / 4, h / 4);
    let quarter = if stretch {
        resize(src, qw as usize, qh as usize, Filter::Bilinear)
    } else {
        // fill (Windows' default): as large as needed to cover the monitor, the rest cut off
        let scale = (w as f64 / src.w as f64).max(h as f64 / src.h as f64) / 4.0;
        let side = |v: usize| py_round(v as f64 * scale).max(1.0) as usize;
        let img = resize(src, side(src.w), side(src.h), Filter::Bilinear);
        let (x, y) = ((img.w as i32 - qw).div_euclid(2), (img.h as i32 - qh).div_euclid(2));
        img.crop(x, y, x + qw, y + qh)
    };
    gaussian_blur(&quarter, 9.0)
}

/// The part of a small wallpaper behind an area of the screen, full size.
pub fn behind(small: &Rgb, monitor: Rect, area: Rect) -> Rgb {
    let size = |from: i32, to: i32| (to - from).max(0) as usize;
    let (w, h) = (size(area.left, area.right), size(area.top, area.bottom));
    glass_crop(small, (monitor.left, monitor.top), area.left, area.top, w, h)
}

/// The wallpaper file and when it was written.
type File = Option<(PathBuf, SystemTime)>;

fn wallpaper_file() -> File {
    let mut buf = [0u16; 520];
    // SAFETY: buf has the length given in the second argument.
    let _ = unsafe {
        let flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, buf.len() as u32, Some(buf.as_mut_ptr().cast()), flags)
    };
    let set = PathBuf::from(String::from_utf16_lossy(&buf).trim_end_matches('\0'));
    // Windows' own copy, if the file is gone
    let copy = std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"));
    [Some(set), copy].into_iter().flatten().find_map(|p| {
        let m = p.metadata().ok().filter(|m| m.is_file())?;
        Some((p, m.modified().ok()?))
    })
}

#[derive(Default)]
pub struct Wallpaper {
    file: File,
    /// Of the monitor the widget is on; None in it: the file can't be read.
    small: Option<(Rect, Option<Rgb>)>,
    /// The last piece of it.
    piece: Option<(Rect, Rgb)>,
}

impl Wallpaper {
    /// Has the user chosen another wallpaper since the last look?
    pub fn changed(&mut self) -> bool {
        let file = wallpaper_file();
        let changed = file != self.file;
        if changed {
            (self.file, self.small, self.piece) = (file, None, None);
        }
        changed
    }

    /// The blurred wallpaper behind an area of a monitor; None without one.
    pub fn behind(&mut self, monitor: Rect, area: Rect) -> Option<Rgb> {
        if self.file.is_none() {
            self.changed();
        }
        if self.small.as_ref().is_none_or(|(of, _)| *of != monitor) {
            let stretch = super::startup::read(r"Control Panel\Desktop", "WallpaperStyle").as_deref() == Some("2");
            let picture = self.file.as_ref().and_then(|(path, _)| decode_file(path));
            self.piece = None;
            self.small = Some((monitor, picture.map(|p| small_wallpaper(&p, monitor, stretch))));
        }
        let small = self.small.as_ref()?.1.as_ref()?;
        if self.piece.as_ref().is_none_or(|(of, _)| *of != area) {
            self.piece = Some((area, behind(small, monitor, area)));
        }
        self.piece.as_ref().map(|(_, piece)| piece.clone())
    }
}

// ---- toasts

/// Top left corner of a w x h window in a corner ("br", "tr", "bl", "tl") of an area.
pub fn toast_xy(area: Rect, w: i32, h: i32, corner: &str, margin: i32) -> (i32, i32) {
    let (top, left) = (matches!(corner, "tr" | "tl"), matches!(corner, "bl" | "tl"));
    let x = if left { area.left + margin } else { area.right - w - margin };
    let y = if top { area.top + margin } else { area.bottom - h - margin };
    (x, y)
}

/// The mouse pointer, None while it is hidden (e.g. by a game).
pub fn visible_cursor() -> Option<(i32, i32)> {
    let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: ci is valid and has its size set.
    let ok = unsafe { GetCursorInfo(&mut ci) }.is_ok() && ci.flags == CURSOR_SHOWING;
    ok.then_some((ci.ptScreenPos.x, ci.ptScreenPos.y))
}

/// Nothing but the desktop or the taskbar is in front.
pub fn desktop_in_front() -> bool {
    // SAFETY: plain call.
    let hwnd = unsafe { GetForegroundWindow() };
    hwnd.is_invalid() || is_shell(hwnd)
}

/// Work area of the monitor the user is on: that of the window in front, else the widget's.
pub fn front_area(widget: (i32, i32), own: &[HWND]) -> Rect {
    // SAFETY: plain call.
    let front = unsafe { GetForegroundWindow() };
    let elsewhere = front.is_invalid() || own.contains(&front) || is_shell(front);
    if elsewhere { monitor_at(widget, &monitors()).unwrap_or_default() } else { monitor_of(front) }.work
}

/// The monitor a fullscreen program (game, film, presentation) covers: Windows says so, or the
/// window in front covers at least 97% of it (borderless games open 1 px smaller).
pub fn fullscreen(own: &[HWND]) -> Option<Rect> {
    // SAFETY: plain calls; r is a valid place for the result.
    let (state, front, r) = unsafe {
        let state = SHQueryUserNotificationState().unwrap_or(QUNS_ACCEPTS_NOTIFICATIONS);
        let front = GetForegroundWindow();
        let mut r = RECT::default();
        let _ = GetWindowRect(front, &mut r);
        (state, front, r)
    };
    let surely = state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE;
    if front.is_invalid() || own.contains(&front) || is_shell(front) {
        // SAFETY: plain call.
        return surely.then(|| monitor_of(unsafe { GetDesktopWindow() }).full);
    }
    let m = monitor_of(front).full;
    let across = (r.right.min(m.right) - r.left.max(m.left)).max(0) as f64;
    let down = (r.bottom.min(m.bottom) - r.top.max(m.top)).max(0) as f64;
    let whole = (m.right - m.left) as f64 * (m.bottom - m.top) as f64;
    (surely || state == QUNS_BUSY || across * down >= 0.97 * whole).then_some(m)
}
