//! The program itself, started as Windows would: catches what only happens outside of tests.

use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::core::HSTRING;

#[test]
fn the_exe_starts() {
    // SAFETY: plain calls with a string that lives through them.
    let running = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(coverglow::paths::MUTEX_NAME)).map(|m| CloseHandle(m)) };
    if running.is_ok() {
        return eprintln!("skipped: a dev copy is running, and a second one only says so");
    }
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join(coverglow::paths::DATA_FOLDER);
    std::fs::create_dir(&data).unwrap();
    // it must not get in the way of the installed one, nor use the internet
    let settings = r#"{"lang": "en", "startup": false, "duck": false, "hotkeys": false, "notify": false, "show_queue": false, "memory": false}"#;
    std::fs::write(data.join("config.json"), settings).unwrap();
    let mut app = Command::new(env!("CARGO_BIN_EXE_Coverglow"))
        .env("APPDATA", dir.path())
        .env("ALL_PROXY", "http://127.0.0.1:9") // nobody is there
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let ended = app.try_wait().unwrap();
    app.kill().unwrap();
    app.wait().unwrap();
    let log = std::fs::read_to_string(data.join("widget.log")).unwrap();
    assert!(ended.is_none(), "it ended by itself: {log}");
    let lines: Vec<&str> = log.lines().collect();
    assert!(lines.len() == 1 && lines[0].ends_with(concat!("started ", env!("CARGO_PKG_VERSION"))), "{log}");
}
