# Coverglow 2.0 Rust port, Stage 6: Windows with text and tables Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Song search, search in the listening history, song details, the connect window, the yearly recap and the import of Spotify data
work and look as in 1.4.1. After this stage only updates and the installer are missing.

**Architecture:** Each window is plain data plus one picture, like the alarm's window: it gets events and answers with an `Outcome`; `App` does the
rest. A shared `Sheet` (texts, buttons, links, pictures, one text field) does hover, click and Tab for all of them. The text field is Windows' own EDIT
control inside the window. Internet, files and Windows' own dialogs run on threads of their own; `App` looks for their results.

**Tech Stack:** as in Stage 5, no new crate. `windows` gets the features `Win32_UI_Shell_Common` and what the file dialogs need besides.

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## Order of the stages

| Stage | Contents |
|---|---|
| **6 (this one)** | dialogs with text or tables: connect, search, search history, song details, recap, import |
| 7 | updates, installer, release |

## What works after this stage

| Where the user clicks | What opens |
|---|---|
| "Search" in the menu, Ctrl+Alt+S | song search with Play and Add to queue |
| "Search history…" in the menu, the magnifier in Stats | search in the listening history |
| the cover (while Spotify is open) | song details; it no longer opens Spotify directly |
| "Connect" anywhere, or a feature that needs a new permission | the connect window with its Client ID field |
| the "yearly summary" box in Stats | the recap picture, with Copy and Save |
| "Import Spotify data", "Delete imported data" in the menu | Windows' file dialog and questions |

**One old bug gets fixed, if the user agrees with this plan:** the third button above the top list in Stats shows its raw key `sl_hours` in 1.4.1. It becomes
"Hours" / "Saat" (Task 3). Everything else stays as it is, also what looks odd: with the song window open, a click on another song's cover brings the open
window to the front and keeps the old song.

**The look:** buttons, fields and the recap picture are compared byte by byte. Whole windows are compared by eye, because Tk writes with
Windows' text drawing and we with FreeType (as with the alarm's window in Stage 4).

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7. Never edit `coverglow.py`, `test_core.py`, `tools/*.py`, `Coverglow.iss`, `Coverglow.spec`.
- English only in code, comments, logs, commits. UI text only from `rust/lang/*.json`.
- **Login data is secret:** access token, refresh token, code and verifier never reach the log, a panic text, a `Debug` output, a test file or a commit.
- **No test and no tool of mine sends anything to Spotify or lrclib**, and none plays, queues, transfers, seeks or likes. Only the user does, by clicking.
- No test touches the real clipboard, opens a browser or shows a file dialog; they go through `Desktop`, which tests replace.
- No change to scopes, redirect address (`http://127.0.0.1:8888/callback`), API addresses or file formats.
- `stats_import.json` follows the unreadable-file rule (`set_aside`); it is deleted only after the user says yes.
- Builds without `real-data` write only to `%APPDATA%\Coverglow-dev`, `Pictures\Coverglow` and the place the user picks for the recap.
- Sizes: `font(n)` in Python is n points = n × 96/72 logical px. `padx`, `pady`, `wraplength=420`, column widths and the row height 26 are physical pixels in Python and stay so.
- Commits: short English message ending with the current attribution line, on branch `rust-port`. No push. The user starts the exe.

## Review Focus

1. **A window is closed, or a newer search starts, while the internet still answers**: the late answer changes nothing and nothing panics.
   Pinned in Tasks 5 and 6: `a_late_answer_to_a_closed_window_is_dropped`, `the_newest_search_wins`.
2. **The results make the window higher than the screen has room for**: it moves up, so its buttons stay reachable. Pinned in Task 1: `a_grown_window_stays_on_the_screen`.
3. **The user picks the wrong file, a broken zip, or the import's file can't be written**: a clear message, and the earlier import and the stats stay as they were.
   Pinned in Task 9: `a_failed_import_changes_nothing`.
