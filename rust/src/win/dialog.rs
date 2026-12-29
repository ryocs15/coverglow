//! A normal window with a title bar in the design's colours.
// shortcut: Windows holds the thread while the user drags the title bar, so the widget stands still
// for that moment; a thread of its own if a dialog is ever open for long.

use super::desktop::{Monitor, Rect, monitor_at, monitors};
use super::window::{Event, forget, handle, push, register, set_cursor};
use crate::dialog::{Field, FieldFont};
use crate::draw::image::Rgba;
use crate::draw::painter::Ui;
use crate::draw::text::own_fonts;
use crate::palette::Rgb as Color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Once;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW,
    CreateSolidBrush, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteObject, FF_DONTCARE, FW_NORMAL, GetDC, GetTextMetricsW,
    HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, ReleaseDC, SelectObject, SetBkColor, SetDIBitsToDevice, SetTextColor,
    TEXTMETRICW,
};
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_A, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_CHANGE, EN_KILLFOCUS,
    EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_WNDPROC, GetClientRect, GetParent, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT,
    SC_KEYMENU, WM_KEYDOWN, WM_SETFOCUS, WM_SETFONT, WM_SYSCOMMAND, WNDPROC, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_TOPMOST, WS_SYSMENU,
    WS_VISIBLE,
};
use windows::core::{HSTRING, Result, w};

fn make_font(font: FieldFont, size: i32) -> HFONT {
    load_own_fonts();
    let face = match font {
        FieldFont::Mono => w!("Consolas"),
        FieldFont::Text(Ui::Material) => w!("Segoe UI"),
        FieldFont::Text(Ui::Shadcn) => w!("Geist"),
        FieldFont::Text(Ui::Neu) => w!("Poppins Light"),
    };
    // SAFETY: the name is a constant; the caller frees the font.
    unsafe {
        CreateFontW(
            -size, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, FF_DONTCARE.0 as u32, face,
        )
    }
}

/// Of a line in this font.
fn height(font: HFONT) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: the screen's context gets its own font back before it is released.
    unsafe {
        let dc = GetDC(None);
        let before = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, before);
        ReleaseDC(None, dc);
    }
    metrics.tmHeight
}

/// How high Windows makes a line of text of this size; it can't be worked out from the font's numbers.
pub fn line_height(font: FieldFont, size: i32) -> i32 {
    let font = make_font(font, size);
    let high = height(font);
    // SAFETY: made above.
    let _ = unsafe { DeleteObject(font.into()) };
    high
}

pub struct DialogWindow {
    hwnd: HWND,
    shown: bool,
    /// Of the content.
    size: (i32, i32),
    /// How much larger the whole window is.
    frame: (i32, i32),
}

/// Windows' own text field in a dialog.
struct Edit {
    hwnd: HWND,
    font: HFONT,
    brush: HBRUSH,
    ink: COLORREF,
    back: COLORREF,
    /// What Windows does with its messages.
    usual: WNDPROC,
    /// It gets the keyboard whenever the window does.
    wanted: bool,
}

thread_local! {
    /// By the dialog's window.
    static EDITS: RefCell<HashMap<isize, Edit>> = RefCell::default();
}

fn edit<T>(dialog: HWND, f: impl FnOnce(&mut Edit) -> T) -> Option<T> {
    EDITS.with_borrow_mut(|all| all.get_mut(&(dialog.0 as isize)).map(f))
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => match (wp.0 >> 16) as u32 {
            // not for the text it is made with
            EN_CHANGE if edit(hwnd, |_| ()).is_some() => push(hwnd, Event::Typed),
            EN_SETFOCUS => {
                edit(hwnd, |e| e.wanted = true);
                push(hwnd, Event::FieldFocus(true));
            }
            EN_KILLFOCUS => push(hwnd, Event::FieldFocus(false)),
            _ => {}
        },
        WM_CTLCOLOREDIT => {
            if let Some((ink, back, brush)) = edit(hwnd, |e| (e.ink, e.back, e.brush)) {
                // SAFETY: wp is the field's DC, by the rules of this message.
                unsafe {
                    SetTextColor(HDC(wp.0 as *mut _), ink);
                    SetBkColor(HDC(wp.0 as *mut _), back);
                }
                return LRESULT(brush.0 as isize);
            }
        }
        // Alt tapped alone (we do that ourselves to bring Spotify to the front) would open the window's menu, which holds the thread
        WM_SYSCOMMAND if wp.0 & 0xFFF0 == SC_KEYMENU as usize && lp.0 == 0 => return LRESULT(0),
        WM_SETFOCUS => {
            if let Some(field) = edit(hwnd, |e| e.wanted.then_some(e.hwnd)).flatten() {
                // SAFETY: our own window.
                let _ = unsafe { SetFocus(Some(field)) };
            }
        }
        // SAFETY: the same message, for the same window.
        _ => return unsafe { handle(hwnd, msg, wp, lp) },
    }
    // SAFETY: as above.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// The field gives the keys that belong to the window to it.
unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY (all calls below): hwnd is the field this message is for.
    let Ok(dialog) = (unsafe { GetParent(hwnd) }) else { return LRESULT(0) };
    let key = wp.0 as u16;
    if msg == WM_KEYDOWN && [VK_RETURN.0, VK_ESCAPE.0, VK_TAB.0].contains(&key) {
        return unsafe { SendMessageW(dialog, msg, Some(wp), Some(lp)) };
    }
    if msg == WM_KEYDOWN && key == VK_A.0 && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 {
        return unsafe { SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
    }
    const CTRL_A: usize = 1;
    if msg == WM_CHAR && [CTRL_A, 9, 10, 13, 27].contains(&wp.0) {
        return LRESULT(0); // Windows would beep
    }
    let usual = edit(dialog, |e| e.usual).flatten();
    if usual.is_none() {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    unsafe { CallWindowProcW(usual, hwnd, msg, wp, lp) }
}

/// Let Windows use the exe's fonts in this process.
fn load_own_fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for font in own_fonts() {
            let count = 0u32;
            // SAFETY: the bytes live as long as the program; Windows copies them.
            unsafe { AddFontMemResourceEx(font.as_ptr().cast(), font.len() as u32, None, &raw const count) };
        }
    });
}

/// Where a window has to go so that it lies on the screen's work area; its top stays reachable.
pub fn fit(window: Rect, work: Rect) -> (i32, i32) {
    let to = |start: i32, end: i32, low: i32, high: i32| start.min(high - (end - start)).max(low);
    (to(window.left, window.right, work.left, work.right), to(window.top, window.bottom, work.top, work.bottom))
}

/// Where a window goes when its size changes: it stays on the monitor that holds its middle.
pub fn grown(window: Rect, (wide, high): (i32, i32), all: &[Monitor]) -> (i32, i32) {
    let (left, top) = (window.left, window.top);
    let middle = ((left + window.right) / 2, (top + window.bottom) / 2);
    let new = Rect { left, top, right: left + wide, bottom: top + high };
    monitor_at(middle, all).map_or((left, top), |m| fit(new, m.work))
}

