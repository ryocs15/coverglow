# Coverglow 2.0 Rust port, Stage 5: Spotify account and the list card Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The test copy can log in to Spotify, and the card below the player (Up next, History, Playlists, Lyrics, Stats),
the heart, transfer to a device and the "On this day" reminder work and look as in 1.4.1.

**Architecture:** Everything that talks to the internet goes through one trait, `Http`; the real one is a thin layer over `ureq`,
tests use a made-up one, so no test reaches Spotify. `Web` (the account) and `Lyrics` run on their own threads and count a
version; `App` looks at the versions every tick, as in Python. The list card is drawn from plain data (`ListView`) by one module per
kind of content, and compared with Python byte by byte.

**Tech Stack:** as in Stage 4, plus `ureq` 3.6 (`default-features = false`, features `native-tls-no-default` and `win-system-proxy`: Windows' own
TLS and proxy settings, as Python uses them) and `flate2` 1 (already in the tree through `zip`; we unpack gzip ourselves
because the log counts the bytes as sent). `chrono` is there already.

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## Order of the stages

| Stage | Contents |
|---|---|
| **5 (this one)** | Spotify account, likes, the list card with its tabs, transfer to a device, "On this day" |
| 6 | dialogs with text or tables: search, search history, song details, connect, recap, import |
| 7 | updates, installer, release |

## What works after this stage

| Works | Waits for stage 6 |
|---|---|
| Spotify account: connect, reconnect, disconnect | the connect window with its Client ID field |
| the heart on the card, shortcut Ctrl+Alt+L | Search and its shortcut, Search history |
| list on/off, rows, all five tabs, mouse wheel, saved lists while offline | the magnifier in Stats |
| click on a queue row, playlist, history row, top list, lyrics line | the "yearly summary" box in Stats |
| artist and album open their own page once linked | song details (a click on the cover opens Spotify as now) |
| Transfer to device, "On this day" reminder | import / delete imported history (greyed out) |

**Connecting without the window:** the test copy already has the user's Client ID (`seed_dev` copies it). So "Connect" opens
Spotify's login page in the browser directly, and what `ConnectDialog` writes in its status line (`auth_wait`, `dlg_ok`, the errors) appears as a
short message in the toast. Without a Client ID the message is `dlg_invalid`. Stage 6 puts the window in front of the same function.

The magnifier and the yearly box are drawn as in Python, so the pictures stay comparable, but they give no hit box: no hand cursor, no highlight.

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7. Never edit `coverglow.py`, `test_core.py`, `tools/*.py`,
  `Coverglow.iss`, `Coverglow.spec`.
- English only in code, comments, logs, commits. UI text only from `rust/lang/*.json`.
- Pictures are byte-equal to Python's, from `golden_draw.py`; numbers and texts from `golden.py`.
- **Login data is secret.** Access token, refresh token, code and verifier never reach the log, a panic text, a `Debug` output, a test file or a
  commit. Error lines carry the status code only, never a request or a reply body of accounts.spotify.com.
- **The test copy has its own login.** `seed_dev` still never copies the token. The Python app's login must go on working.
- **No test and no tool of mine sends anything to Spotify or lrclib**, and none plays, queues, transfers, seeks or likes. Only the user does, by clicking.
- No change to scopes, redirect address (`http://127.0.0.1:8888/callback`), API addresses, wait times or cache file formats.
- `cache/` files are disposable: read with `cache_read`, written with `cache_write`. `history.json` follows the unreadable-file rule (`set_aside`).
- Builds without `real-data` never write outside `%APPDATA%\Coverglow-dev` and `Pictures\Coverglow`.
- Commits: short English message ending with the current attribution line, on branch `rust-port`. No push. The user starts the exe.

## Review Focus

1. **The login runs out or is refused while two requests need it**: one renewal at a time, the newer token always survives, the user is told to
   reconnect only if Spotify really refused. Pinned in Task 2: `parallel_token_refresh_keeps_the_rotated_token`,
   `refused_token_is_not_deleted_if_a_newer_one_was_saved`.
