//! Global shortcuts. They arrive as messages of the widget's window.

use crate::config::Config;
use crate::log::log;
use std::fmt;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_DOWN, VK_F1,
    VK_F4, VK_F24, VK_LEFT, VK_RIGHT, VK_UP,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Play,
    Next,
    Prev,
    Louder,
    Softer,
    Search,
    Like,
}

/// Name, usual keys and what they do.
pub const SHORTCUTS: [(&str, &str, Shortcut); 7] = [
    ("hk_play", "Ctrl+Alt+P", Shortcut::Play),
    ("hk_next", "Ctrl+Alt+→", Shortcut::Next),
    ("hk_prev", "Ctrl+Alt+←", Shortcut::Prev),
    ("hk_volup", "Ctrl+Alt+↑", Shortcut::Louder),
    ("hk_voldown", "Ctrl+Alt+↓", Shortcut::Softer),
    ("hk_search", "Ctrl+Alt+S", Shortcut::Search),
    ("hk_like", "Ctrl+Alt+L", Shortcut::Like),
];

/// The keys of each, in this order.
pub type Shortcuts = [Keys; SHORTCUTS.len()];

/// Keys pressed together: Ctrl or Alt, maybe Shift, and one more (a virtual-key code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    ctrl: bool,
    alt: bool,
    shift: bool,
    key: u16,
}

const ARROWS: [(u16, &str); 4] = [(VK_LEFT.0, "←"), (VK_UP.0, "↑"), (VK_RIGHT.0, "→"), (VK_DOWN.0, "↓")];

/// The code of a letter or digit is its capital's ASCII code.
fn letter(key: u16) -> Option<char> {
    u8::try_from(key).ok().filter(|k| k.is_ascii_uppercase() || k.is_ascii_digit()).map(char::from)
}

impl Keys {
    /// None: these can't be a shortcut.
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: u16) -> Option<Keys> {
        let known = letter(key).is_some() || ARROWS.iter().any(|a| a.0 == key) || (VK_F1.0..=VK_F24.0).contains(&key);
        ((ctrl || alt) && known).then_some(Keys { ctrl, alt, shift, key })
    }

    /// "Ctrl+Alt+P"
    pub fn parse(text: &str) -> Option<Keys> {
        let (held, key) = text.rsplit_once('+')?;
        let held: Vec<&str> = held.split('+').collect();
        if !held.iter().all(|k| ["Ctrl", "Alt", "Shift"].contains(k)) {
            return None;
        }
        let arrow = ARROWS.iter().find(|a| a.1 == key).map(|a| a.0);
        let code = arrow.or_else(|| match key.as_bytes() {
            [one] => Some(*one as u16).filter(|k| letter(*k).is_some()),
            _ => key.strip_prefix('F')?.parse().ok().filter(|n| (1..=24).contains(n)).map(|n: u16| VK_F1.0 + n - 1),
        })?;
        Keys::new(held.contains(&"Ctrl"), held.contains(&"Alt"), held.contains(&"Shift"), code)
    }

    /// Copy, paste, save, close...: a global shortcut would take them from every program.
    pub fn needed_elsewhere(&self) -> bool {
        match (self.ctrl, self.alt) {
            (true, false) => !self.shift && letter(self.key).is_some_and(|c| "ACFNOPSTVWXYZ".contains(c)),
            (false, true) => self.key == VK_F4.0,
            _ => false,
        }
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (held, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            f.write_str(if held { name } else { "" })?;
        }
        match (letter(self.key), ARROWS.iter().find(|a| a.0 == self.key)) {
            (Some(c), _) => write!(f, "{c}"),
            (_, Some((_, arrow))) => f.write_str(arrow),
            _ => write!(f, "F{}", self.key - VK_F1.0 + 1),
        }
    }
}

/// The user's own keys ("shortcuts" in the settings), else the usual ones.
pub fn chosen(cfg: &Config) -> Shortcuts {
    let own = cfg.get("shortcuts").unwrap_or_default();
    SHORTCUTS.map(|(name, usual, _)| {
        own[name].as_str().and_then(Keys::parse).or_else(|| Keys::parse(usual)).expect("the usual keys are right")
    })
}

/// The shortcut with this number (1, 2, ...).
pub fn by_id(id: usize) -> Option<Shortcut> {
    SHORTCUTS.get(id.checked_sub(1)?).map(|s| s.2)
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

/// These are the shortcuts from now on (None: there are none). Returns which of them another program has.
pub fn set(hwnd: HWND, keys: Option<&Shortcuts>) -> Vec<usize> {
    (1..=SHORTCUTS.len() as i32).for_each(|id| unregister(hwnd, id)); // all first: they may have changed places
    let mut taken = Vec::new();
    for (i, k) in keys.into_iter().flatten().enumerate() {
        let held = [(k.ctrl, MOD_CONTROL), (k.alt, MOD_ALT), (k.shift, MOD_SHIFT)];
        let mut with = held.iter().filter(|h| h.0).fold(HOT_KEY_MODIFIERS(0), |all, h| all | h.1);
        if !matches!(SHORTCUTS[i].2, Shortcut::Louder | Shortcut::Softer) {
            with |= MOD_NOREPEAT; // the volume keys repeat while held
        }
        if !register(hwnd, i as i32 + 1, with, k.key) {
            taken.push(i);
        }
    }
    if !taken.is_empty() {
        let names: Vec<String> = taken.iter().map(|i| keys.expect("there are some")[*i].to_string()).collect();
        log(&format!("could not register hotkey (used by another app): {}", names.join(", ")));
    }
    taken
}