4. **Long, missing or foreign text**: a title longer than the window, an artist without a name, no cover, Japanese and emoji, a line pasted with line breaks. Pinned
   in Tasks 1, 5 and 6: `long_text_stays_inside`, `odd_replies_do_not_stop_the_search`.
5. **The widget goes on while a file dialog or question is open**: the song, the toast and the progress bar move. Pinned in Task 9: `the_widget_goes_on_while_a_question_is_open`.

## File Structure

```
rust/src/
  dialog/mod.rs        + Dialog (what every window can do), Kind, the tonal and outlined button, the field's picture
  dialog/sheet.rs      Sheet: placed texts, buttons, links, pictures and the field; hover, click, Tab
  dialog/alarm.rs      only adapted to Dialog
  dialog/connect.rs  dialog/search.rs  dialog/history.rs  dialog/song.rs  dialog/recap.rs
  win/dialog.rs        + changing size, the EDIT control
  win/ask.rs           Windows' file dialogs and message boxes, on their own thread
  job.rs               Job: one piece of work on a thread, and its result
  app/dialog.rs        the open windows, their results and what they do
  app/import.rs        import and delete
  index.rs             totals per song and artist, and the search in them
  summary.rs           + YearData
  widget/recap.rs      the recap picture
  web/mod.rs, parse.rs + search, track, play a song, add to the queue
rust/tools/golden_draw.py   parts `dialog_parts`, `recap`; command `dialogs <folder>`
rust/tests/dialog.rs, app.rs, web.rs, window.rs, import.rs, index.rs (new), summary.rs, widget.rs, menu.rs
```

---

### Task 1: Windows that hold a text field and several of them

