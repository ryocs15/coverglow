//! A window without a frame whose pixels can be see-through (UpdateLayeredWindowIndirect), and the
//! mouse on it. Fully transparent pixels let clicks through to what is behind.

use crate::draw::image::Rgba;
use crate::log::log_error;
use crate::win::hotkeys::{Keys, Shortcut, by_id};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::time::Instant;
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, ClientToScreen, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, ReleaseDC, ScreenToClient,
    SelectObject, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_MENU, GetKeyState, VK_RETURN, VK_DOWN, VK_NEXT, VK_PRIOR, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CreateWindowExW, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, SetForegroundWindow, WA_INACTIVE,
    HWND_TOPMOST, SWP_SHOWWINDOW, SetWindowLongPtrW, WM_ACTIVATE, WM_HOTKEY, WM_KEYDOWN, WM_SYSCHAR, WM_SYSKEYDOWN, WM_PAINT, LoadIconW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowRect, HTCLIENT, IDC_ARROW,
    IDC_HAND, LoadCursorW, MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SetCursor, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
    UpdateLayeredWindowIndirect, WM_CAPTURECHANGED, WM_CLOSE, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

/// x, y: physical pixels in the window; screen: on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Move { x: i32, y: i32, screen: (i32, i32) },
    /// Left button. Until its Release every mouse event comes here, also from outside the window.
    Press { x: i32, y: i32, screen: (i32, i32) },
    Release { x: i32, y: i32 },
    /// Instead of the second Press.
    DoubleClick { x: i32, y: i32, screen: (i32, i32) },
    RightClick { screen: (i32, i32) },
    Wheel { x: i32, y: i32, up: bool, ctrl: bool },
    Leave,
    /// Something else took the mouse while the button was down; there will be no Release.
    LostMouse,
    Key(Key),
    /// Keys that can be a shortcut. Some of them (arrows) come as Key too.
    Keys(Keys),
    Shortcut(Shortcut),
    /// The text in a dialog's field changed.
    Typed,
    /// A dialog's field has the keyboard now, or no longer.
    FieldFocus(bool),
    /// Another window has the keyboard now.
    FocusLost,
    /// Monitors, resolution or taskbar changed.
    DisplayChange,
    /// A dialog has to be drawn again.
    Paint,
    Close,
    /// Windows wants to shut down; the program may be ended right after this.
    SessionEnds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Escape,
    Back,
    Enter,
    Space,
    /// back: with Shift.
    Tab { back: bool },
    Up,
    Down,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Never takes the keyboard.
    Desktop,
    /// Above everything, takes the keyboard while it is open.
    Popup,
    /// Above everything, never takes the keyboard.
    Overlay,
}

#[derive(Default)]
struct Mouse {
    /// Windows will tell when it leaves.
    inside: bool,
    /// The left button went down here and is still down.
    held: bool,
    hand: bool,
    /// Turned so far on the way to the next step of the wheel; a step is 120.
    wheel: i32,
    /// Where the picture starts in its window; events count from there.
    top: i32,
}

thread_local! {
    static EVENTS: RefCell<VecDeque<(HWND, Event)>> = RefCell::default();
    static MICE: RefCell<HashMap<isize, Mouse>> = RefCell::default();
}

fn mouse<T>(hwnd: HWND, f: impl FnOnce(&mut Mouse) -> T) -> T {
    MICE.with_borrow_mut(|mice| f(mice.entry(hwnd.0 as isize).or_default()))
}

pub(super) fn push(hwnd: HWND, e: Event) {
    EVENTS.with_borrow_mut(|q| q.push_back((hwnd, e)));
}

