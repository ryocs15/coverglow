# Toast with Hover Buttons Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The song toast gets heart, previous and play/pause buttons on hover, closing by right-click, a play count, a "Show in games" setting and an optional "Up next" toast.

**Architecture:** `widget/toast.rs` draws a `SongToast` value and tells where its buttons are; `app/toast.rs` decides when a toast comes and what the mouse does. Buttons call the widget's own actions (`App::act`, `App::like`). "Up next" reads the queue `web/` already holds.

**Tech Stack:** Rust 2024, the crate's own drawing code; no new library.

**Spec:** `docs/superpowers/specs/2026-12-30-toast-hover-design.md`

## Global Constraints

- **Tests run only when the user says so.** Until then a "check" step is `cd rust; cargo check --locked --all-targets` with no error or warning. Tests are still written before the code. Task 6 runs them all.
- One commit, after Task 6 has passed. Push only with the user's yes.
- The toast stays 340 x 88 (`TOAST`), the title's room and the skip button (`TOAST_NEXT`) stay as they are.
- At rest, without a count, the picture equals today's (`toasts_match_python`).
- No hover buttons over a fullscreen program; only skip takes clicks there.
- `toast_games` default `true`; `toast_next` default `false`.
- No new request to Spotify except the next song's cover. No test contacts Spotify, lrclib or GitHub.
- Every new text in `lang/en.json` and `lang/tr.json`; `string_tables_have_the_same_keys` expects 260 keys now, 264 at the end.
- Keep each file's line endings (most are CRLF).

## Review Focus

1. The toast appears under a mouse that doesn't move (no `Move` event): the buttons still show. Task 2.
2. A game starts or a new song comes while the mouse is on the toast: no hover buttons over the game; over the desktop they stay. Task 2.
3. `Leave` gets lost: the buttons go away by the next look at the mouse (0.25 s). Task 2.
4. The queue still belongs to the song before: no "Up next" with a wrong song. Task 5.
5. The user seeks back after "Up next" was shown: it doesn't come a second time for this song. Task 5.

---

### Task 1: Draw the new toast

**Files:** Modify `rust/src/widget/toast.rs`, `rust/src/widget/mod.rs` (exports), `rust/src/app/toast.rs` (caller), both `rust/lang/*.json`. Test: `rust/tests/toast.rs`, `rust/tests/lang.rs` (262).

**Interfaces — Produces:**

```rust
pub enum ToastLabel { Playing, Paused, Next }          // Clone, Copy, PartialEq, Eq, Debug
pub struct ToastButtons { pub like: Option<bool>, pub hover: Option<Hit> } // like None: no heart
pub struct SongToast<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub label: ToastLabel,
    pub plays: Option<u64>,
    pub next_cover: Option<&'a Rgb>,                   // used with ToastLabel::Next instead of the widget's cover
    pub buttons: Option<ToastButtons>,                 // Some: the mouse is on it
}
pub fn track_toast(&mut self, t: &SongToast, size: (usize, usize)) -> Rgba
/// Logical pixels. Like (if `like`), Prev, Play, and always Next.
pub fn toast_buttons(like: bool) -> Vec<HitBox>
```

- [x] **Step 1: Write the tests** in `tests/toast.rs`. `toasts_match_python` passes `plays: None, buttons: None, label: Playing`.
  - `toast_buttons_are_where_they_are_drawn`: for scales 0.6, 1.0, 1.5 and the three designs, for each box of `toast_buttons(true)`: it lies inside 340 x 88; the pictures with `hover: Some(box.hit)` and `hover: None` differ, and only inside that box (one pixel of margin).
  - `without_a_heart_the_others_move_left`: `toast_buttons(false)` holds `Prev, Play, Next`, and its `Prev` box equals the `Like` box of `toast_buttons(true)`.
  - `the_play_count_is_never_cut`: with a 200 letter artist, the pictures for `plays: Some(37)` and `Some(38)` differ; with `plays: None` and `Some(1)` they are equal.