2. **No internet, or it comes and goes**: saved lists stay with the "offline" note, a click on a saved row plays nothing wrong, one log line per outage.
   Pinned in Tasks 3 and 9: `saved_queue_shows_at_startup_until_a_fetch_works`, `a_row_of_the_saved_queue_does_not_skip`.
3. **Odd replies**: a deleted playlist (`null` in the list), a song without cover, a podcast episode, a local file without id, HTML instead of
   JSON. The row is skipped or shown without a picture; nothing panics. Pinned in Task 3: `odd_replies_do_not_stop_the_list`.
4. **The user leaves the login page open, clicks connect twice, or something else uses port 8888**: the newest login wins, the message says what is
   wrong, the port is free again afterwards. Pinned in Task 4.
5. **The card grows and shrinks at the bottom of the screen** (tabs, collapse, rows, messages coming and going): it grows upward and never goes under
   the taskbar. Pinned in Task 9: `the_list_grows_upward_at_the_bottom`.

## File Structure

```
rust/src/
  net.rs               Http, the ureq client, gzip, retry, traffic counters
  web/mod.rs           Web: state, versions, the polling thread, likes, devices, playing
  web/token.rs         renewing the login
  web/login.rs         PKCE login with the small local server
  web/parse.rs         Spotify's replies to our lists
  web/covers.rs        small covers: memory, disk, 4 downloads at once
  lyrics.rs            + Lyrics: request, cache, thread
  history.rs           recently played: file, thumbnails, rows
  stats.rs             + Summary, since, streaks, last_year_today
  widget/list.rs       the list card: frame, tabs, rows, messages, connect button
  widget/lyrics.rs     lyrics lines and the timing row
  widget/stats.rs      period picker, boxes, chart, top lists, heat map
  app/list.rs          what the list card shows and does
  app/account.rs       connect, likes, devices, "On this day"
```

---

### Task 1: The internet connection

**Files:** Create `rust/src/net.rs`, `rust/tests/net.rs`; modify `rust/Cargo.toml`, `rust/src/lib.rs`.

**Interfaces:**
- Produces:
  - `pub struct Request { pub method: Method, pub url: String, pub headers: Vec<(&'static str, String)>, pub body: Vec<u8>, pub timeout: Duration, pub once: bool }`
    (`once`: must not be sent twice), `pub enum Method { Get, Post, Put, Delete }`. No `Debug`: the headers hold the login.
  - `pub enum NetError { Status { code: u16, retry_after: Option<f64>, body: Vec<u8> }, Dropped { sent: bool }, Other(String) }`;
    `fn is_transient(&self) -> bool` (`Dropped`, and codes 500, 502, 503, 504); its `Display` never shows body or headers.
  - `pub trait Http: Send + Sync { fn send(&self, r: &Request) -> Result<Vec<u8>, NetError>; }` (one try, body unpacked).
  - `pub struct Net` (the real one) with `new()`; `pub fn read(http: &dyn Http, r: &Request) -> Result<Vec<u8>, NetError>` (`http_read`: 2 tries, 0.8 s
    between them; `once` requests again only if `Dropped { sent: false }`).
  - `pub struct Traffic` with `add(wire, body)` and `report(&self, now: f64) -> Option<String>`; `pub fn traffic() -> &'static Traffic`.
  - `pub fn query(pairs: &[(&str, &str)]) -> String` (`urlencode`, with `+` for spaces).

- [ ] **Step 1: Tests** against a small server in the test (`TcpListener` on 127.0.0.1:0). Python twins: `replies_are_asked_compressed_and_unpacked`,
  `uncompressed_replies_still_work`, `downloads_are_counted` (exact line `internet, last hour: 1.5 MB (4.0 MB unpacked), 2 requests`, None before an hour,
  zero afterwards). New: `a_dropped_connection_is_tried_again` (2 requests arrive), `a_post_is_not_sent_twice` (server closes after reading: 1 request
  arrives, `Dropped { sent: true }`), `a_status_is_an_error_with_its_code` (429 with `Retry-After: 7`, gzip error body does not break it), `errors_show_no_secrets`,
  `query_matches_python` (golden: Turkish, Japanese, `&=+ /`).