pub(super) unsafe extern "system" fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let send = |e| push(hwnd, e);
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let on_screen = || {
        let mut p = POINT { x, y };
        // SAFETY: p is a valid place for the result.
        let _ = unsafe { ClientToScreen(hwnd, &mut p) };
        (p.x, p.y)
    };
    let y = y - mouse(hwnd, |m| m.top);
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        // SAFETY: plain call.
        let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
        let keys = Keys::new(held(VK_CONTROL), held(VK_MENU), held(VK_SHIFT), wp.0 as u16);
        keys.into_iter().for_each(|k| send(Event::Keys(k)));
    }
    // SAFETY (all calls below): hwnd is the window this message is for.
    match msg {
        WM_MOUSEMOVE => {
            if !mouse(hwnd, |m| std::mem::replace(&mut m.inside, true)) {
                let size = size_of::<TRACKMOUSEEVENT>() as u32;
                let mut t = TRACKMOUSEEVENT { cbSize: size, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut t) };
            }
            send(Event::Move { x, y, screen: on_screen() });
        }
        WM_MOUSELEAVE => {
            mouse(hwnd, |m| m.inside = false);
            send(Event::Leave);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            mouse(hwnd, |m| m.held = true);
            unsafe { SetCapture(hwnd) };
            let screen = on_screen();
            send(if msg == WM_LBUTTONDOWN {
                Event::Press { x, y, screen }
            } else {
                Event::DoubleClick { x, y, screen }
            });
        }
        WM_LBUTTONUP => {
            if mouse(hwnd, |m| std::mem::take(&mut m.held)) {
                let _ = unsafe { ReleaseCapture() };
                send(Event::Release { x, y });
            }
        }
        WM_CAPTURECHANGED => {
            if mouse(hwnd, |m| std::mem::take(&mut m.held)) {
                send(Event::LostMouse);
            }
        }
        WM_RBUTTONUP => send(Event::RightClick { screen: on_screen() }),
        WM_MOUSEWHEEL => {
            const CTRL: usize = 8;
            let mut p = POINT { x, y }; // the only one given in screen coordinates
            let _ = unsafe { ScreenToClient(hwnd, &mut p) };
            let turned = (wp.0 >> 16) as i16 as i32;
            // touchpads send a step in many small parts
            let steps = mouse(hwnd, |m| {
                m.wheel = if m.wheel.signum() == -turned.signum() { turned } else { m.wheel + turned };
                let steps = m.wheel / 120;
                m.wheel %= 120;
                steps
            });
            for _ in 0..steps.abs() {
                send(Event::Wheel { x: p.x, y: p.y, up: steps > 0, ctrl: wp.0 & CTRL != 0 });
            }
        }
        // not for a text field in it, which has its own
        WM_SETCURSOR if lp.0 as u16 as u32 == HTCLIENT && wp.0 == hwnd.0 as usize => {
            point_with(mouse(hwnd, |m| m.hand));
            return LRESULT(1);
        }
        WM_MOUSEACTIVATE if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_NOACTIVATE.0 != 0 => {
            return LRESULT(MA_NOACTIVATE as isize); // the app in front stays there
        }
        WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => send(Event::Key(Key::Escape)),
        WM_KEYDOWN if wp.0 as u16 == VK_BACK.0 => send(Event::Key(Key::Back)),
        WM_KEYDOWN if wp.0 as u16 == VK_RETURN.0 => send(Event::Key(Key::Enter)),
        WM_KEYDOWN if wp.0 as u16 == VK_SPACE.0 => send(Event::Key(Key::Space)),
        WM_KEYDOWN if wp.0 as u16 == VK_UP.0 => send(Event::Key(Key::Up)),
        WM_KEYDOWN if wp.0 as u16 == VK_DOWN.0 => send(Event::Key(Key::Down)),
        WM_KEYDOWN if wp.0 as u16 == VK_PRIOR.0 => send(Event::Key(Key::PageUp)),
        WM_KEYDOWN if wp.0 as u16 == VK_NEXT.0 => send(Event::Key(Key::PageDown)),
        WM_KEYDOWN if wp.0 as u16 == VK_TAB.0 => {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            send(Event::Key(Key::Tab { back }));
        }
        // Alt and a letter: Windows would look for it in a menu bar and beep (Alt+Space is the window's menu)
        WM_SYSCHAR if wp.0 != VK_SPACE.0 as usize => {}
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            send(Event::Paint);
        }
        WM_HOTKEY => by_id(wp.0).into_iter().for_each(|s| send(Event::Shortcut(s))),
        WM_ACTIVATE if wp.0 as u16 as u32 == WA_INACTIVE => send(Event::FocusLost),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => send(Event::DisplayChange),
        WM_CLOSE => send(Event::Close),
        // the event is handled before the next message, the one after which Windows ends the program
        WM_QUERYENDSESSION => {
            send(Event::SessionEnds);
            return LRESULT(1); // it may
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

fn point_with(hand: bool) {
    // SAFETY: Windows' own cursors, which are never freed.
    unsafe {
        let cursor = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW });
        SetCursor(cursor.ok());
    }
}