- [x] **Step 2: Implement.** Boxes: 28 x 28 around x = 100, 136, 172 at y = 64; `Next` is `TOAST_NEXT..340` x `0..88`. Icons 15 px: `HEART` / `HEART_FULL` (liked: `primary`, else `on_surface_variant`), `PREV`, `PAUSE` while the label is `Playing`, else `PLAY`. Highlight: circle of radius 14 (skip: 18 around its icon) in `on_surface`, alpha 26. The buttons replace the artist line. Count: `" · "` + text `t_plays`, from 2 on; the artist is fitted into what is left.
  Texts: `up_next` "UP NEXT" / "SIRADAKİ"; `t_plays` "{n} plays" / "{n} çalma".
- [x] **Step 3: Check** (see constraints).

### Task 2: Mouse on the toast

**Files:** Modify `rust/src/app/toast.rs`. Test: `rust/tests/app.rs`.

**Interfaces — Consumes:** Task 1. `App::act(Hit, f64)`, `App::like() -> bool`, `Web::can_like()`, `Web::refresh_now()`, `Desktop::set_cursor(Pane, bool)`.
**Produces:** in `Toast`: `shows: Shows` (`enum Shows { Message, Song, Next }`, replaces `song: bool`), `inside: bool`, `hover: Option<Hit>`; `fn redraw_toast(&mut self, now: f64)` draws the song toast that is showing from these fields and `seen`.

- [x] **Step 1: Write the tests** (song toast showing, mouse at the centre of a box of `toast_buttons`):
  - `the_toasts_hover_buttons_work`: connected, with a known like state: a click on Prev and on Play sends exactly `[Command::Prev, Command::Toggle]`; on the heart, one `/me/library` request; after each the toast still shows and nothing was opened.
  - `the_toast_shows_its_buttons_under_the_mouse`: `Move` draws once more and sets the hand on a button; `Leave` draws once more. A second `Move` on the same button draws nothing.
  - `a_still_mouse_shows_the_buttons` (focus 1): only `under_mouse = Some(Pane::Toast)`, no event: drawn again within 0.3 s. Setting it to `None` without `Leave` (focus 3): drawn again within 0.3 s.
  - `no_hover_buttons_over_a_game` (focus 2): in a game `Move` draws nothing; a click at the heart's place sends nothing. On the desktop, a new song under a resting mouse keeps `inside`.
  - `without_a_login_there_is_no_heart`: a click at x = 100, y = 64 sends `Command::Prev` and opens no window.
  - `a_right_click_closes_the_toast`: for a song and for a message: hidden 0.6 s later, `opened` empty.
- [x] **Step 2: Implement** in `toast_event`: `Move`, `Leave`, `Press`, `DoubleClick`, `RightClick`. `hold_toast` sets `inside` from `pane_at_cursor()`; `present` clears it over a fullscreen program; hiding clears `inside` and `hover`. A heart whose song isn't known yet: `refresh_now()`, nothing else. The other clicks stay as they are.
- [x] **Step 3: Check.**

### Task 3: Play count

**Files:** Modify `rust/src/app/toast.rs`. Test: `rust/tests/app.rs`, `rust/tests/index.rs`.

**Interfaces — Consumes:** `song_totals(&Days, &Days, &str, &str) -> Option<Totals>` (`plays: u64`). **Produces:** `Toast.plays: Option<u64>`, looked up once in `show_song_toast`, kept for redraws.

- [x] **Step 1: Write the tests.** `the_toast_counts_earlier_plays`: `stats.json` with 3 plays of the next song: `App::toast_plays() -> Option<u64>` (for tests, like `last_message`) is `Some(3)`; an unknown song gives `None`.
  In `tests/index.rs`, `#[ignore = "measures"]` `a_play_count_is_quick`: 3,650 days of 40 songs, a title that isn't there; prints the milliseconds.
- [x] **Step 2: Implement.**
- [x] **Step 3: Check.** The measurement runs in Task 6 in a release build. Over 5 ms: look it up in a `Job` started by `show_song_toast`, picked up in `wake_toast`, followed by `redraw_toast`.

### Task 4: The two settings

**Files:** Modify `rust/src/app.rs` (`set_defaults`), `rust/src/menu/mod.rs` (`notifications_page`), `rust/src/app/toast.rs`, both `rust/lang/*.json`, `rust/tools/python_app.py` (`CHANGES`), `rust/tools/golden_draw.py` (`menu`), `README.md`. Test: `rust/tests/app.rs`, `rust/tests/lang.rs` (264).