**Files:** Create `rust/src/dialog/sheet.rs`; modify `rust/src/dialog/mod.rs`, `rust/src/dialog/alarm.rs`, `rust/src/app/dialog.rs`, `rust/src/app.rs`, `rust/src/win/dialog.rs`,
`rust/src/win/window.rs`, `rust/src/win/host.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`, `rust/tests/window.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Produces:
  - `pub enum Kind { Alarm, Connect, Search, History, Song, Recap }`; `Pane::Dialog(Kind)`; one window of each kind can be open, a second opening raises it.
  - `pub enum Outcome { Nothing, Redraw, Close, Do(Deed) }`; `Deed` is the list of things only `App` can do, each task adds its own (here `SaveAlarm { on, time }`).
  - `pub trait Dialog { fn title(&self) -> String; fn colors(&self) -> (Color, Color); fn draw(&mut self) -> Rgba; fn field(&self) -> Option<Field>; fn hand(&self, x, y) -> bool; fn event(&mut self, e: Event, now: f64) -> Outcome; fn due(&self) -> Option<f64>; fn wake(&mut self, now: f64) -> Outcome }`.
    The picture's size is the window's size, so a window grows by drawing a larger one. `App` keeps the open ones in an enum with one variant per kind, so results of the internet
    and of files reach the right type; each task adds its variant.
  - `pub struct Field { pub area: Area, pub font: FieldFont, pub ink: Color, pub back: Color }`, `pub enum FieldFont { Text, Mono }` (12 points / Consolas 11 points).
  - `Sheet<A: Copy + PartialEq>` with `text`, `button`, `link`, `picture`, `field`, `event(..) -> SheetEvent<A>` (`Nothing`, `Redraw`, `Chosen(A)`), and `ButtonKind::{Filled, Tonal, Text}` each with `small: bool`.
  - `Event::Typed` (the field's text changed), `Key::{Up, Down, PageUp, PageDown}`.
  - `Desktop::{open_dialog(kind, ..), raise_dialog(kind), close_dialog(kind), place_field(kind, &Field, text: &str), field_text(kind) -> String, focus_field(kind, bool)}`.

- [ ] **Step 1: Tests.** `dialog_parts_match_python`: `golden_draw.py` part `dialog_parts` takes the pictures of `PillButton` (filled, tonal, text; small and large; normal, hover, pressed) and `entry_box`
  (with and without focus) in 3 designs × light/dark × 100% and 150%, by replacing `ImageTk.PhotoImage`; compared byte by byte.
  In `tests/dialog.rs`: `tab_goes_through_field_and_buttons` (forwards, backwards, round the end), `a_button_counts_only_if_released_on_it` for a sheet, `long_text_stays_inside` (wraps or ends with "…").
  In `tests/app.rs`: `two_kinds_of_windows_are_open_together`, `a_second_opening_raises_the_first`, `quitting_closes_them`. The alarm's tests change only `Outcome::Save` to `Outcome::Do(Deed::SaveAlarm)`.
  In `tests/window.rs` with a real, hidden window: `the_field_reports_what_is_typed` (WM_CHAR to the EDIT, then `Event::Typed` and `field_text`), `enter_tab_and_escape_reach_the_window`, `line_breaks_are_not_pasted`,
  `the_field_keeps_its_own_mouse_pointer`, `closing_frees_font_and_brush` (GDI objects as before), `a_grown_window_stays_on_the_screen` (pure function `fit(window: Rect, work: Rect) -> (i32, i32)`).
- [ ] **Step 2: Run** `cargo test --test dialog --test app --test window` → FAIL.
- [ ] **Step 3: Implement.** The dialog window gets `WS_CLIPCHILDREN`, so painting never covers the field, and passes `WM_COMMAND/EN_CHANGE` on as `Typed` and answers `WM_CTLCOLOREDIT` with the field's colours. The EDIT's window procedure is
  replaced (`GWLP_WNDPROC`): Enter, Tab, Escape go to the window as `Event::Key`, Ctrl+A selects all, their beep-causing `WM_CHAR`s are swallowed. `WM_SETCURSOR` in `window.rs` acts only if `wp` is the window itself. Geist and Poppins
  are registered for this process with `AddFontMemResourceEx` from the bytes the exe holds already.
- [ ] **Step 4: Run** the same → PASS. **Step 5: Commit** "Rust port: windows with a text field".

### Task 2: The connect window

**Files:** Create `rust/src/dialog/connect.rs`; modify `rust/src/app/account.rs`, `rust/src/app/dialog.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`.

**Interfaces:**
- Consumes: `Sheet`, `Field`, `Web::start_login`, `Web::login_state`.
- Produces: `App::open_connect(&mut self, reauth: bool)`, used by every place that calls `connect(now)` today; `Deed::{Connect(String), CopyRedirect, Dashboard}`.

- [ ] **Step 1: Tests.** `the_client_id_is_filled_in`, `a_short_client_id_is_refused` (15 characters after trimming → `dlg_invalid`, nothing is sent; 16 are enough), `connecting_opens_the_browser_and_tells_how_it_went` (now in
  the window: `auth_wait`, `auth_port`, `auth_denied`, `auth_token`, then `dlg_ok` and closed 900 ms later), `closing_it_does_not_stop_the_login`, `reconnecting_says_why` (`dlg_reauth`, only if connected), `the_redirect_address_is_copied`
  (`dlg_copied`), `enter_connects`. The Stage 5 tests that expect these texts in a toast change to the window.
- [ ] **Step 2: Run** `cargo test --test dialog --test app` → FAIL.
- [ ] **Step 3: Implement** `ConnectDialog`. The dashboard's address is `https://developer.spotify.com/dashboard`. The login messages leave the toast, as in Python. Texts of the login carry no token (as now).
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: connect window".

### Task 3: Totals for the history search, the year's numbers, and the "Hours" button