- [ ] **Step 2: Run** `cargo test --test net` → FAIL. **Step 3: Implement**; status as our own error (`http_status_as_error(false)`), TLS provider
  `NativeTls`, roots from Windows, `User-Agent` only where Python sets one. A refused connection, failed name lookup or failed connect is `sent: false`.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: internet connection".

### Task 2: Keeping the login

**Files:** Create `rust/src/web/mod.rs`, `rust/src/web/token.rs`, `rust/tests/web.rs`, `rust/tests/common/http.rs` (a made-up `Http`: answers from a closure, records
requests); modify `config.rs` (used as `Arc<Config>` from here on), `app.rs`, `main.rs`.

**Interfaces:**
- Produces: `pub struct Session` with `new(cfg: Arc<Config>, http: Arc<dyn Http>)`, `connected() -> bool` (client id and refresh token are there),
  `has(scope: &str) -> bool`, `call(method, path: &str, body: Option<&Value>) -> Result<Option<Value>, WebError>` (`_api`; None: empty reply), `forget_access()`,
  `disconnect()`, `store_login(client_id, reply: &Value)`; `pub enum WebError { NotConnected, Waiting, Expired, Net(NetError), Reply }` with `code() -> Option<u16>`,
  `is_transient()`.
  `Reply`: a login reply that makes no sense. In `call` a reply that isn't JSON counts as empty, as in Python.

- [ ] **Step 1: Tests**, Python twins: `parallel_token_refresh_keeps_the_rotated_token`, `refused_token_is_not_deleted_if_a_newer_one_was_saved`,
  `rate_limit_stops_all_requests_without_sleeping` (429 with and without Retry-After: 10 s), `one_refused_like_check_keeps_the_permissions` (its session part).
  New: `access_is_renewed_30_seconds_early`, `an_outage_keeps_the_login` (dropped, 500 and an HTML reply never delete the token), `the_rotated_token_is_saved_before_use`,
  `disconnecting_removes_the_login_and_the_saved_lists`.
- [ ] **Step 2: Run** `cargo test --test web` → FAIL. **Step 3: Implement** `_post_token`, `_ensure_token`, `_refresh_token`, `_api`, `has_*`, `disconnect`.
- [ ] **Step 4: Run** all tests → PASS. **Step 5: Commit** "Rust port: Spotify session".

### Task 3: Queue, playlists, likes, covers

**Files:** Create `rust/src/web/parse.rs`, `rust/src/web/covers.rs`; modify `rust/src/web/mod.rs`, `rust/tests/web.rs`, `rust/tools/golden.py` (section `spotify`: made-up
replies and what `_fetch`, `load_playlists`, `devices` make of them).

