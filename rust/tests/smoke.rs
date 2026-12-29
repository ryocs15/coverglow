use coverglow::app::App;
use coverglow::config::Config;
use coverglow::log::{self, monotonic};
use coverglow::media::{Command, Media, Source};
use coverglow::paths::AppPaths;
use coverglow::player::Reading;
use coverglow::win::desktop::prepare_dpi;
use coverglow::win::host::{Host, run};
use serde_json::json;
use std::sync::mpsc::{Sender, channel};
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
    let before = handles();
    let (commands, sent) = channel();
    for ui in ["neu", "shadcn"] {
        let cfg = Config::load(&paths.config);
        cfg.set("ui", json!(ui));
        cfg.set("bg", json!("glass"));
        let source = Song(commands.clone());
        let host = Host::new(Media::start(move || Box::new(source)), dpi).unwrap();
        let mut app = App::new(paths.clone(), cfg, host, dpi, monotonic());
        run(&mut app, Some(Instant::now() + Duration::from_millis(900)));
        assert!(app.host().drawn_something(), "{ui}");
    }
    assert!(sent.try_recv().is_err(), "nothing was clicked");
    let after = handles();
    assert!(after[0] <= before[0] + 5 && after[1] <= before[1] + 5, "{before:?} {after:?}");
    assert!(paths.last_track.exists() && paths.stats.exists());
    assert_eq!(std::fs::read_to_string(&paths.log).unwrap(), ""); // no error
}
