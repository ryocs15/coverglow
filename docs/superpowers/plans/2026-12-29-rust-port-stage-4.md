# Coverglow 2.0 Rust port, Stage 4: the menu and what it switches Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A right click opens the same menu as in 1.4.1, equal pixel for pixel, and everything in it works that
needs no Spotify account and no text input.

**Architecture:** The user asked for the menu right after trying Stage 3, so it moves ahead of the list card. The
menu is data (rows built from the app's state) plus one drawing function, as in Python; a click yields an
`Action` that `App` carries out. The app gets two more windows (menu, toast), so `Desktop` calls name the
window they mean. Mini mode, toasts, hotkeys, sleep timer, alarm, ducking and sharing are ported with it,
because the menu switches them.

**Tech Stack:** as in Stage 3. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## Order of the stages from here (changed on the user's wish)

| Stage | Contents |
|---|---|
| **4 (this one)** | the menu with all pages, mini mode, toasts, hotkeys, sleep timer, alarm, ducking, share link and card, language |
| 5 | Spotify account, likes, the list card with its tabs, transfer to a device |
| 6 | dialogs with text or tables: search, search history, song details, connect, recap, import |
| 7 | updates, installer, release |

## The menu's items after this stage

| Works | Shown greyed out until its stage |
|---|---|
| Mini, Lock, Share, Spotify (quick buttons) | Search (6) |
| Appearance: all of it | Search history (6) |
| Widget: layer, mini, lock, animations | Widget: list on/off and rows (5) |
| Sleep timer, Alarm with its time window, Lower while talking | Transfer to device (5) |
| Notifications with preview | "On this day" reminder (5) |
| Keyboard shortcuts (Ctrl+Alt+P, arrows) | the shortcuts S (search, 6) and L (like, 5) |
| Language, Close, version | Spotify account (5) |

"Start with Windows" is greyed out in dev builds: they must not change the real entry.

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7. Never edit `coverglow.py`, `test_core.py`, `tools/*.py`,
  `Coverglow.iss`, `Coverglow.spec`.
- English only in code, comments, logs, commits. UI text only from `rust/lang/*.json`.
- Pictures (menu pages, toasts, mini mode, share card) are byte-equal to Python's, from `golden_draw.py`; greyed-out rows
  use the app's own disabled look, compared with Python rows whose `disabled` is set.
- **Two apps run side by side.** Ducking, sleep timer and alarm change Spotify's volume or playback, and both apps can only
  register a shortcut once. In dev builds these four start switched off, whatever the copied settings say, and only the
  user turns them on.
- Never send media or volume commands from a test or a tool. Tests of these features use the made-up desktop.
- Builds without `real-data` never write outside `%APPDATA%\Coverglow-dev` and `Pictures\Coverglow` (share card, on a click).
- A panic never leaves Spotify's volume low: `vol_restore` is saved before the volume goes down, as in Python.
- Commits: short English message ending with the current attribution line, on branch `rust-port`. The user starts the exe.

## Review Focus

1. **The menu near a screen edge, on another monitor, or higher than the screen**: it opens upward or inward, keeps its bottom
   edge when pages change, scrolls. Pinned in Task 3: `the_menu_stays_on_the_screen`.
2. **The menu loses focus, or the click lands elsewhere**: it closes and never stays behind. Pinned in Task 5:
   `the_menu_closes_when_it_should`.
3. **Spotify's volume after everything that lowers it** (talking during a sleep fade, the app killed while ducked, a volume key
   during the restore): the user's own volume comes back. Pinned in Task 7 by five Python tests.
4. **Toasts over a fullscreen game**: visible, clicks go to the game except on the skip button. Pinned in Task 6.
5. **Mini mode at the bottom of the screen**: growing back goes upward, never under the taskbar. Pinned in Task 2.

## File Structure

