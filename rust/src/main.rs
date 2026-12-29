#![windows_subsystem = "windows"] // no console window

use coverglow::app::App;
use coverglow::config::Config;
use coverglow::lang::{Lang, default_lang};
use coverglow::log::{self, monotonic};
use coverglow::media::{Gsmtc, Media};
use coverglow::net::Net;
use coverglow::paths::{AppPaths, MUTEX_NAME};
use coverglow::update::APP_VERSION;
use coverglow::win::desktop::prepare_dpi;
use coverglow::win::host::{Host, run};
use std::sync::Arc;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::Media::timeBeginPeriod;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MessageBoxW};
use windows::core::{HSTRING, w};

fn main() {
    // SAFETY: plain call; the mutex is held until the program ends.
    let running = unsafe {
        let mutex = CreateMutexW(None, false, &HSTRING::from(MUTEX_NAME));
        mutex.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS
    };
    if running {
        // say so instead of ending silently (a second copy, e.g. a fresh download, looks broken)
        let text = match default_lang() {
            Lang::Tr => w!("Coverglow zaten çalışıyor."),
            Lang::En => w!("Coverglow is already running."),
        };
        // SAFETY: constant strings.
        unsafe { MessageBoxW(None, text, w!("Coverglow"), MB_ICONINFORMATION) };
        return;
    }

    let paths = AppPaths::app();
    log::init(&paths.log);
    std::panic::set_hook(Box::new(|info| log::log_error(&info.to_string())));
    log::log(&format!("started {APP_VERSION}"));
    #[cfg(not(feature = "real-data"))]
    if let Some(data) = std::env::var_os("APPDATA") {
        let real = std::path::Path::new(&data).join("Coverglow");
        coverglow::seed_dev::seed(&AppPaths::in_dir(&real), &paths);
    }
    let cfg = Arc::new(Config::load(&paths.config));

    let dpi = prepare_dpi();
    // SAFETY: plain call. Windows' timer ticks every 15.6 ms by default: 1 ms, so animations don't
    // stutter. It ends with the program.
    unsafe { timeBeginPeriod(1) };
    let media = Media::start(|| Box::new(Gsmtc::new()));
    let host = match Host::new(media, dpi) {
        Ok(host) => host,
        Err(e) => return log::log(&format!("could not open the window: {e:?}")),
    };
    let config_path = paths.config.clone();
    let mut app = App::new(paths, cfg, host, Arc::new(Net::new()), dpi, monotonic());
    refresh_startup(app.config(), &config_path);
    run(&mut app);
}

/// The entry for starting with Windows holds the exe's path, which may have changed. Only in the
/// real app: dev builds must not start with Windows.
fn refresh_startup(cfg: &Config, path: &std::path::Path) {
    use coverglow::win::startup;
    if cfg!(feature = "real-data")
        && startup::wanted(cfg, path)
        && let Ok(exe) = std::env::current_exe()
    {
        startup::set(startup::RUN_KEY, true, &format!("\"{}\"", exe.display()));
    }
}
