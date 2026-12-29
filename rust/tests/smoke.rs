#[path = "common/http.rs"]
mod http;

use coverglow::app::{App, Pane};
use coverglow::config::Config;
use coverglow::log::{self, monotonic};
use coverglow::media::{Command, Media, Source};
use coverglow::paths::AppPaths;
use coverglow::player::Reading;
use coverglow::win::desktop::prepare_dpi;
use coverglow::win::host::{Host, run_until};
use coverglow::win::window::{Event, Key};
use serde_json::json;
use std::sync::mpsc::{Sender, channel};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};

/// A song that is always at the same place; tells when a command comes.
struct Song(Sender<Command>);

impl Source for Song {
    fn read(&mut self) -> Result<Option<Reading>, String> {
        let r = Reading { title: "夜明けのうた 🎵".into(), artist: "Hoshino".into(), playing: true, ..Reading::default() };
        Ok(Some(Reading { pos: 60.0, end: 180.0, ..r }))
    }

    fn cover(&mut self) -> Option<Vec<u8>> {
        std::fs::read("../icon.png").ok()
    }

    fn run(&mut self, c: Command) -> Result<(), String> {
        self.0.send(c).map_err(|e| e.to_string())
    }
}

/// The real window, volume mixer (read only) and wallpaper, with a made-up song and a temp folder.
#[test]
fn the_app_starts_draws_and_quits() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::in_dir(dir.path());
    log::init(&paths.log);
    let dpi = prepare_dpi();
    // SAFETY: the current process' own handle is always valid.
    let handles = || [GR_GDIOBJECTS, GR_USEROBJECTS].map(|kind| unsafe { GetGuiResources(GetCurrentProcess(), kind) });
    let mut counts = Vec::new();
    let (commands, sent) = channel();
    for ui in ["neu", "shadcn"] {
        let cfg = Arc::new(Config::load(&paths.config));
        cfg.set("ui", json!(ui));
        cfg.set("lang", json!("en"));
        cfg.set("bg", json!("glass"));
        cfg.set("hotkeys", json!(false)); // they belong to the user's own copy
        cfg.set("duck", json!(false));
        let source = Song(commands.clone());
        let host = Host::new(Media::start(move || Box::new(source)), dpi).unwrap();
        let mut app = App::new(paths.clone(), cfg, host, http::FakeHttp::new(|_| http::dropped()), dpi, monotonic());
        let pass = |app: &mut App<Host>, ms| run_until(app, Instant::now() + Duration::from_millis(ms));
        pass(&mut app, 500);
        app.event(Pane::Widget, Event::RightClick { screen: (300, 200) }, monotonic());
        pass(&mut app, 150);
        for page in ["Appearance", "Widget", "Sleep timer", "Alarm", "Lower while talking", "Notifications", "Language"] {
            let Some((x, y)) = app.menu_row(page) else {
                assert!(app.host().menu_closed(), "{page} is missing"); // someone uses the PC: it lost the focus
                break;
            };
            app.event(Pane::Menu, Event::Release { x, y }, monotonic());
            pass(&mut app, 110);
            if let Some((x, y)) = app.menu_row("Preview notification") {
                app.event(Pane::Menu, Event::Release { x, y }, monotonic());
                pass(&mut app, 200);
            }
            app.event(Pane::Menu, Event::Key(Key::Back), monotonic());
            pass(&mut app, 110);
        }
        // the alarm's window, by the menu as a user opens it
        app.event(Pane::Widget, Event::RightClick { screen: (300, 200) }, monotonic());
        pass(&mut app, 150);
        for row in ["Alarm", "Set time…  (08:00)"] {
            if let Some((x, y)) = app.menu_row(row) {
                app.event(Pane::Menu, Event::Release { x, y }, monotonic());
                pass(&mut app, 110);
            }
        }
        if app.dialog().is_some() {
            pass(&mut app, 100);
            app.event(Pane::Dialog, Event::Key(Key::Escape), monotonic());
        }
        assert!(app.dialog().is_none());
        app.quit(monotonic());
        assert!(app.host().drawn_something(), "{ui}");
        assert!(sent.try_recv().is_err(), "nothing was clicked");
        drop(app);
        counts.push(handles());
    }
    // the first window with the keyboard costs a few handles once; after that all are given back
    assert_eq!(counts[0], counts[1], "{counts:?}");
    assert!(paths.last_track.exists() && paths.stats.exists());
    assert_eq!(std::fs::read_to_string(&paths.log).unwrap(), ""); // no error
}
