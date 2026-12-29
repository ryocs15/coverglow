//! The Spotify app: bring it to the front, open a page in it, start it.

use super::process_name;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU, keybd_event};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, HSTRING, w};

/// Spotify's visible main window.
fn window() -> Option<HWND> {
    unsafe extern "system" fn check(hwnd: HWND, found: LPARAM) -> BOOL {
        let mut pid = 0;
        // SAFETY: hwnd comes from Windows; found is the Option below, alive during EnumWindows.
        unsafe {
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if IsWindowVisible(hwnd).as_bool() && !owned && GetWindowTextLengthW(hwnd) > 0 {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if process_name(pid).as_deref() == Some("spotify.exe") {
                    *(found.0 as *mut Option<HWND>) = Some(hwnd);
                    return false.into(); // stop looking
                }
            }
        }
        true.into()
    }
    let mut found: Option<HWND> = None;
    // SAFETY: check gets a pointer to found, which outlives the call.
    let _ = unsafe { EnumWindows(Some(check), LPARAM(&raw mut found as isize)) };
    found
}

/// The installed Spotify.exe: from the registered spotify: links, or the usual place.
fn exe() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: size is buf's size in bytes.
    let r = unsafe {
        let (key, to) = (w!(r"spotify\shell\open\command"), Some(buf.as_mut_ptr().cast()));
        RegGetValueW(HKEY_CLASSES_ROOT, key, None, RRF_RT_REG_SZ, None, to, Some(&mut size))
    };
    let command = String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())]);
    let command = command.trim_end_matches('\0');
    let registered = r.is_ok().then(|| match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => command.split(' ').next().unwrap_or(""),
    });
    let usual = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(r"Spotify\Spotify.exe"));
    let registered = registered.filter(|p| p.to_lowercase().ends_with(".exe")).map(PathBuf::from);
    [registered, usual].into_iter().flatten().find(|p| p.is_file())
}

fn shell_open(what: &str) -> bool {
    // SAFETY: all strings are null-terminated and live through the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Show a web page in the browser.
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        shell_open(url);
    }
}

/// Bring Spotify to the front and open a page in it (uri), or start it. web_url: opened in the
/// browser if there is no Spotify.
pub fn open_spotify(uri: Option<&str>, web_url: Option<&str>) {
    if let Some(hwnd) = window() {
        // SAFETY: plain calls; the window may close at any time, which gives errors.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            // a short tap on Alt: without it Windows only lets the taskbar button blink
            keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            let _ = SetForegroundWindow(hwnd);
        }
        if uri.is_none() {
            return;
        }
    }
    let opened = match exe() {
        // hands the page to the running Spotify if there is one, otherwise starts it
        Some(exe) => Command::new(exe).args(uri.map(|u| format!("--protocol-uri={u}"))).spawn().is_ok(),
        // the Microsoft Store version
        None => shell_open(uri.unwrap_or(r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")),
    };
    if !opened {
        shell_open(web_url.unwrap_or("https://open.spotify.com"));
    }
}

/// A search in Spotify, and the same on its website.
pub fn search_links(query: &str) -> (String, String) {
    let mut q = String::new();
    for b in query.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' | b'/' => q.push(b as char),
            _ => q += &format!("%{b:02X}"),
        }
    }
    (format!("spotify:search:{q}"), format!("https://open.spotify.com/search/{q}"))
}