- [x] **Step 1: Write the tests.** `song_toasts_can_be_off_in_games`: `toast_games: false` and a game: a new song shows nothing, `Shortcut::Louder` still shows its message; without the game the song toast comes. Extend `each_setting_of_the_menu_takes_effect` with `("", "Show in games", "toast_games", json!(false))` and `("", "Show the next song early", "toast_next", json!(true))`.
- [x] **Step 2: Implement.** Two `only_if(notify, s.toggle(..))` rows right below `m_notify`: `m_tgames` "Show in games" / "Oyunlarda göster", `m_tnext` "Show the next song early" / "Sıradaki şarkıyı önceden göster". One function decides for both toasts:
  `fn song_toast_place(&self) -> Option<Option<Rect>>`: `None` = none now (switched off, widget in view, game with `toast_games` off, a `once` message showing); `Some(fullscreen)` otherwise.
- [x] **Step 3: Keep the menu comparison.** `CHANGES` adds the same two toggle rows (ids `t_tgames`, `t_tnext`) and four texts to the Python menu; the settings of `golden_draw.menu` get both keys. Run `python rust/tools/golden_draw.py menu` (it draws pictures, it runs no test). Expected: `menu: <n> cases`.
- [x] **Step 4: README:** the "Track toasts" line also names the hover buttons, the play count and "Up next".
- [x] **Step 5: Check.**

### Task 5: "Up next"

**Files:** Modify `rust/src/app/toast.rs`, `rust/src/app.rs` (`tick`). Test: `rust/tests/app.rs`.

**Interfaces — Consumes:** `song_toast_place` (Task 4), `ToastLabel::Next`, `next_cover` (Task 1), `Shows::Next`, `redraw_toast` (Task 2); `Web::lists()` (`queue`, `offline()`), `Web::current()` (`name`), `Web::want_covers(&[&str])`, `Web::cover(&str) -> Option<Arc<Rgb>>`, `Player::skipping()`.
**Produces:** `fn toast_next_song(&mut self, now: f64, playing: bool, pos: f64, end: f64)`, called in `tick` right after `toast_song`; `Toast.next: Option<QueueItem>`, `Toast.next_told: bool` (cleared by a new song).

- [x] **Step 1: Write the tests** (fake Spotify: song "S", queue "A", "B", "C"; `toast_next: true`; `end = 200`):
  - `the_next_song_is_shown_early`: at 189 s nothing; at 191 s a toast; hidden 6 s later; after seeking back to 191 s nothing (focus 5).
  - `no_next_song_when_it_makes_no_sense`: nothing at 191 s for each of: `toast_next` off, paused, `repeat = 1`, `end = 25` at 16 s, an empty queue, offline, `current` naming another song (focus 4), widget in view, a game with `toast_games` off. Nothing at 198 s if it wasn't shown before.
  - `the_next_toast_has_only_the_skip_button`: `Move` over it draws nothing; a click at the heart's place does what a click on a song toast does; skip sends `Command::Next`.
  - `the_next_cover_comes_later`: drawn once more when the cover has arrived, then no more.
- [x] **Step 2: Implement.** It comes when `3.0 < end - pos <= 10.0`; it stays 5.0 s. Look at the cheap conditions first: `lists()` copies the lists and `tick` runs up to 60 times a second.
- [x] **Step 3: Check.**

### Task 6: Run everything, when the user says so

- [x] **Step 1:** Ask the user. Then draw the comparisons `menu` and `toast` again if their Python side changed.
- [x] **Step 2:** In parallel groups: `cargo test --locked` (all files) and `cargo clippy --all-targets --locked -- -D warnings`. Expected: 0 failed, no remarks. This run also covers the earlier audit and toast fixes.
- [x] **Step 3:** `cargo test --release --locked --test index a_play_count_is_quick -- --ignored --nocapture`. Expected: under 5 ms, else the `Job` of Task 3.
- [x] **Step 4:** For each new test, break the line it guards once and see it fail (the tests could not be watched failing earlier).
- [x] **Step 5:** Look at one picture per design at rest and on hover.
- [x] **Step 6:** Commit (short English message). The user tries it in real use: hover, a game, "Up next".
