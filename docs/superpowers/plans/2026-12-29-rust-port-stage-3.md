# Coverglow 2.0 Rust port, Stage 3: a working widget Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `Coverglow.exe` built from Rust shows the normal widget on the desktop with the song Spotify is
really playing, reacts to the mouse like 1.4.1, and can run next to the installed Python app.

**Architecture:** Everything that can be decided without Windows (what is playing, where the song is,
animations, what a click does) is plain Rust with the time passed in, tested against Python. Thin
modules around it talk to Windows: the layered window and its message loop, the media service on its own
thread, the volume mixer. One `App` on the main thread ties them together, as in Python.

**Tech Stack:** Rust 1.100 (edition 2024), the `windows` crate (Win32, WinRT media control, Core Audio, WIC),
`embed-resource` (build only: icon and version of the exe). No other new crate.

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7. Never edit `coverglow.py`, `test_core.py`, `tools/*.py`,
  `Coverglow.iss`, `Coverglow.spec`.
- English only in code, comments, logs, commits. UI text only from `rust/lang/*.json`, except the
  "already running" box, whose two texts are in `coverglow.py`'s last lines.
- Builds without the feature `real-data` never write outside `%APPDATA%\Coverglow-dev`, never touch the
  "Start with Windows" entry, and use the mutex `Local\Coverglow-dev`.
- Never log or print a token or song history. Never send play / pause / skip / seek / volume commands to the
  user's Spotify from a test or a tool; only the user's own clicks do that.
- Tests that open windows or read the media service must pass with Spotify closed, on one monitor.
- A panic in one tick is logged (once a minute at most) and the next tick still runs.
- Every `unsafe` block says why it is sound. Handles and COM objects are released in `Drop`.
- Commits: short English message ending with the current attribution line, on branch `rust-port`.
- The user starts the finished exe, not the agent (`CLAUDE.md`).

## Review Focus

1. **Spotify closed, started or killed while the widget runs**, and a song without cover, artist or length:
   the widget shows the last song / the waiting text and comes back by itself. Pinned in Tasks 2 and 8.
2. **Monitors change**: a saved position on a monitor that is gone, another scale, the taskbar on another
   side. The widget must stay reachable. Pinned in Task 6: `saved_position_on_a_second_monitor_is_kept`.
3. **The audio device changes** (headphones pulled out) or Spotify has no sound session yet: no crash, the
   volume and the wave work again within seconds. Pinned in Task 4: `lost_sessions_are_looked_up_again`.
4. **Days of uptime**: no growing memory, handles or threads. Pinned in Task 9: handle and memory check.
5. **A mouse button released outside the widget, or the window losing the mouse during a drag**: the drag
   ends, nothing stays pressed. Pinned in Task 8: `a_lost_mouse_ends_the_drag`.

## What works after this stage, and what waits

| Now | Later |
|---|---|
| song, cover, colours, progress, wave, time | list card with its tabs, mini mode, recent songs (4) |
| play, pause, skip, shuffle, repeat, seek | likes, account (4) |
| drag, resize with Ctrl + wheel, volume over the cover | menu, toasts, hotkeys, alarm, sleep timer, ducking (5) |
| hover fade, glass background, light / dark | song details and other dialogs (6) |
| counting what you listen to (in the dev folder) | showing the stats (4) |

Until the menu exists, a right click opens a small plain Windows menu: design, theme, background, quit. A
click on the cover opens Spotify; the heart shows but does nothing; a double click does nothing.

## File Structure

```
rust/
  coverglow.rc              icon (../icon.ico) and version for the exe
  src/main.rs               single instance, log, panic hook, App
  src/app.rs                App: tick, input, actions, what to redraw
  src/player.rs             TrackState, Poller, position and holds, last track file
  src/media.rs              media service thread (GSMTC) and commands
  src/volume.rs             Spotify's volume and peak level (Core Audio)
  src/motion.rs             wave, play button, colour fade, window fade, music level
  src/draw/transition.rs    cross-fade frames between two pictures
  src/picture.rs            decode JPEG / PNG / ... with WIC
  src/win/mod.rs            small helpers: rectangles, wide strings, process names
  src/win/window.rs         LayeredWindow: class, events, message loop, drawing
  src/win/desktop.rs        monitors, pinning, what covers the widget, theme, wallpaper
  src/win/spotify.rs        find, raise and start Spotify
  src/win/startup.rs        "Start with Windows" entry
  src/seed_dev.rs           first start of a dev build: copy the real data
```

---

### Task 1: Fonts inside the exe, pictures through WIC