/// Handle this thread's messages until one becomes an event, or until the time is up (None).
pub fn next_event(until: Instant) -> Option<(HWND, Event)> {
    loop {
        if let Some(e) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
            return Some(e);
        }
        let mut msg = MSG::default();
        // SAFETY: msg is a valid place for the message; handle() doesn't unwind (it only queues).
        unsafe {
            if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
        }
        if EVENTS.with_borrow(|q| !q.is_empty()) {
            continue; // PeekMessage also delivers sent messages, without telling
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let ms = left.as_micros().div_ceil(1000).min(60_000) as u32;
        // SAFETY: no handles are passed.
        unsafe { MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
}

/// Make a window class, unless it exists. Its icon is the program's, if it has one.
pub(super) fn register(class: &HSTRING, handle: Handler) -> Result<()> {
    // SAFETY: every pointer is to a live local; Windows copies them.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let wanted = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(handle),
            hInstance: module.into(),
            hIcon: LoadIconW(Some(module.into()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        if RegisterClassExW(&wanted) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_win32());
        }
    }
    Ok(())
}

type Handler = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// A hand while the mouse is on something clickable, else the arrow.
pub(super) fn set_cursor(hwnd: HWND, hand: bool) {
    if mouse(hwnd, |m| std::mem::replace(&mut m.hand, hand)) != hand {
        point_with(hand);
    }
}

/// The window is gone: nothing more about it.
pub(super) fn forget(hwnd: HWND) {
    MICE.with_borrow_mut(|m| m.remove(&(hwnd.0 as isize)));
    EVENTS.with_borrow_mut(|q| q.retain(|(h, _)| *h != hwnd));
}

/// The window is twice as high as its largest picture, with the picture somewhere in it: one that
/// gets higher or lower moves inside. Windows shows a move of the window itself one frame apart
/// from the new picture, which flickers.
pub struct LayeredWindow {
    hwnd: HWND,
    w: usize,
    /// Height of the largest picture.
    h: usize,
    /// The row of the window in which the picture starts.
    top: usize,
    /// Opacity of the whole window; takes effect with the next drawing.
    pub alpha: u8,
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    /// The bitmap's w * 2h * 4 bytes.
    bits: *mut u8,
    /// Rows from top on that hold a picture; all others are empty.
    used: usize,
}

impl LayeredWindow {
    /// Off the screen until it is moved; not in the taskbar or Alt+Tab.
    pub fn new(class: &str, kind: Kind, w: usize, h: usize) -> Result<LayeredWindow> {
        let class = HSTRING::from(class);
        register(&class, handle)?;
        // SAFETY: every pointer is to a live local; on an error Drop frees what exists so far
        // (its calls ignore empty handles).
        unsafe {
            let special = match kind {
                Kind::Desktop => WS_EX_NOACTIVATE,
                Kind::Popup => WS_EX_TOPMOST,
                Kind::Overlay => WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            };
            let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | special;
            let (x, y, wide, high) = (-30000, -30000, w as i32, 2 * h as i32);
            let hwnd =
                CreateWindowExW(style, &class, w!("Coverglow"), WS_POPUP, x, y, wide, high, None, None, None, None)?;
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let mut window = LayeredWindow {
                hwnd,
                w,
                h,
                top: 0,
                alpha: 255,
                screen,
                memory,
                bitmap: HBITMAP::default(),
                bits: std::ptr::null_mut(),
                used: 0,
            };
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: wide,
                biHeight: -high, // rows from the top
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
            let mut bits: *mut c_void = std::ptr::null_mut();
            window.bitmap = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            window.bits = bits.cast();
            SelectObject(memory, window.bitmap.into());
            window.set_top(h);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(window)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn set_top(&mut self, top: usize) {
        self.top = top;
        mouse(self.hwnd, |m| m.top = top as i32);
    }

    /// Where the picture is on the screen.
    pub fn position(&self) -> (i32, i32) {
        let mut r = RECT::default();
        // SAFETY: r is a valid place for the result.
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        (r.left, r.top + self.top as i32)
    }

    pub fn move_to(&self, x: i32, y: i32) {
        let y = y - self.top as i32;
        // SAFETY: our own window.
        let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER) };
    }

    /// Move it and bring it in front of everything (again).
    pub fn raise_to(&self, (x, y): (i32, i32)) {
        let y = y - self.top as i32;
        let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        // SAFETY: our own window.
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, 0, 0, flags) };
    }

    /// Let the mouse reach what is behind the window.
    pub fn click_through(&self, on: bool) {
        // SAFETY: our own window; only this one style changes.
        unsafe {
            let old = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT.0 as isize;
            let new = if on { old | through } else { old & !through };
            if new != old {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new);
            }
        }
    }

    /// Give this window the keyboard.
    pub fn focus(&self) {
        // SAFETY: our own window; Windows may refuse, then the mouse still works.
        let _ = unsafe { SetForegroundWindow(self.hwnd) };
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: plain call.
        unsafe { GetForegroundWindow() == self.hwnd }
    }

    /// A hand while the mouse is on something clickable, else the arrow.
    pub fn set_cursor(&self, hand: bool) {
        set_cursor(self.hwnd, hand);
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the bitmap has w * 2h pixels of 4 bytes, lives as long as self, and &mut self
        // means nobody else writes to it.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w * 2 * self.h * 4) }
    }

    /// The window's bitmap from the picture's first row on: premultiplied BGRA.
    pub fn pixels(&mut self) -> &[u8] {
        let (from, to) = (self.top, (self.top + self.h).min(2 * self.h));
        let line = self.w * 4;
        &self.bytes()[from * line..to * line]
    }

    /// Show the upper rows of a picture as wide as the window, with nothing below. move_to: at
    /// another place from now on; the old picture is never seen there if only the height changes.
    pub fn show(&mut self, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>) {
        let rows = rows.clamp(1, self.h);
        let (line, old) = (self.w * 4, (self.top, self.top + self.used));
        let at = self.position();
        let to = move_to.unwrap_or(at);
        let top = self.top as i32 + to.1 - at.1;
        let fits = to.0 == at.0 && (0..=(2 * self.h - rows) as i32).contains(&top);
        self.set_top(if fits { top as usize } else { self.h });
        self.used = rows;
        let new = (self.top, self.top + rows);
        let (mut first, mut last) = (old.0.min(new.0), old.1.max(new.1));
        let from = img.crop(0, 0, self.w as i32, rows as i32).premultiplied_bgra();
        if new == old {
            // mostly a button changes: Windows gets only the rows that do, at least one
            let shown = &self.bytes()[new.0 * line..new.1 * line];
            let other = |i: &usize| from[i * line..][..line] != shown[i * line..][..line];
            let (a, b) = ((0..rows).find(other).unwrap_or(0), (0..rows).rfind(other).unwrap_or(0));
            (first, last) = (new.0 + a, new.0 + b + 1);
        } else {
            self.bytes()[old.0 * line..old.1 * line].fill(0);
        }
        self.bytes()[new.0 * line..new.1 * line].copy_from_slice(&from);
        if fits {
            self.commit(Some(RECT { left: 0, top: first as i32, right: self.w as i32, bottom: last as i32 }), None);
        } else {
            self.commit(None, Some((to.0, to.1 - self.h as i32)));
        }
    }

    /// Replace a part of the picture.
    pub fn show_part(&mut self, img: &Rgba, x: i32, y: i32) {
        let part = RECT {
            left: x.max(0),
            top: y.max(0),
            right: (x + img.w as i32).min(self.w as i32),
            bottom: (y + img.h as i32).min((2 * self.h - self.top).min(self.h) as i32),
        };
        if part.left < part.right && part.top < part.bottom {
            self.copy(img, x, y);
            let top = self.top as i32;
            self.commit(Some(RECT { top: part.top + top, bottom: part.bottom + top, ..part }), None);
        }
    }

    /// Make a change of alpha visible.
    pub fn apply_alpha(&mut self) {
        self.commit(None, None);
    }

    /// x, y: counted from the picture's corner.
    fn copy(&mut self, img: &Rgba, x: i32, y: i32) {
        let (w, h) = (self.w as i32, (2 * self.h - self.top).min(self.h) as i32);
        let (x0, y0) = (x.max(0), y.max(0));
        let part = img.crop(x0 - x, y0 - y, (w - x).min(img.w as i32), (h - y).min(img.h as i32));
        let (from, wide) = (part.premultiplied_bgra(), part.w * 4);
        let line = self.w * 4;
        for (i, row) in from.chunks(wide.max(1)).enumerate() {
            let at = (self.top + y0 as usize + i) * line + x0 as usize * 4;
            self.bytes()[at..at + wide].copy_from_slice(row);
        }
    }

    fn commit(&self, part: Option<RECT>, move_to: Option<(i32, i32)>) {
        let size = SIZE { cx: self.w as i32, cy: 2 * self.h as i32 };
        let origin = POINT::default();
        let place = move_to.map(|(x, y)| POINT { x, y });
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: self.screen,
            pptDst: place.as_ref().map_or(std::ptr::null(), |p| p),
            psize: &size,
            hdcSrc: self.memory,
            pptSrc: &origin,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: part.as_ref().map_or(std::ptr::null(), |r| r),
        };
        // SAFETY: everything info points to is a local of this function.
        if !unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info) }.as_bool() {
            log_error(&format!("could not draw the window: {:?}", Error::from_win32()));
        }
    }
}

impl Drop for LayeredWindow {
    fn drop(&mut self) {
        // SAFETY: each was made by new() and is freed once; the bitmap goes after the DC it is in.
        unsafe {
            let _ = DeleteDC(self.memory);
            let _ = DeleteObject(self.bitmap.into());
            ReleaseDC(None, self.screen);
            let _ = DestroyWindow(self.hwnd);
        }
        forget(self.hwnd);
    }
}
