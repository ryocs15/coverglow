//! "Start with Windows", and reading the registry in general. Everything is under HKEY_CURRENT_USER.

use crate::config::Config;
use crate::log::log;
use crate::store::is_unread;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, Result};

/// Where Windows looks for programs to start (Task Manager > Startup shows them).
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn read(key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut size = size_of_val(&buf) as u32;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: size is buf's size in bytes; the value is written with a null at the end.
    let r = unsafe {
        let to = Some(buf.as_mut_ptr().cast());
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, to, Some(&mut size))
    };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

pub fn read_number(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4);
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: the value is a u32 and size says so.
    let r = unsafe {
        let to = Some((&raw mut value).cast());
        RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_DWORD, None, to, Some(&mut size))
    };
    r.is_ok().then_some(value)
}

/// Write a text value, or remove it (None).
pub fn write(key: &str, name: &str, value: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let done = |r: WIN32_ERROR| r.ok();
    let Some(value) = value else {
        // SAFETY: plain call with null-terminated names.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
        return if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { done(r) };
    };
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: data lives through the call and its size in bytes is given.
    done(unsafe {
        let (from, size) = (data.as_ptr().cast(), size_of_val(&data[..]) as u32);
        RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(from), size)
    })
}

/// Remove a key with everything in it (tests).
pub fn delete_key(key: &str) {
    // SAFETY: plain call with a null-terminated name.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
}

/// Start the command with Windows, or don't.
pub fn set(key: &str, on: bool, command: &str) {
    let r = write(key, "Coverglow", on.then_some(command))
        .and_then(|()| write(key, "SpotifyWidget", None)); // from before the app was renamed
    if let Err(e) = r {
        log(&format!("startup setting: {e:?}"));
    }
}

/// Should the entry be refreshed at launch (it holds the exe's path, which may have changed)? Not
/// with settings that couldn't be read: "startup" is only the default then.
pub fn wanted(cfg: &Config, path: &Path) -> bool {
    cfg.get("startup") == Some(true.into()) && !is_unread(path)
}