**Files:** Modify `rust/vendor/shim.c`, `rust/src/draw/ft.rs`, `rust/src/draw/text.rs`, callers in tests; create
`rust/src/picture.rs`, `rust/tests/picture.rs`; `golden_draw.py` part `picture`.

**Interfaces:**
- Produces: `Face::from_static(data: &'static [u8], px: u32) -> Option<Face>`; `FontDirs` becomes
  `pub struct FontDirs { pub windows: PathBuf }` with `FontDirs::system()`; Geist and Poppins come from
  `include_bytes!("../../../fonts/...")`. `pub fn decode(bytes: &[u8]) -> Option<Rgb>`,
  `pub fn decode_file(path: &Path) -> Option<Rgb>` (first frame, transparency ignored like Pillow's
  `convert("RGB")`; any format Windows can open; COM started on the calling thread if needed).

- [ ] **Step 1: Tests.** The font tests keep passing with embedded fonts (missing-font test: only Windows'
  folder can be missing now). `pictures_decode_like_pillow`: generated covers saved by Pillow as JPEG (quality
  75 and 95, with and without chroma subsampling), progressive JPEG, PNG (RGB, RGBA, palette, grey), BMP:
  same size; PNG and BMP equal, JPEG at most 4 levels off per channel and 1 on average.
  `broken_pictures_are_none`: empty, truncated header, random bytes, a text file.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** all `draw_*` and `widget` tests → PASS.
- [ ] **Step 5: Commit** "Rust port: embedded fonts, pictures through WIC".

### Task 2: What is playing

**Files:** Create `rust/src/player.rs`, `rust/tests/player.rs`.