**Files:** Create `rust/src/index.rs`, `rust/tests/index.rs`; modify `rust/src/summary.rs`, `rust/tests/summary.rs`, `rust/src/lib.rs`, `rust/lang/en.json`, `rust/lang/tr.json`, `rust/tests/lang.rs`, `rust/tools/golden.py`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Produces:
  - `pub fn norm(text: &str) -> String`; `pub struct Totals { pub sec: f64, pub plays: u64, pub days: u32, pub first: String, pub last: String, pub years: BTreeMap<String, f64>, norm: String }`, `fn best_year(&self) -> Option<&str>`.
  - `pub struct Index` with `Index::new(live: &Days, imported: &Days) -> Index`, `song(&self, title: &str, artist: &str) -> Option<&Totals>` (first artist only; otherwise the first song of that title),
    `search(&self, query: &str) -> Vec<(Found, &Totals)>`; `pub enum Found<'a> { Artist(&'a str), Song { title: &'a str, artist: &'a str } }`.
  - `pub struct YearData { total, plays, months: [f64; 12], weekdays: [f64; 7], hours: [f64; 24], streak: u32, artists: Vec<(String, f64)>, songs: Vec<(String, f64)> }`, `pub fn year_data(live, imported, year: i32) -> YearData`.

- [ ] **Step 1: Tests.** Golden file `index.json` from `golden.py` with made-up days (live and imported, one day in both): `norm_matches_python` (İ, ı, I, ş, é, ﬁ, Japanese, Korean, ß, empty), `the_search_matches_python` (artists first, 8 at
  most, then 150 songs at most, by time; several words; no letters → nothing), `a_song_is_found_under_another_artist_spelling`, `year_data_matches_python` (streak across months, days under 60 s don't count, a year without data).
  `every_text_the_app_asks_for_exists`: `sl_artists`, `sl_tracks`, `sl_hours` in both tables; the key count becomes 270.
- [ ] **Step 2: Run** `cargo test --test index --test summary --test lang` → FAIL.
- [ ] **Step 3: Implement** `_norm`, `_history_index`, `history_search`, `_year_data`. Days are read in order of date, so equal times always come in the same order. `sl_hours`: "Hours" / "Saat", added to `s.STRINGS` by both golden tools
  before they write or draw, so the pictures stay comparable.
- [ ] **Step 4: Run** → PASS, and `cargo test --test widget` with fresh `stats_card` pictures → PASS. **Step 5: Commit** "Rust port: history index, year data, missing label".

### Task 4: The recap picture and its window

**Files:** Create `rust/src/widget/recap.rs`, `rust/src/dialog/recap.rs`, `rust/src/win/ask.rs`, `rust/src/job.rs`; modify `rust/src/widget/stats.rs`, `rust/src/widget/mod.rs`, `rust/src/app/list.rs`, `rust/src/app/dialog.rs`, `rust/src/win/host.rs`,
`rust/tests/widget.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Consumes: `YearData`.
- Produces:
  - `Widget::recap(&mut self, year: i32, data: &YearData) -> Rgb`; `Hit::Recap`.
  - `pub struct Job<T>` with `Job::start(work: impl FnOnce() -> T + Send + 'static) -> Job<T>` and `take(&mut self) -> Option<T>`. A dropped `Job`'s result goes nowhere.
  - `pub enum Ask { OpenFiles { title: String }, SaveFile { name: String, over: Kind }, YesNo { title: String, text: String }, Tell { title: String, text: String, sign: Sign } }`, `pub enum Sign { Info, Warning, Error }`,
    `pub enum Answer { Files(Vec<PathBuf>), Yes, No }` (cancelled: no files / `No`); `Desktop::ask(&mut self, Ask) -> bool` (false: one is open already), `Desktop::answer(&mut self) -> Option<Answer>`.
  - `Deed::{CopyRecap, SaveRecap}`.

- [ ] **Step 1: Tests.** `the_recap_matches_python` (part `recap`: 3 designs × light/dark, both languages; long and Japanese names, fewer than 5 songs, an empty year), byte by byte, and the shrunk picture for the window (720 px high, `Lanczos`).
  `the_yearly_box_opens_the_recap` (the box gets its hit and hover; the `swrap` exception in `tests/widget.rs` goes), Python twin `a_failed_recap_save_says_so`, `the_saved_recap_is_named` (`spotify-2026.png`, then "✓ name"; a name without
  ending gets `.png`; cancelled → nothing is written), `copying_says_so_only_if_it_worked`.
- [ ] **Step 2: Run** `cargo test --test widget --test dialog --test app` → FAIL.
- [ ] **Step 3: Implement** `_render_recap`, `RecapWindow`. `ask.rs` uses `IFileOpenDialog`, `IFileSaveDialog` and `MessageBoxW` on a thread of its own with its own COM (STA), so the widget goes on. The save dialog belongs to the recap window,
  otherwise that window, which is always on top, would hide it. The others have no owner (the widget lies below all windows) and are put on top.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: yearly recap".

### Task 5: Song search

**Files:** Create `rust/src/dialog/search.rs`; modify `rust/src/web/mod.rs`, `rust/src/web/parse.rs`, `rust/src/web/covers.rs`, `rust/src/app/dialog.rs`, `rust/src/app/menu.rs`, `rust/src/app.rs`, `rust/src/menu/mod.rs`, `rust/src/win/hotkeys.rs`,
`rust/tests/web.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`, `rust/tests/menu.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Consumes: `Sheet`, `Job`, `App::open_connect`.
- Produces: `pub struct FoundSong { pub uri: String, pub name: String, pub artist: String, pub secs: f64, pub cover: Option<String> }`; blocking `Web::search(&self, q: &str) -> Result<Vec<FoundSong>, WebError>` (with small covers already loaded),
  `Web::play_song(&self, uri: &str) -> Result<(), WebError>`, `Web::queue_song(&self, uri: &str) -> Result<(), WebError>`; `Action::Search`, `Shortcut::Search` (id 6, Ctrl+Alt+S); `Deed::{Search(String), PlaySong(String), QueueSong(String), Reconnect}`.

- [ ] **Step 1: Tests.** `the_search_asks_for_8_songs` (address and smallest cover, made-up `Http`), `odd_replies_do_not_stop_the_search` (`null` rows, no cover, no artist, no name, no `uri` → that row is left out), `a_song_is_queued_once` (a dropped connection
  after sending doesn't repeat it). In the window: `enter_searches`, `empty_text_does_not_search`, `results_make_the_window_higher`, `the_newest_search_wins`, `a_late_answer_to_a_closed_window_is_dropped`, `errors_are_shown` (`err_http` with the code or "?",
  `s_none`), `without_an_account_it_offers_to_connect`, `without_permission_it_offers_to_reconnect` (`need_scope`; Play opens the song in Spotify), `without_premium_spotify_opens_the_song` (403 and 404 → `s_premium`), `queueing_says_so`.
  Menu: `every_page_matches_python` with the quick button switched on; `the_search_shortcut_opens_the_window`.
- [ ] **Step 2: Run** `cargo test --test web --test dialog --test app --test menu` → FAIL.
- [ ] **Step 3: Implement** `SearchDialog`, `search`, `play_uri`, `queue_uri` (wakes the polling thread afterwards). Row: cover 40 px radius 8, name cut to 48 characters, artist to 40, " · " and the time; the two small buttons on the right.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: song search".

### Task 6: Song details

**Files:** Create `rust/src/dialog/song.rs`; modify `rust/src/web/mod.rs`, `rust/src/web/parse.rs`, `rust/src/app.rs`, `rust/src/app/dialog.rs`, `rust/src/app/menu.rs`, `rust/src/share.rs`, `rust/tests/web.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`.

**Interfaces:**
- Consumes: `Index::song`, `Job`, `Web::current`, `Web::liked`.
- Produces: `pub struct SongInfo { pub artists: Vec<(String, Option<String>)>, pub album: String, pub album_uri: Option<String>, pub kind: Option<AlbumKind>, pub release: Option<(String, bool)>, pub secs: Option<f64>, pub track: Option<(u32, Option<u32>)>, pub disc: u32, pub explicit: bool, pub isrc: Option<String> }`
  (`release`: text and whether it is a full day); `Web::track(&self, id: &str) -> Result<(SongInfo, Option<Rgb>), WebError>`; `share::song_link(id: Option<&str>, title, artist) -> String`; `Deed::{OpenUri(String), OpenPage(Hit), OpenSong, CopyLink}`.

- [ ] **Step 1: Tests.** `the_cover_opens_the_details` (normal and mini mode; with Spotify closed it opens Spotify), `they_show_what_is_known_at_once` (duration, liked, own cover) and `the_rest_follows` (type, release "14 March 2025" / "14 Mart 2025" but "2025" and "2025-03" as they are,
  "3 / 12  ·  Disc 2", explicit, ISRC, larger cover), `each_artist_has_a_link`, `a_song_without_an_id_is_not_looked_up`, `a_failed_lookup_keeps_what_is_shown` (one log line without address or token), `my_listening_is_shown` (`hs_detail`, `sd_first`; found under
  another artist spelling), `the_link_is_the_songs_own_page_when_known` (also for "Copy link" in the menu), a pending pick from the queue shows without album, `a_late_answer_to_a_closed_window_is_dropped` for this window.
- [ ] **Step 2: Run** `cargo test --test web --test dialog --test app` → FAIL.
- [ ] **Step 3: Implement** `SongDialog`: cover 210 px radius 14, texts wrap at 330 px, links in the accent colour under the mouse. The lookup is `/tracks/{id}`; its largest cover is fetched through `net::read` with 10 s.
  The index is dropped again once this window has its lines.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: song details".

### Task 7: Search in the listening history

**Files:** Create `rust/src/dialog/history.rs`; modify `rust/src/widget/stats.rs`, `rust/src/widget/mod.rs`, `rust/src/app/list.rs`, `rust/src/app/dialog.rs`, `rust/src/app/menu.rs`, `rust/src/menu/mod.rs`, `rust/tests/dialog.rs`, `rust/tests/app.rs`, `rust/tests/widget.rs`, `rust/tests/menu.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Consumes: `Index::search`, `Totals`, `Sheet`.
- Produces: `HistoryDialog::new(look, pal, s, index: Index, empty: bool)`, `set_index(&mut self, index: Index)` (searches again); `Hit::SearchHistory`; `Action::SearchHistory`; `Deed::{SearchSpotify(String), RenewIndex}`.

- [ ] **Step 1: Tests.** `it_searches_220_ms_after_the_last_letter` and at once with Enter, Python twin `closing_history_cancels_its_pending_search`, `the_first_row_is_chosen`, `rows_can_be_chosen` (click; Up, Down, Page keys once Tab has reached the table; a row outside comes into view), `the_wheel_moves_three_rows`,
  `the_scrollbar_moves_the_table` (drag; a click beside it moves a page; no bar with 14 rows or fewer; stops at both ends), `details_and_years_follow_the_row` (`hs_detail`; bars from the first to the last year, also for the empty ones between; "'24"), `a_double_click_opens_spotify` (artist alone, or title and artist; also the button), `the_count_is_shown` (`hs_count`, `hs_none`),
  `without_data_it_says_so` (`hs_empty`), `long_text_stays_inside` in each column. `the_magnifier_opens_it` (hit and hover; the `shist` exception goes), menu page without grey row `hs_menu`.
- [ ] **Step 2: Run** `cargo test --test dialog --test app --test widget --test menu` → FAIL.
- [ ] **Step 3: Implement** `HistoryDialog`: 14 rows of 26 px (higher only if the text is), columns 330 (takes what is left), 90, 64, 50, 112, 112; numbers right, dates in the middle; artists with "♪  " in accent colour and semibold; chart 200 × 58.
  The index lives in the window, so closing it frees the memory; a search with an index older than 5 minutes asks for a new one
  (`RenewIndex`, answered with `set_index`).
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: history search".

### Task 8: Pictures of all windows side by side

**Files:** Modify `rust/tools/golden_draw.py`, `rust/tests/dialog.rs`, and what differs.

- [ ] **Step 1:** `golden_draw.py dialogs <folder>` opens each Python window with made-up data and takes its picture (`PrintWindow`), puts Rust's beside it (written by `tests/dialog.rs` when `COVERGLOW_SHEET` is set) → `rust/target/parity/dialogs.png`.
  Windows: connect (new, reconnect), search (8 results; no account), details, history with a chosen row, recap; each in 3 designs, light/dark and languages mixed, at 100% and 150%. No account, no real data.
- [ ] **Step 2: Look at each pair:** size within 4 px per side, same order, distances, colours and line breaks. Fix what differs, with a test for wrong distances where the number comes from Python.
- [ ] **Step 3: Run** `cargo test --test dialog` → PASS. **Step 4: Commit** "Rust port: windows compared with Python".

### Task 9: Import and delete

**Files:** Create `rust/src/app/import.rs`; modify `rust/src/app.rs`, `rust/src/app/menu.rs`, `rust/src/app/list.rs`, `rust/src/menu/mod.rs`, `rust/tests/app.rs`, `rust/tests/import.rs`, `rust/tests/menu.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Consumes: `Ask`, `Answer`, `Job`, `import_spotify_history`, `load_imported_history`.
- Produces: `Action::{Import, DeleteImport}`.

- [ ] **Step 1: Tests.** `an_import_shows_the_stats` (made-up export in a temporary folder: tab Stats, period all, list open, `imp_ok` with its numbers, the totals include it), `a_file_without_music_says_so` (`imp_none`, empty line, `imp_hint`), `a_failed_import_changes_nothing` (broken zip, JSON
  that is no list, file locked by another program; `imp_fail`, one log line, the earlier `stats_import.json` byte for byte the same), `cancelling_does_nothing`, Python twin `imported_data_can_be_deleted` (No keeps it, Yes deletes file and numbers; a file that can't be deleted → message, and the numbers stay),
  `the_widget_goes_on_while_a_question_is_open` (ticks and draws), `only_one_import_at_a_time`. Menu pages without grey rows: `MENU_LATER` keeps only `t_start`.
- [ ] **Step 2: Run** `cargo test --test app --test import --test menu` → FAIL.
- [ ] **Step 3: Implement** `_import_data`, `_delete_import`. Reading the export and loading the result both run in the `Job`. A new import or a deletion gives the open history window a new index (`set_index`).
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: import and delete".

### Task 10: Stage check

- [ ] **Step 1: Run** all tests, clippy, `test_core.py`; `git diff 9938df7 --stat -- . ':!rust' ':!docs'` → empty. `smoke.rs` opens every window with a made-up `Http`, types into a field and closes them; handles and GDI objects don't grow.
  `grep -rn "refresh_token\|access_token\|Bearer" rust/src` → read every hit: none reaches the log.
- [ ] **Step 2:** Every test in `test_core.py` has its Rust twin, except those for updates and the installer (Stage 7); list the exceptions by name in the ledger.
- [ ] **Step 3:** One fresh reviewer for the whole stage; fix what is important, test first.
- [ ] **Step 4: Build** the exe, put it in `dist\rust-preview`, commit "Rust port: stage 6 done". Show `dialogs.png` to the user and ask them to try: the search with Play and Add to queue, the cover, the magnifier, a year's recap with Copy and Save, the connect window, and import and delete with their own export
  (the test copy has its own data; the real app's stats aren't touched).