```
rust/src/
  widget/mini.rs        mini mode's picture, the scrolling title
  menu/mod.rs           rows of every page from the app's state, Action
  menu/panel.rs         drawing, hover, scrolling, sliding choice, place on the screen
  toast.rs              track toast and short messages: picture, fade, hold
  sound.rs              ducking, sleep timer, alarm: who may change the volume, and back to what
  share.rs              link, card, clipboard, picture file
  dialog/mod.rs         base of the dialog windows; dialog/alarm.rs the alarm's time
  win/hotkeys.rs        global shortcuts on their own thread
  win/window.rs         several windows, keyboard events, click-through
```

---

### Task 1: Several windows

**Files:** Modify `rust/src/win/window.rs`, `rust/src/app.rs`, `rust/src/win/host.rs`, `rust/tests/window.rs`, `rust/tests/app.rs`.

**Interfaces:**
- Produces: `pub enum Pane { Widget, Menu, Toast }`; every window call of `Desktop` takes a `Pane` first; `open(pane, size)`,
  `close(pane)`; `App::event(pane, e, now)`. `Kind { Desktop, Popup, Overlay }` for `LayeredWindow::new` (popup: takes the
  keyboard; overlay: no owner, always on top). New events `Key(Key::Escape | Key::Back)`, `FocusLost`;
  `set_click_through(on: bool)`.

- [ ] **Step 1: Tests:** `windows_do_not_mix_their_events`, `keys_and_focus_become_events`, `a_click_through_window_lets_clicks_pass`
  (its `WS_EX_TRANSPARENT` style), all Stage 3 app tests with the new signatures.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: several windows".

### Task 2: Mini mode

**Files:** Create `rust/src/widget/mini.rs`; modify `widget/mod.rs`, `widget/normal.rs` (small volume overlay, thin line), `app.rs`;
`golden_draw.py` part `mini`.

**Interfaces:**
- Produces: `Widget::set_mini(bool)`, `height(&self) -> f64`, `marquee(&mut self, base: &Rgba, seconds: f64) -> Option<(Rgba, i32, i32)>`
  (the scrolling title and its place); `App::toggle_mini(now)`; `fn grow(old: Rect, new_h: i32, work: Rect) -> (i32, bool)`
  (`_keep_on_screen`: new top, bottom edge kept).

