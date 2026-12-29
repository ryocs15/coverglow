#[path = "common/http.rs"]
mod http;

use coverglow::app::{App, Pane};
use coverglow::dialog::Kind;
use coverglow::log::{self, monotonic};
use coverglow::media::{Command, Media, Source};
use coverglow::paths::AppPaths;
use coverglow::player::Reading;
use coverglow::widget::{Hit, Tab};
use coverglow::win::desktop::prepare_dpi;
use coverglow::win::host::{Host, run_until};
use coverglow::win::window::{Event, Key};
use serde_json::json;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, SetWindowTextW};
use windows::core::{HSTRING, w};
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

/// A made-up Spotify and lyrics server.
fn answer(r: &coverglow::net::Request) -> http::Answer {
    let song = |n: &str| json!({"type": "track", "id": n, "name": n, "uri": format!("spotify:track:{n}"), "duration_ms": 61000,
        "artists": [{"name": "Artist", "uri": "spotify:artist:1"}],
        "album": {"name": "Album", "uri": "spotify:album:1", "images": [{"width": 64, "url": "https://i.scdn.co/a"}]}});
    let list = json!({"name": "List", "uri": "spotify:playlist:1", "tracks": {"total": 5}, "images": []});
    match r.url.as_str() {
        _ if http::is_token(r) => http::token(),
        u if u.contains("/me/player/queue") => http::ok(json!({"currently_playing": song("夜明けのうた 🎵"), "queue": [song("A"), song("B")]})),
        u if u.contains("/me/playlists") => http::ok(json!({"items": [list], "next": null})),
        u if u.contains("lrclib.net") => http::ok(json!({"syncedLyrics": "[00:10.00]one\n[01:20.00]two"})),
        u if u.contains("i.scdn.co") => Ok(std::fs::read("../icon.png").unwrap()),
        u if u.contains("/tracks/") => http::ok(song("A")),
        u if u.contains("/search?") => http::ok(json!({"tracks": {"items": [song("Found")]}})),
        _ => http::ok(json!([true])),
    }
}

/// Click there on the widget.
fn click(app: &mut App<Host>, hit: Hit) {
    let (x, y) = app.place_of(hit).unwrap_or_else(|| panic!("no {hit:?}"));
    app.event(Pane::Widget, Event::Press { x, y, screen: (x, y) }, monotonic());
    app.event(Pane::Widget, Event::Release { x, y }, monotonic());
}

/// The text field of the window with this title: write into it as the keyboard would.
fn type_into(title: &str, text: &str) {
    // SAFETY: plain calls with strings that live through them; the windows are this thread's own.
    unsafe {
        let window = FindWindowW(None, &HSTRING::from(title)).unwrap();
        let field = FindWindowExW(Some(window), None, w!("EDIT"), None).unwrap();
        SetWindowTextW(field, &HSTRING::from(text)).unwrap();
    }
}

fn says(app: &App<Host>, text: &str) -> bool {
    app.windows().iter().any(|d| d.any_ref().texts().join("|").contains(text))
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
    let year = chrono::Datelike::year(&chrono::Local::now()) - 1;
    let day = json!({"sec": 100.0, "plays": 1, "artists": {"A": 100.0}, "tracks": {"Tidal\tA": 100.0}});
    std::fs::write(&paths.stats, json!({"days": {format!("{year}-03-05"): day}}).to_string()).unwrap();
    let mut counts = Vec::new();
    let (commands, sent) = channel();
    for ui in ["neu", "shadcn"] {
        let cfg = http::logged_in(dir.path());
        cfg.set("ui", json!(ui));
        cfg.set("lang", json!("en"));
        cfg.set("bg", json!("glass"));
        cfg.set("stats_period", json!(format!("y{year}")));
        cfg.set("hotkeys", json!(false)); // they belong to the user's own copy
        cfg.set("duck", json!(false));
        let source = Song(commands.clone());
        let host = Host::new(Media::start(move || Box::new(source)), dpi).unwrap();
        let mut app = App::new(paths.clone(), cfg, host, http::FakeHttp::new(answer), dpi, monotonic());
        let pass = |app: &mut App<Host>, ms| run_until(app, Instant::now() + Duration::from_millis(ms));
        pass(&mut app, 500);
        for tab in [Tab::Recent, Tab::Lists, Tab::Lyrics, Tab::Stats, Tab::Queue] {
            click(&mut app, Hit::Tab(tab));
            pass(&mut app, 400);
            if tab == Tab::Stats {
                click(&mut app, Hit::Recap);
                click(&mut app, Hit::PeriodUp); // only the other periods have the magnifier
                pass(&mut app, 400);
                click(&mut app, Hit::SearchHistory);
                pass(&mut app, 100);
                type_into("Search listening history", "tid");
                pass(&mut app, 300);
                assert!(says(&app, "Tidal  ·  A") && says(&app, "Copy to clipboard"));
            }
        }
        assert!(app.place_of(Hit::Row(1)).is_some(), "the queue is there");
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
        // the details, the search and the connect window
        click(&mut app, Hit::Art);
        for page in [&["Search"][..], &["Account", "Reconnect"]] {
            app.event(Pane::Widget, Event::RightClick { screen: (300, 200) }, monotonic());
            pass(&mut app, 150);
            for row in page {
                if let Some((x, y)) = app.menu_row(row) {
                    app.event(Pane::Menu, Event::Release { x, y }, monotonic());
                    pass(&mut app, 110);
                }
            }
        }
        if app.windows().iter().any(|d| d.kind() == Kind::Search) {
            type_into("Search songs", "夜明け");
            pass(&mut app, 50); // the event of the change
            app.event(Pane::Dialog(Kind::Search), Event::Key(Key::Enter), monotonic());
            pass(&mut app, 300);
            assert!(says(&app, "Found"));
        }
        assert!(app.windows().len() >= 3, "recap, history and details at least");
        for kind in [Kind::Recap, Kind::History, Kind::Song, Kind::Search, Kind::Connect] {
            app.event(Pane::Dialog(kind), Event::Close, monotonic());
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
        if !app.windows().is_empty() {
            pass(&mut app, 100);
            app.event(Pane::Dialog(Kind::Alarm), Event::Key(Key::Escape), monotonic());
        }
        assert!(app.windows().is_empty());
        app.quit(monotonic());
        assert!(app.host().drawn_something(), "{ui}");
        assert!(sent.try_recv().is_err(), "nothing was clicked");
        drop(app);
        counts.push(handles());
    }
    // the first window with the keyboard costs a few handles once; after that all are given back
    assert!((0..2).all(|i| counts[1][i] <= counts[0][i]), "{counts:?}"); // Windows may give one back later
    assert!(paths.last_track.exists() && paths.stats.exists());
    let log = std::fs::read_to_string(&paths.log).unwrap();
    // GitHub's PCs have no sound device
    let errors: Vec<&str> = log.lines().filter(|l| !(l.contains("could not read audio sessions") && l.contains("0x80070490"))).collect();
    assert!(errors.is_empty(), "{errors:?}");
}
