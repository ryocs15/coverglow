//! A normal window with a title bar in the design's colours.
// shortcut: Windows holds the thread while the user drags the title bar, so the widget stands still
// for that moment; a thread of its own if a dialog is ever open for long.

use super::window::{forget, handle, register, set_cursor};
use crate::draw::image::Rgba;
use crate::palette::Rgb as Color;
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, ReleaseDC, SetDIBitsToDevice,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DestroyWindow, GetClientRect, GetWindowRect, SW_SHOW, SWP_NOMOVE, SWP_NOZORDER,
    SetForegroundWindow, SetWindowPos, ShowWindow, WS_CAPTION, WS_EX_TOPMOST, WS_SYSMENU,
};
use windows::core::{HSTRING, Result};

pub struct DialogWindow {
    hwnd: HWND,
    shown: bool,
}

impl DialogWindow {
    /// w, h: of the content. It appears with its first picture.
    pub fn new(title: &str, (w, h): (usize, usize), (back, ink): (Color, Color)) -> Result<DialogWindow> {
        let class = HSTRING::from("CoverglowDialog");
        register(&class, handle)?;
        let at = CW_USEDEFAULT;
        // SAFETY: every pointer is to a live local.
        unsafe {
            let (style, title) = (WS_CAPTION | WS_SYSMENU, HSTRING::from(title));
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST, &class, &title, style, at, at, w as i32, h as i32, None, None, None, None,
            )?;
            let window = DialogWindow { hwnd, shown: false };
            let (mut outer, mut inner) = (RECT::default(), RECT::default());
            GetWindowRect(hwnd, &mut outer)?;
            GetClientRect(hwnd, &mut inner)?;
            let wide = w as i32 + (outer.right - outer.left) - inner.right;
            let high = h as i32 + (outer.bottom - outer.top) - inner.bottom;
            SetWindowPos(hwnd, None, 0, 0, wide, high, SWP_NOMOVE | SWP_NOZORDER)?;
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

    pub fn show(&mut self, img: &Rgba) {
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
        let _ = unsafe { DestroyWindow(self.hwnd) };
        forget(self.hwnd);
    }
}