**Interfaces:**
- Produces:
  - `parse.rs`: `#[derive(Serialize, Deserialize)] pub struct QueueItem { name, sub, url: Option<String>, dur: f64 }` and `pub struct Playlist { name, sub, url, uri, n: Option<u64> }`
    (same field names as Python's cache files, unknown fields ignored), `pub struct Current { id, name, artist_uri, album_uri }`,
    `pub struct Device { id, name, kind, active }`; `queue(&Value) -> (Option<Current>, Vec<QueueItem>)`, `playlists(&Value) -> Vec<Playlist>`, `devices(&Value) -> Vec<Device>`.
  - `pub struct Web` (used as `Arc<Web>`) with `start(cfg, http, cache: PathBuf) -> Arc<Web>`, `session()`, `version() -> u64`, `list() -> List`
    (`struct List { connected, offline, stale, queue: Option<Vec<QueueItem>>, error: Option<ListError>, playlists: Option<Vec<Playlist>>, playlists_err }`,
    `ListError { Expired, Denied, Http(u16), Offline }`), `current() -> Option<Current>`, `follow(song: (&str, &str), playing: bool, watching: bool)` (`notify` + `watching`),
    `refresh_now()`, `load_playlists()`, `can_like() -> bool`, `liked(title) -> bool`, `toggle_like(title) -> bool`, `pop_queue(n)`,
    `cover(url) -> Option<Arc<Rgb>>`, `want_covers(&[&str])`, `transfer(id)`, `play_context(uri) -> Result`, `load_devices()`, `devices() -> Devices { Loading, Need, Failed, Found(Vec<Device>) }`.
  - The thread ends when the last `Arc` outside of it is dropped (it holds a `Weak`).
- Consumes: `Session`, `net::read`, `store::cache_*`, `timing::poll_interval`, `picture::decode`.

- [ ] **Step 1: Tests:** `replies_match_python` (golden). Python twins: `playlists_load_all_pages`, `cover_is_downloaded_once`,
  `broken_or_unwritable_cover_cache_falls_back`, `one_cover_is_downloaded_once_for_a_whole_album`, `a_cover_in_use_stays_in_the_cache`,
  `saved_queue_shows_at_startup_until_a_fetch_works`, `saved_playlists_show_at_startup`, `half_written_queue_cache_is_ignored`, `offline_is_known_from_drops_and_saved_lists`,
  `one_refused_like_check_keeps_the_permissions`, `gzip_error_body_does_not_crash_like_check`. New: `odd_replies_do_not_stop_the_list`, `a_failed_like_goes_back`,
  `python_reads_our_cache_files` (field names and types), `an_outage_is_logged_once`, `the_thread_ends_with_its_owner`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement**; the thread also logs `traffic().report()`, as Python's `_run`.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: queue, playlists, likes".

### Task 4: Logging in

**Files:** Create `rust/src/web/login.rs`, `rust/tests/login.rs`; modify `rust/src/web/mod.rs`, `rust/src/win/spotify.rs` (`open_url`).

**Interfaces:**
- Produces: `Web::start_login(self: &Arc<Self>, client_id: &str, open: impl FnOnce(&str) + Send + 'static)`, `Web::login_state() -> Option<Login>`;
  `pub enum Login { Waiting, Done, PortTaken, Denied, TokenFailed(String) }` (texts `auth_wait`, `dlg_ok`, `auth_port`, `auth_denied`, `auth_token`);
  `login::Settings { port: u16, patience: Duration }`, 8888 and 300 s, other values in tests; `win::spotify::open_url(url: &str)` (only `https://`).

- [ ] **Step 1: Tests** (the test plays the browser on a free port): `a_login_saves_the_token` (address has S256 challenge, state, scopes, redirect address
  exactly as in Python; the challenge fits the verifier sent later; scopes saved), `a_reply_with_the_wrong_state_is_ignored`, `other_addresses_do_not_end_the_wait` (`/favicon.ico`),
  `no_permission_says_so` (`error=access_denied`), `a_taken_port_says_so`, `waiting_ends_and_frees_the_port`, `a_silent_visitor_does_not_block_the_login` (connects, sends nothing).
  Python twin: `second_connect_click_replaces_the_first_login`.
- [ ] **Step 2: Run** `cargo test --test login` → FAIL. **Step 3: Implement** `start_auth` and `_auth` with `std::net::TcpListener` (non-blocking accept, 5 s read limit, 8 KB
  limit for the request line). Random bytes from `BCryptGenRandom` (feature `Win32_Security_Cryptography` is on), SHA-256 from the same library: no new crate. The page shown to the browser: `auth_page_ok` / `auth_page_fail`.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: Spotify login".

### Task 5: Lyrics

**Files:** Modify `rust/src/lyrics.rs`, `rust/tests/lyrics.rs`, `rust/tools/golden.py` (section `lyrics`: replies to states).

**Interfaces:**
- Produces: `pub struct Lyrics` with `new(http: Arc<dyn Http>, cache: PathBuf)`, `request(title, artist, album, dur: f64, now: f64)`, `version() -> u64`,
  `view() -> LyricsNow { state: Option<LyricsState>, synced: bool, lines: Arc<Vec<(Option<f64>, String)>>, key: Option<String> }` (`key`: title, tab, artist, as in `lyrics_off`);
  `pub enum LyricsState { Loading, Ok, None, Instrumental, Failed, Offline }` (cache names `loading`, `ok`, `none`, `instr`, `err`, `offline`);
  `pub fn line_at(lines, synced, pos: f64, offset: f64) -> Option<usize>` (0.25 s early).

- [ ] **Step 1: Tests**, Python twins: `lyrics_come_from_disk_without_internet`, `lyrics_say_offline_on_a_dropped_connection_and_try_again` (20 s), `no_lyrics_is_not_kept_on_disk`,
  `lyrics_timing_is_per_song` (the setting: 0.25 steps, −30 to 30, 0 removes the song). New: `lyrics_replies_match_python` (golden: exact match, 404 then search, only plain text, instrumental, first of several artists),
  `a_late_reply_for_the_last_song_is_not_shown`, `python_reads_our_lyrics_files`, `the_current_line_matches_python`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the class `Lyrics`, `_lyric_index`, `_shift_lyrics`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: lyrics".

### Task 6: History and the numbers of Stats

**Files:** Create `rust/src/history.rs`, `rust/tests/history.rs`; modify `rust/src/stats.rs`, `rust/src/picture.rs`, `rust/tests/stats.rs`, `rust/tools/golden.py` (section `summary`).

**Interfaces:**
- Produces:
  - `pub struct History` with `load(path) -> History`, `add(song: Song, cover: Option<&Rgb>, now: f64)` (`_add_history`: 50 songs, a late cover fills the row),
    `others(playing: Option<(&str, &str)>) -> Vec<&Played>`, `version() -> u64`; `Played { title, artist, album, t: f64, art: Option<String> }` plus unknown fields kept.
  - `picture::jpeg(&Rgb, quality: u8) -> Option<Vec<u8>>` (WIC; the 96 x 96 thumbnail, quality 85).
  - `pub enum Period { Week, Month, YearBack, All, Year(i32), OneMonth(i32, u32) }` with `from_config(&str)`, `to_config() -> String` (`7`, `30`, `365`, `all`, `y2025`, `m2025-03`; anything else: `Week`).
  - `pub struct Summary { tiles: [(String, String); 3], top_artists: Vec<(String, f64)>, top_tracks: Vec<(String, String, f64)>, title: Option<String>, up: Option<Period>, grid: [f64; 168], bars: Vec<Bar> }`,
    `Bar { label: String, seconds: f64, opens: Option<Period>, now: bool }`;
    `pub fn summary(live: &Days, imported: &Days, p: Period, today: NaiveDate, lang: Lang) -> Summary`, `streaks(live, imported, today) -> (u32, u32)`,
    `since(live, imported, artist, lang) -> String`, `last_year_today(live, imported, today) -> Option<(String, String, f64)>`, with `type Days = IndexMap<String, Day>`.

- [ ] **Step 1: Tests:** `summaries_match_python` (golden: every period, 40 months of made-up days, live and imported overlapping, no data at all, today = 1 January, 29 February, last day of a
  month; both languages; equal play times keep Python's order), `streaks_match_python` (golden), `last_year_today_matches_python` (golden, also on 29 February). Python twin `late_cover_fills_the_history_row`.
  New: `history_survives_a_round_trip` (unknown fields, 50 songs), `an_unreadable_history_is_not_overwritten`, `a_summary_is_quick` (10 years of days under 30 ms in the test build).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** No cache inside: `App` keeps the last summary for a minute, as Python's `_sum_cache`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: history and stats numbers".

### Task 7: Drawing the list card, part 1

**Files:** Create `rust/src/widget/list.rs`, `rust/src/widget/lyrics.rs`; modify `rust/src/widget/mod.rs`, `rust/src/widget/normal.rs`, `rust/tests/widget.rs`, `rust/tools/golden_draw.py` (part `list`).

**Interfaces:**
- Produces:
  - `pub enum Tab { Queue, Recent, Lists, Lyrics, Stats }` with `from_config`, `name()` (`queue`, `recent`, `lists`, `lyrics`, `stats`).
  - `pub struct ListView<'a> { pub tab: Tab, pub collapsed: bool, pub rows: usize, pub body: Body<'a> }`,
    `pub enum Body<'a> { Rows { rows: Vec<ListRow<'a>>, offline: bool, scroll: Option<(usize, usize)> }, Text(String), Connect([String; 2]), Lyrics(LyricsView<'a>), Stats(&'a StatsView) }`
    (`scroll`: first row, all rows), `ListRow { title: &'a str, sub: &'a str, right: String, thumb: Option<&'a Rgba> }`,
    `LyricsView { message: Option<String>, lines, synced, current: Option<usize>, offset: f64 }`.
  - `View` gets `list: Option<ListView>`; `Widget::height(&self, view) -> f64` includes it; `Widget::thumb(&Rgb) -> Rgba` (40 logical pixels, corner 10).
  - `Hit` gets `Tab(Tab)`, `Collapse`, `Connect`, `Row(usize)`, `Line(usize)`, `Earlier`, `InTime`, `Later`.

- [ ] **Step 1: Test** `the_list_matches_python`: 3 designs x light / dark x 3 backgrounds; each tab chosen and hovered; 2 to 5 rows, fewer rows than chosen, long / Japanese / Turkish titles, with and without
  thumbnail, durations; collapsed; every message; the connect box of both kinds; offline note; scroll bar at start, middle, end; lyrics synced at first, middle and last line, plain, empty line (♪), timing
  `0`, `+0,25` (tr) and `-1.5` (en); both languages; scale 0.6, 1, 1.5, 1.8. Hit boxes compared as well.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_render_queue`, `_render_lyrics`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: list card".

### Task 8: Drawing the list card, part 2: Stats

**Files:** Create `rust/src/widget/stats.rs`; modify `rust/src/widget/mod.rs`, `rust/tests/widget.rs`, `rust/tools/golden_draw.py` (part `stats`).

**Interfaces:**
- Produces: `pub struct StatsView { pub sum: Summary, pub period: Period, pub top: Top, pub last_year: Option<String>, pub since: Vec<String> }`, `pub enum Top { Artists, Tracks, Hours }`;
  `Hit` gets `Period(Period)`, `PeriodUp`, `Bar(usize)`, `Top(Top)`, `TopRow(usize)`, `LastYear`.
- Consumes: `Summary`, `Bar`, `Period` from Task 6.

- [ ] **Step 1: Test** `stats_match_python`: 3 designs x light / dark, solid and glass; all four periods, an opened year and month; the three lists; hours with one hot cell and empty; no data; one bar and 30 bars; hover on
  period, bar, up, list, row, last year; both languages; scale 1 and 1.5. Hit boxes equal except the magnifier and the yearly box, which must be missing.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_render_stats`, `_render_heatmap`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: stats tab".

### Task 9: The list card at work

**Files:** Create `rust/src/app/list.rs`; modify `rust/src/app.rs`, `rust/src/player.rs`, `rust/src/media.rs`, `rust/src/main.rs`, `rust/tests/app.rs`, `rust/tests/player.rs`, `rust/tests/media.rs`.

**Interfaces:**
- Produces: `App::new(paths, cfg: Arc<Config>, d, http: Arc<dyn Http>, dpi, now)`; `Player::pick(title, artist, dur, n: usize, now)` (`pending`: the picked song shows until Spotify confirms it, at most
  3 + 0.4 n s; songs in between make no toast, cover or history row); `Command::Skip(usize)` (0.25 s between skips);
  `Drawn` gets one `list` key (tab, collapsed, rows, offset, versions of web / history / lyrics / import, line, timing, period, top list, minute).
- Consumes: everything from Tasks 3 and 5 to 8.

- [ ] **Step 1: Tests** (made-up desktop and `Http`), Python twin `a_row_of_the_saved_queue_does_not_skip`. New: `tabs_switch_with_a_transition` (0.2 s, saved, opens a collapsed list, scroll back to the top),
  `the_list_grows_upward_at_the_bottom`, `the_wheel_scrolls_history_and_playlists` (and does nothing else there), `a_picked_song_shows_at_once` (cover, position 0, queue shortened, refresh after 0.3 n s),
  `a_pick_that_fails_goes_back`, `a_history_row_opens_a_search`, `a_playlist_plays_or_opens` (403 and 404 open it in Spotify), `a_lyrics_line_seeks` (with timing), `opening_a_bar_and_going_up`,
  `the_queue_is_refreshed_when_it_comes_into_view`, `an_idle_list_is_not_redrawn` (no new picture without a new version or minute), `a_new_song_enters_the_history_once`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the list branches of `_action`, `_on_wheel`, `_tick_body`, `_view`; `_recent_rows`, `_list_rows`, `_play_list`, `_queue_thumb`, `_hist_thumb`.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: list card at work".

### Task 10: Likes, account and devices, "On this day"

**Files:** Create `rust/src/app/account.rs`; modify `rust/src/app.rs`, `rust/src/app/menu.rs`, `rust/src/app/toast.rs`, `rust/src/menu/mod.rs`, `rust/src/win/hotkeys.rs`, `rust/tests/app.rs`, `rust/tests/menu.rs`,
`golden_draw.py` part `menu` (account connected / not, devices in every state).

**Interfaces:**
- Produces: `Shortcut::Like`; `Action::{Connect, Disconnect, Transfer(String)}`; `MenuState` gets `connected: bool`, `devices: Devices`; `Desktop::open_url(&str)`;
  a message toast can carry what a click on it searches for in Spotify.

- [ ] **Step 1: Tests:** `every_page_matches_python` with the new pages (import rows greyed). `connecting_opens_the_browser_and_tells_how_it_went`, `connecting_without_a_client_id_says_so`,
  `the_heart_likes_and_unlikes`, `the_like_shortcut_shows_a_heart` (texts `osd_liked`, `osd_unliked`, `like_wait`; also over a game), `liking_without_permission_connects_again`,
  `devices_load_when_the_page_opens`, `a_device_gets_the_music`, `the_artist_page_opens_directly_when_linked`, `on_this_day_shows_once_a_day` (8 s after the start, only while playing, waits while a game is
  in front or the mouse is on the widget, remembered in `memory_day`), `a_click_on_it_searches_the_song`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_like_hotkey`, `_transfer`, `_memory_tick`, `_open_entity`, the pages `account` and `devices`; switch on the list, rows and reminder settings.
  The dev copy keeps shortcuts off until the user turns them on, as in Stage 4. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: account, likes, devices".

### Task 11: Stage check

- [ ] **Step 1: Run** all tests, clippy, `test_core.py`; `git diff 9938df7 --stat -- . ':!rust' ':!docs'` → empty. `smoke.rs` walks through the five tabs with a made-up `Http`; handles are back.
  `grep -rn "refresh_token\|access_token\|Bearer" rust/src` → read every hit: none reaches the log.
- [ ] **Step 2:** `golden_draw.py sheet` also shows the five tabs, Python left, Rust right. Look at each.
- [ ] **Step 3:** One fresh reviewer for the whole stage; fix what is important, test first.
- [ ] **Step 4: Build** the exe, put it in `dist\rust-preview`, commit "Rust port: stage 5 done". Show the sheet to the user and ask them to: connect in the menu (their Python app stays logged in), then try the tabs, the heart,
  a queue row, a playlist, a lyrics line, a device, and the widget with the internet switched off.
