//! Talking to Windows.

pub mod ask;
pub mod clipboard;
pub mod desktop;
pub mod dialog;
pub mod hotkeys;
pub mod host;
pub mod spotify;
pub mod startup;
pub mod window;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{COINIT, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::PWSTR;

/// Start COM on this thread. Doing it again, or after someone chose another kind, is harmless.
pub fn com(kind: COINIT) {
    // SAFETY: no arguments that could be wrong. It is never undone: the threads that use COM do so
    // until they end.
    let _ = unsafe { CoInitializeEx(None, kind) };
}

/// File name of a program, in lower case ("spotify.exe").
pub fn process_name(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buf and len live through the call and len is buf's size; the handle is closed once.
    let found = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        r
    };
    found.ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
    path.rsplit('\\').next().map(String::from)
}
