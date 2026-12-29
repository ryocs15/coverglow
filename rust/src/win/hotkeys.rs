//! Global shortcuts. They arrive as messages of the widget's window.

use crate::log::log;
use crate::menu::KEYS;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_DOWN, VK_L, VK_LEFT,
    VK_P, VK_RIGHT, VK_S, VK_UP,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Play,
    Next,
    Prev,
    Louder,
    Softer,
    Like,
}

/// In the order of menu::KEYS; None: search comes with stage 6.
const ALL: [Option<Shortcut>; KEYS.len()] = [
    Some(Shortcut::Play),
    Some(Shortcut::Next),
    Some(Shortcut::Prev),
    Some(Shortcut::Louder),
    Some(Shortcut::Softer),
    None,
    Some(Shortcut::Like),
];

/// The shortcut with this number (1, 2, ...).
pub fn by_id(id: usize) -> Option<Shortcut> {
    *ALL.get(id.checked_sub(1)?)?
}

/// False: another program has these keys.
pub fn register(hwnd: HWND, id: i32, keys: HOT_KEY_MODIFIERS, key: u16) -> bool {
    // SAFETY: plain call; hwnd is a window of this thread.
    unsafe { RegisterHotKey(Some(hwnd), id, keys, key as u32) }.is_ok()
}

pub fn unregister(hwnd: HWND, id: i32) {
    // SAFETY: as above; an unknown id gives an error.
    let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
}

pub fn register_all(hwnd: HWND) {
    let once = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT; // the volume keys repeat while held
    let repeat = MOD_CONTROL | MOD_ALT;
    let keys: [_; KEYS.len()] =
        [(once, VK_P), (once, VK_RIGHT), (once, VK_LEFT), (repeat, VK_UP), (repeat, VK_DOWN), (once, VK_S), (once, VK_L)];
    let mut taken = Vec::new();
    for (i, (with, key)) in keys.into_iter().enumerate().filter(|(i, _)| ALL[*i].is_some()) {
        unregister(hwnd, i as i32 + 1);
        if !register(hwnd, i as i32 + 1, with, key.0) {
            taken.push(KEYS[i].0);
        }
    }
    if !taken.is_empty() {
        log(&format!("could not register hotkey (used by another app): {}", taken.join(", ")));
    }
}

pub fn unregister_all(hwnd: HWND) {
    (1..=ALL.len() as i32).for_each(|id| unregister(hwnd, id));
}