**Interfaces:**
- Consumes: `store::{read_json, save_text}`, `log::log`.
- Produces:
  - `#[derive(Clone, Default, PartialEq)] pub struct TrackState { pub ok: bool, pub title, pub artist, pub album: String, pub playing, pub shuffle: bool, pub repeat: u8, pub pos: f64, pub end: f64, pub updated: Option<f64>, pub art: Option<Arc<Vec<u8>>>, pub art_changed: bool }`
    (`updated`: seconds since 1970, UTC).
  - `pub struct Reading { .. }`: the same fields without `ok`, `art`, `art_changed`.
  - `pub struct Poller` with `new()`, `apply(&mut self, r: Result<Option<Reading>, String>, cover: impl FnOnce() -> Option<Vec<u8>>)`
    and `snapshot(&mut self) -> TrackState`: Python's `_poll_once` + error counting of `_poll_forever`
    (`cover` is asked for on a new track and on every poll while there is no cover; `Err` three times in a row
    means closed; `art_changed` is handed out once).
  - `pub struct Player { pub st: TrackState, pub last: Option<LastTrack>, .. }` with
    `playing(&mut self, now: f64) -> bool`, `position(&mut self, now: f64, utc: f64) -> (f64, f64)`,
    `hold_seek(&mut self, to: f64, now: f64)` (2.5 s), `hold_playing(&mut self, playing: bool, now: f64)` (1.5 s),
    `track(&self) -> Track<'_>` (`_view` without the queue's pending song).
  - `pub struct LastTrack { title, artist, album: String, pos, end: f64, shuffle: Option<bool>, repeat: Option<u8> }`,
    `load_last(paths: &AppPaths) -> Option<(LastTrack, Option<Vec<u8>>)>`,
    `save_last(paths, &LastTrack, art: Option<Option<&[u8]>>)` (`Some(None)`: delete the old cover file).

- [ ] **Step 1: Tests (Python twins):** `one_media_error_does_not_show_spotify_closed`, `late_cover_is_picked_up`.
  New: `position_runs_on_while_playing` (updated 3 s ago: pos + 3; paused: pos; never past `end`; `end` 0: not
  capped), `a_seek_shows_at_once_and_expires`, `a_click_on_play_shows_at_once_and_expires`,
  `last_track_files_match_python` (a `last_track.json` as Python writes it, with Turkish and Japanese text,
  loads; what Rust saves has the same keys and values; no title, broken or missing file: `None`),
  `a_clock_behind_does_not_go_back` (`updated` in the future: pos).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: what is playing".

### Task 3: Motion

**Files:** Create `rust/src/motion.rs`, `rust/src/draw/transition.rs`, `rust/tests/motion.rs`,
`rust/tests/draw_transition.rs`; `golden_draw.py` parts `motion`, `transition`.

**Interfaces:**
- Consumes: `timing::ease`, `palette::{Palette, mix_scheme}`, `Rgba`, `Painter`.
- Produces:
  - `pub struct Level { pub value: f64, .. }` with `step(&mut self, now: f64, peak: Option<f64>)`: the music
    level of `_audio_tick` (`None`: not reacting, fades out).
  - `pub struct Wave { pub amp: f64, pub phase: f64 }` with `step(&mut self, dt: f64, on: bool, level: Option<f64>) -> bool`
    (still moving); `pub fn play_radius(r: f64, dt: f64, playing: bool) -> (f64, bool)`;
    `pub struct ColorFade { .. }` with `start(from: Palette, to: Palette)`, `step(&mut self, dt: f64) -> Option<Palette>`
    (0.5 s); `pub fn next_alpha(current: u8, target: u8, frame_ms: f64) -> u8` (`_alpha_step`),
    `pub fn target_alpha(opacity: f64, idle: f64, hover_opaque: bool, inside: bool) -> u8`.
  - `pub struct Transition { .. }` with `new(old: &Rgba, old_h: usize, new: &Rgba, new_h: usize, width: usize, radius: (f64, f64), from_bottom: bool, seconds: f64, now: f64)`
    and `frame(&self, painter: &mut Painter, now: f64) -> (Rgba, bool)` (picture, finished): the drawing of
    `_transition` / `_morph_step`.
  - `Rgba::premultiplied_bgra(&self) -> Vec<u8>` (`LayeredSurface.to_bgra`).

- [ ] **Step 1: Tests.** `motion_matches_python`: 400 steps of made-up peaks, pauses and frame times; level, amp,
  phase, radius and alpha equal Python's within 1e-9. `transitions_match_pillow`: same size and growing /
  shrinking, from the top and the bottom, 5 moments each, and the premultiplied bytes: equal.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: motion and transitions".

### Task 4: Spotify's volume

**Files:** Create `rust/src/volume.rs`, `rust/src/win/mod.rs`, `rust/tests/volume.rs`.

**Interfaces:**
- Produces: `win::process_name(pid: u32) -> Option<String>` (file name, lower case).
  `pub trait Mixer { fn sessions(&mut self) -> Vec<Session>; }` with
  `pub struct Session { pub process: String, .. }` offering `volume() -> Option<f32>`, `set_volume(f32) -> bool`,
  `peak() -> Option<f32>`; `CoreAudio: Mixer` (default output device, multimedia role).
  `pub struct AppVolume<M: Mixer>` with `get(now) -> Option<f64>`, `set(now, v: f64) -> f64` (clamped 0..1, every
  Spotify session), `peak(now, names: &[&str]) -> f64`: sessions looked up again after 3 s for the volume, 8 s for
  the peaks, and at once after a failed call.

- [ ] **Step 1: Tests with a fake `Mixer`:** `lost_sessions_are_looked_up_again`, `volume_is_clamped_and_set_everywhere`,
  `sessions_are_not_listed_every_frame` (count the calls), `no_session_means_no_volume`.
  One real one: `the_real_mixer_answers`: `CoreAudio` lists sessions without a panic (reads only).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: Spotify's volume".

### Task 5: The media service

**Files:** Create `rust/src/media.rs`, `rust/tests/media.rs`.

**Interfaces:**
- Consumes: `player::{Poller, Reading, TrackState}`.
- Produces: `pub enum Command { Toggle, Play, Pause, Next, Prev, Seek(f64), Shuffle(bool), Repeat(u8) }`;
  `pub trait Source: Send { fn read(&mut self) -> Result<Option<Reading>, String>; fn cover(&mut self) -> Option<Vec<u8>>; fn run(&mut self, c: Command) -> Result<(), String>; }`;
  `pub struct Media` with `start(source: impl FnOnce() -> Box<dyn Source> + Send + 'static) -> Media` (made on the
  worker thread, where its COM objects live), `snapshot(&self) -> TrackState`, `send(&self, c: Command)`;
  `pub struct Gsmtc: Source` (the session whose app id contains "spotify").
  Timing as in Python: a poll every 1 s, every 0.1 s for 2.8 s after a command, at once 0.15 s after a command.

- [ ] **Step 1: Tests with a fake `Source`:** `a_command_is_followed_by_quick_polls`, `a_failed_command_is_logged_and_polling_goes_on`,
  `the_worker_stops_with_its_owner` (dropping `Media` ends the thread within 2 s).
  Real: `the_media_service_answers`: `Gsmtc::read` returns `Ok` or a readable error; it sends no command.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: media service".

### Task 6: Desktop, theme, wallpaper, Spotify window, startup entry, dev data

**Files:** Create `rust/src/win/desktop.rs`, `rust/src/win/spotify.rs`, `rust/src/win/startup.rs`,
`rust/src/seed_dev.rs`, `rust/tests/desktop.rs`, `rust/tests/startup.rs`, `rust/tests/seed_dev.rs`;
`golden_draw.py` part `glass`.

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, PartialEq)] pub struct Rect { pub left, pub top, pub right, pub bottom: i32 }`;
    `pub struct Monitor { pub full: Rect, pub work: Rect }`; `monitor_of(hwnd) -> Monitor`, `monitors() -> Vec<Monitor>`;
    `keep_visible(pos: (i32, i32), size: (i32, i32), margin: i32, monitors: &[Monitor]) -> (i32, i32)` (pure).
  - `prepare_dpi() -> f64`, `pin_to_desktop(hwnd)`, `pin_on_top(hwnd)`, `keep_bottom(hwnd)`,
    `covered_by_foreground(area: Rect, own: &[HWND]) -> bool`, `own_window_at_cursor() -> Option<HWND>`,
    `system_prefers_light() -> bool`.
  - `pub struct Wallpaper` with `changed(&mut self) -> bool` (other file or time) and
    `behind(&mut self, monitor: &Monitor, area: Rect) -> Option<Rgb>`: `_wallpaper_file`, `_glass_bg`; the small
    blurred picture is kept per monitor.
  - `open_spotify(uri: Option<&str>, web_url: Option<&str>)`, `search_uri(query: &str) -> (String, String)`
    (Python's `urllib.parse.quote`).
  - `startup::set(key: &str, on: bool, command: &str)`, `startup::refresh(cfg: &Config, unread: bool, set: impl FnOnce())`,
    `store::is_unread(path: &Path) -> bool`.
  - `seed_dev::seed(real: &AppPaths, dev: &AppPaths)`: only if the dev folder has no `config.json`: copies config
    (without `refresh_token*`, `vol_restore`, `x`, `y`), stats, import, history, last track and its cover. The real
    folder is only read.

- [ ] **Step 1: Tests.** `saved_position_on_a_second_monitor_is_kept` (Python values), `unread_settings_do_not_turn_on_autostart`,
  `the_startup_entry_is_written_and_removed` (in `HKCU\Software\CoverglowRustTest`, deleted afterwards; also
  removes the old `SpotifyWidget` value), `glass_matches_python` (a generated wallpaper as raw pixels: stretch and fill,
  two monitor sizes), `search_links_match_python`, `dev_data_is_copied_once_without_the_login` (temp folders; the real
  one is byte-identical afterwards; a second start copies nothing).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: desktop helpers and dev data".

### Task 7: The layered window

**Files:** Create `rust/src/win/window.rs`, `rust/tests/window.rs`.

**Interfaces:**
- Consumes: `Rgba::premultiplied_bgra`.
- Produces: `pub enum Event { Move { x: i32, y: i32, screen: (i32, i32) }, Press { .. }, Release { .. }, DoubleClick { .. }, RightClick { screen: (i32, i32) }, Wheel { x, y, up: bool, ctrl: bool }, Leave, LostMouse, DisplayChange, Close }`;
  `pub struct LayeredWindow` with `new(class: &str, w: usize, h: usize) -> Result<LayeredWindow, windows::core::Error>`
  (tool window, never activated, off-screen until placed, CS_DBLCLKS), `hwnd()`, `position()`, `move_to(x, y)`,
  `set_cursor(hand: bool)`, `alpha: u8`, `show(&mut self, img: &Rgba, rows: usize, move_to: Option<(i32, i32)>)`
  (`LayeredSurface.full`), `show_part(&mut self, img: &Rgba, x: i32, y: i32)` (`region`), `apply_alpha(&mut self)`;
  `pub fn next_event(until: Instant) -> Option<(HWND, Event)>`: runs the message loop until an event or the time.
  The mouse is captured between press and release; `LostMouse` is sent if Windows takes it away.

- [ ] **Step 1: Tests** (one test binary, one thread): `the_window_shows_what_was_drawn`: place it on the primary monitor,
  `show` + `show_part`, read the window's bitmap back: equal to the premultiplied picture, rows below `rows` empty.
  `mouse_messages_become_events`: post the Win32 messages to the window, compare the events (negative coordinates,
  wheel up / down with Ctrl). `closing_frees_everything`: 50 windows made and dropped: GDI and USER handle counts are back.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: layered window".

### Task 8: The app

**Files:** Create `rust/src/app.rs`, `rust/tests/app.rs`; `golden_draw.py` part `app` (the default settings).

**Interfaces:**
- Consumes: everything above.
- Produces: `pub trait Desktop` (everything `App` asks of Windows, so tests can fake it: window calls, monitors, volume,
  media commands, `open_spotify`, theme, wallpaper, own window at the cursor, coverage);
  `pub struct App<D: Desktop>` with `new(paths: AppPaths, cfg: Config, desktop: D, now: f64) -> App<D>`,
  `event(&mut self, e: Event, now: f64)`, `tick(&mut self, now: f64) -> f64` (milliseconds to the next tick),
  `quit(&mut self)`; `pub fn run(app: App<impl Desktop>)`: the loop with `next_due`, the 250 ms delay after `Leave`, the
  1.5 s bottom pinning, the alpha fade, `catch_unwind` around each step.
  Defaults: every `cfg.setdefault` of `App.__init__`, same values.

- [ ] **Step 1: Tests with a fake `Desktop`:**
  - Python twins: `tick_keeps_running_after_error`, `volume_left_low_by_a_killed_run_is_restored`.
  - `defaults_match_python` (the config after a first start, from the fixture).
  - `pictures_are_drawn_only_when_something_changed`: a paused song: one full draw, then none in 50 ticks; playing: only
    strips; a new song: a 0.35 s cross-fade, then strips.
  - `ticks_are_as_often_as_in_python`: 15.625 / 31.25 ms animating, 200 playing without wave, 450 idle, slow when covered.
  - `clicks_do_what_they_did`: each `Hit` → command or call; pressed and released elsewhere: nothing; `play` with Spotify
    closed opens it; repeat goes 0 → 2 → 1 → 0.
  - `dragging_the_bar_seeks_once_on_release`, `a_lost_mouse_ends_the_drag`, `a_locked_widget_does_not_move`,
    `the_wheel_resizes_seeks_and_sets_the_volume` (limits 0.6 to 1.2 in steps of 0.05; 5 s; 5%).
  - `spotify_closing_and_coming_back`: the last song in grey status with the chip, then live again; the saved files.
  - `listening_is_counted` (`LiveStats::tick` gets the song and position each tick; saved on `quit`).
  - `the_window_fades_when_the_mouse_leaves` (alpha per step from Task 3).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the twins of `App.__init__`, `_tick`, `_tick_body`, `_render_all`, `_position`,
  the mouse handlers and `_action`, without the parts in the "Later" column. The picture is redrawn when its inputs
  (`Look`, `View`, song, cover, glass position) change; the strip when Python's `skey` changes.
  **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: the app".

### Task 9: The exe, try-out, measurements

**Files:** Modify `rust/src/main.rs`, `rust/build.rs`, `rust/Cargo.toml`; create `rust/coverglow.rc`, `rust/tests/smoke.rs`,
`rust/tools/compare.ps1`.

- [ ] **Step 1: `main`:** no console window; single instance with the message box; `timeBeginPeriod(1)`; panic hook to
  `log_error`; `seed_dev` in dev builds; `startup::refresh` only with `real-data`; the plain right-click menu (design,
  theme, background, quit); on quit: save stats, put the volume back if `vol_restore` is set.
  Release profile: `lto = true`, `codegen-units = 1`, `panic = "unwind"`, `strip = true`.
- [ ] **Step 2: Test** `the_app_starts_draws_and_quits`: the real window and mixer, a fake song, a temp folder, 1.5 s: it drew, the
  log has "started 2.0.0" and no error, GDI handles and threads are released.
- [ ] **Step 3: Run** `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`,
  `test_core.py`; `git diff 9938df7 --stat -- . ':!rust' ':!docs'` → empty. Note the exe's size.
- [ ] **Step 4: `compare.ps1`** prints CPU time over 60 s, private memory, handles and threads of the running Python and Rust
  widgets (by path, read-only).
- [ ] **Step 5: Commit** "Rust port: stage 3 done". Then ask the user to start `rust\target\release\Coverglow.exe` next to
  the installed app, with this list: song change, cover, play / pause / skip, seek by drag and wheel, volume over the
  cover, Ctrl + wheel, drag to another monitor, Win+D, the three designs, glass, closing and opening Spotify.
- [ ] **Step 6:** With both running and the same song playing, run `compare.ps1` now and again after an hour or more: Rust uses
  less memory and no more CPU than Python; memory and handles don't grow. Report the numbers as measured.