- [ ] **Step 1: Tests:** `mini_mode_matches_python` (3 designs x light / dark x 3 backgrounds; long, Japanese and no title; closed
  Spotify; each hover; volume; sleep timer; scrolling title at 6 moments; the thin progress line). `the_widget_grows_upward_at_the_bottom`
  (values from `_keep_on_screen`, also with the taskbar at the top). `a_double_click_switches_with_a_transition` (0.26 s, corner 40 ↔ 28;
  the window moves with the first picture when growing, with the last when shrinking).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_render_mini`, `_make_marquee`, `_render_marquee`, the mini branches of `_draw_volume`,
  `_render_strip`, `_transition`, `_morph_step`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: mini mode".

### Task 3: The menu's rows and picture

**Files:** Create `rust/src/menu/mod.rs`, `rust/src/menu/panel.rs`, `rust/tests/menu.rs`; `golden_draw.py` part `menu`.

**Interfaces:**
- Produces:
  - `pub enum Page { Main, Look, Widget, Notifications, Keys, Duck, Sleep, Alarm, Devices, Account, Language, Share }`;
    `pub enum Action { Set(&'static str, Value), Scale(f64), Mini, Open(Page), Back, OpenSpotify, Sleep(u32), Alarm(bool), AlarmTime, DuckApp(String, bool), Language(Lang), PreviewToast, ShareLink, ShareCard, Startup(bool), Quit }`.
  - `pub enum Row { Quick(..), Nav { .. }, Toggle { .. }, Choice { .. }, Swatches { .. }, Radio { .. }, Action { .. }, Info { .. }, Header(..), Title(..), Line }`
    with label, value, icon, `disabled`, and the `Action` of a click.
  - `pub struct MenuState<'a>` (settings, language, sleep minutes, mini, apps with sound, version, dev build) and
    `pub fn rows(page: Page, s: &MenuState) -> Vec<Row>` (`MenuPanel.items`).
  - `pub struct Panel` with `new(dirs, look, at: (i32, i32), work: Rect)`, `draw(&mut self, rows, pal, behind, now) -> Picture { img, pos, moving }`,
    `hit(x, y) -> Option<Action>`, `hover(x, y) -> bool`, `scroll(up)`, `open(page)`, `back() -> bool`.

- [ ] **Step 1: Tests:** `every_page_matches_python` (11 pages x 3 designs x light / dark at scale 1 and 1.5, glass for the main and look pages, both
  languages, a hovered row of each kind, disabled rows, a sliding choice at 4 moments, a scrolled page): pictures, positions and click areas.
  `rows_match_python` (label, value, icon, on / off of every row). `the_menu_stays_on_the_screen` (corners, second monitor with negative
  coordinates, a screen lower than the menu; Python's `_place`).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `items`, `render`, `_switch`, `_place`, `_slide_pos`, `_hit`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: the menu's pages".

### Task 4: Language and look from the menu

**Files:** Modify `rust/src/app.rs`, `rust/tests/app.rs`.

**Interfaces:** Produces `App::act_on(&mut self, a: Action, now: f64)` for `Set`, `Scale`, `Language`, `Mini`, `OpenSpotify`, `Quit`.

- [ ] **Step 1: Tests:** `each_setting_of_the_menu_takes_effect`: for every `Set` row of the pages Look and Widget: the setting is saved, and what
  Python does follows (new picture, colour fade for theme and accent, alpha for opacity, layer change, new tick rate).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the twins of `_set*`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: settings from the menu".

### Task 5: Opening, using and closing the menu

**Files:** Modify `rust/src/app.rs`, `rust/src/win/host.rs` (the plain Windows menu goes), `rust/tests/app.rs`.

- [ ] **Step 1: Tests:** `a_right_click_opens_the_menu_at_the_mouse`, `a_second_right_click_moves_it`, `pages_fade_over` (alpha 170, 95, new page at 165, 220,
  255), `escape_goes_back_then_closes`, `the_menu_closes_when_it_should` (focus lost, button pressed outside, an action that closes),
  `a_closed_menu_leaves_nothing` (no timers, window gone), `the_widget_goes_on_under_the_menu`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `__init__`, `_watch`, `_fade`, `_page_fade`, `_on_focus_out`, `_on_click`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: the menu works". From here the user can try it.

### Task 6: Toasts

**Files:** Create `rust/src/toast.rs`, `rust/tests/toast.rs`; modify `app.rs`, `win/desktop.rs`; `golden_draw.py` part `toast`.

**Interfaces:**
- Produces: `pub struct Toast` with `show_track(..)`, `refresh(..)`, `show_message(icon, text, value: Option<f64>, sub: Option<&str>, hold_ms, fullscreen)`,
  `step(now) -> Option<f64>` (next due), `click(x) -> ToastClick { Next, OpenSpotify, Close }`; `desktop::fullscreen(own) -> Option<Rect>`,
  `visible_cursor()`, `toast_xy(area: Rect, w, h, corner: &str, margin) -> (i32, i32)`.

- [ ] **Step 1: Tests:** Python twins `toast_goes_to_the_chosen_corner`, `toast_over_a_game_only_takes_clicks_on_next`. `toasts_match_python` (track with
  and without cover, message, message with volume bar, two lines; 3 designs). `a_toast_comes_for_a_new_song_only` (not for the first song after
  the start, not for a late cover, not with the mouse on the widget, always over a fullscreen app), `hovering_keeps_it`, `the_skip_button_skips`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `Toast`, `fullscreen_info`, the toast part of `_tick_body`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: toasts".

### Task 7: Sleep timer, alarm, ducking

**Files:** Create `rust/src/sound.rs`, `rust/tests/sound.rs`; modify `app.rs`, `seed_dev.rs` (the four switches of the constraint above).

**Interfaces:**
- Produces: `pub struct Sound` with `tick(&mut self, now, clock: LocalTime, st: &TrackState, playing: bool, cfg: &Config, d: &mut impl Speaker)`,
  `set_sleep(minutes: u32, now)`, `sleep_minutes(now) -> Option<u32>`, `user_changed_volume()`, `busy() -> bool`; `pub trait Speaker { volume, set_volume, peak, send, open_spotify }`
  (a part of `Desktop`).

- [ ] **Step 1: Tests:** Python twins `duck_never_ratchets_the_volume_down`, `sleep_timer_while_ducked_restores_the_real_volume`,
  `volume_key_during_a_duck_restore_forgets_the_old_volume`, `volume_stays_down_until_the_pause_after_a_sleep_fade`,
  `volume_left_low_by_a_killed_run_is_restored` (moved here). `ducking_matches_python`, `the_alarm_matches_python`: volumes and commands of 400 made-up
  ticks each, equal to Python's. `the_alarm_rings_once_a_day`. `a_dev_copy_starts_with_these_off` (in `seed_dev`).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_vol_mark`, the ducking part of `_audio_tick`, `_duck_restore`, `_duck_choices`, `_sleep_tick`,
  `_finish_sleep`, `_alarm_tick`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: sleep timer, alarm, ducking".

### Task 8: Keyboard shortcuts

**Files:** Create `rust/src/win/hotkeys.rs`, `rust/tests/hotkeys.rs`; modify `app.rs`.

**Interfaces:** Produces `pub struct Hotkeys` with `start() -> Hotkeys` (thread with `RegisterHotKey`, unregistered on drop), `next(&self) -> Option<Shortcut>`,
`taken(&self) -> Vec<&'static str>` (used by another app: logged once).

- [ ] **Step 1: Tests:** `shortcuts_do_what_the_buttons_do`, `a_shortcut_shows_what_it_did` (`_hotkey_osd`: only while the widget can't be seen),
  `switching_them_off_gives_them_back` (registers an unusual test key, F24 with Ctrl+Alt+Shift, never the real ones).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: keyboard shortcuts".

### Task 9: Sharing and the alarm's time

**Files:** Create `rust/src/share.rs`, `rust/src/dialog/mod.rs`, `rust/src/dialog/alarm.rs`, `rust/tests/share.rs`, `rust/tests/dialog.rs`; modify
`picture.rs` (write PNG through WIC); `golden_draw.py` part `share`.

**Interfaces:**
- Produces: `share::link(song: &Song) -> String`, `share::card(..) -> Rgb` (1080 x 1350), `copy_text(&str) -> bool`, `copy_picture(&Rgb) -> bool`,
  `picture::write_png(path, &Rgb) -> io::Result<()>`, `share::file_name(title: &str) -> String`. `dialog::Window` (normal window with the design's colours and title
  bar, topmost, Escape closes, one of a kind) and `AlarmDialog`.

- [ ] **Step 1: Tests:** Python twin `share_card_says_copied_only_if_it_was`. `the_card_matches_python` (3 designs, with and without cover, long title),
  `file_names_are_allowed` (`<>:"/\|?*`, only forbidden characters, 60 letters, trailing dot), `the_png_reads_back_equal`. Clipboard calls are faked: a test
  must not replace what the user copied. `the_alarm_time_is_saved` (hour and minute, 00:00 and 23:59, wheel and arrows wrap around).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `_share_link`, `_share_card`, `copy_image_to_clipboard`, `_Dialog`, `AlarmDialog`. The dialog looks like
  Python's but is drawn with our fonts, so it is compared by eye, not by bytes. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: sharing, alarm time".

### Task 10: Stage check

- [ ] **Step 1: Run** all tests, clippy, `test_core.py`; `git diff 9938df7 --stat -- . ':!rust' ':!docs'` → empty; extend `smoke.rs`: opens the menu, walks through
  every page, shows a toast, closes; handles are back.
- [ ] **Step 2:** `golden_draw.py sheet` also shows the menu's pages, mini mode and toasts, Python left, Rust right. Show it to the user.
- [ ] **Step 3: Build** the exe, put it in `dist\rust-preview`, commit "Rust port: stage 4 done". Ask the user to try each menu item, with the installed app's
  shortcuts and ducking switched off while testing these two.