impl DialogWindow {
    /// w, h: of the content. It appears with its first picture.
    pub fn new(title: &str, (w, h): (usize, usize), (back, ink): (Color, Color)) -> Result<DialogWindow> {
        let class = HSTRING::from("CoverglowDialog");
        register(&class, dialog_proc)?;
        let at = CW_USEDEFAULT;
        // SAFETY: every pointer is to a live local.
        unsafe {
            let (style, title) = (WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN, HSTRING::from(title));
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST, &class, &title, style, at, at, w as i32, h as i32, None, None, None, None,
            )?;
            let mut window = DialogWindow { hwnd, shown: false, size: (0, 0), frame: (0, 0) };
            let (mut outer, mut inner) = (RECT::default(), RECT::default());
            GetWindowRect(hwnd, &mut outer)?;
            GetClientRect(hwnd, &mut inner)?;
            window.frame = (outer.right - outer.left - inner.right, outer.bottom - outer.top - inner.bottom);
            window.resize((w as i32, h as i32));
            let color = |[r, g, b]: Color| u32::from_le_bytes([r, g, b, 0]);
            let dark = back.iter().map(|v| *v as u32).sum::<u32>() < 384;
            for (what, value) in [
                (DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32),
                (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32),
                (DWMWA_CAPTION_COLOR, color(back)),
                (DWMWA_TEXT_COLOR, color(ink)),
                (DWMWA_BORDER_COLOR, color(back)),
            ] {
                // Windows 10 doesn't know some of them
                let _ = DwmSetWindowAttribute(hwnd, what, (&raw const value).cast::<c_void>(), 4);
            }
            Ok(window)
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// w, h: of the content.
    fn resize(&mut self, (w, h): (i32, i32)) {
        if self.size == (w, h) {
            return;
        }
        self.size = (w, h);
        let mut now = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetWindowRect(self.hwnd, &mut now) };
        let (wide, high) = (w + self.frame.0, h + self.frame.1);
        let (x, y) = grown(now.into(), (wide, high), &monitors());
        // SAFETY: as above.
        let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, wide, high, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// Put the text field there, with a text in it.
    pub fn place_field(&mut self, f: &Field, text: &str) -> Result<()> {
        let [x0, y0, x1, y1] = f.area;
        let color = |[r, g, b]: Color| COLORREF(u32::from_le_bytes([r, g, b, 0]));
        // SAFETY: every pointer is to a live local; what is made here is freed in drop().
        unsafe {
            let font = make_font(f.font, f.font_size);
            // as high as a line of its text, in the middle
            let high = height(font).min(y1 - y0);
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
            let made = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), &HSTRING::from(text), style, x0, y0 + (y1 - y0 - high) / 2, x1 - x0, high,
                Some(self.hwnd), None, None, None,
            );
            let hwnd = match made {
                Ok(hwnd) => hwnd,
                Err(e) => {
                    let _ = DeleteObject(font.into());
                    return Err(e);
                }
            };
            let usual = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, edit_proc as *const () as isize);
            let usual = std::mem::transmute::<isize, WNDPROC>(usual);
            let (ink, back) = (color(f.ink), color(f.back));
            let field = Edit { hwnd, font, brush: CreateSolidBrush(back), ink, back, usual, wanted: true };
            EDITS.with_borrow_mut(|all| all.insert(self.hwnd.0 as isize, field));
            SendMessageW(hwnd, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
        }
        Ok(())
    }

    pub fn field_text(&self) -> String {
        let Some(field) = edit(self.hwnd, |e| e.hwnd) else { return String::new() };
        // SAFETY: our own window; the buffer's length goes along.
        unsafe {
            let mut buffer = vec![0u16; GetWindowTextLengthW(field) as usize + 1];
            let n = GetWindowTextW(field, &mut buffer) as usize;
            String::from_utf16_lossy(&buffer[..n])
        }
    }

    /// Give the keyboard to the field, or to the window itself.
    pub fn focus_field(&self, on: bool) {
        let Some(field) = edit(self.hwnd, |e| {
            e.wanted = on;
            e.hwnd
        }) else {
            return;
        };
        // SAFETY: our own windows. Only if one of them has the keyboard already.
        unsafe {
            if [self.hwnd, field].contains(&GetFocus()) {
                let _ = SetFocus(Some(if on { field } else { self.hwnd }));
            }
        }
    }

    pub fn show(&mut self, img: &Rgba) {
        self.resize((img.w as i32, img.h as i32));
        if !std::mem::replace(&mut self.shown, true) {
            // SAFETY: our own window.
            let _ = unsafe { ShowWindow(self.hwnd, SW_SHOW) };
            self.focus();
        }
        let (w, h) = (img.w as i32, img.h as i32);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // rows from the top
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let bits = img.premultiplied_bgra();
        // SAFETY: bits has h rows of w pixels, as the header says; the DC is given back.
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let from = bits.as_ptr().cast();
            SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, from, &info, DIB_RGB_COLORS);
            ReleaseDC(Some(self.hwnd), dc);
        }
    }

    pub fn focus(&self) {
        // SAFETY: our own window; Windows may refuse, then the mouse still works.
        let _ = unsafe { SetForegroundWindow(self.hwnd) };
    }

    pub fn set_cursor(&self, hand: bool) {
        set_cursor(self.hwnd, hand);
    }
}

impl Drop for DialogWindow {
    fn drop(&mut self) {
        // SAFETY: made by new(), destroyed once.
        let _ = unsafe { DestroyWindow(self.hwnd) }; // the field goes with it
        if let Some(field) = EDITS.with_borrow_mut(|all| all.remove(&(self.hwnd.0 as isize))) {
            // SAFETY: made by place_field(); nothing uses them any more.
            unsafe {
                let _ = DeleteObject(field.font.into());
                let _ = DeleteObject(field.brush.into());
            }
        }
        forget(self.hwnd);
    }
}
