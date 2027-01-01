# Coverglow

Coverglow: a Material You style Spotify desktop widget for Windows, written in Rust.
Reply to the user in the language they write in (the maintainer writes in Turkish).

## Project
- The app is the crate `rust/` (library `coverglow` + program `Coverglow`, edition 2024). Windows 10 / 11.
  Main dependencies: `windows`, `ureq`, `serde_json`; FreeType 2.14.3 is compiled in from `rust/vendor`.
- Up to 1.4.1 it was one Python file: branch `python-1.4` (commit 9938df7). Look and behaviour of 2.0 are the
  same on purpose; many tests compare with that version. Design: `docs/superpowers/specs/2026-12-29-rust-port-design.md`.
- Git repo: github.com/ryocs15/coverglow.
  git: `%LOCALAPPDATA%\Programs\MinGit\cmd\git.exe`, gh: `%LOCALAPPDATA%\Programs\GitHubCLI\bin\gh.exe`

## Architecture
- **App and desktop:** `App<D: Desktop>` (`app.rs`, `app/`) holds everything that happens; the trait `Desktop` is all it
  asks of Windows and Spotify. The real one is `win/host.rs`, tests use a made-up one (`tests/app.rs`).
- **Loop:** `win/host.rs` waits for the next event or `App::due()`; `App::tick` returns when to come back:
  `frame_ms()` while something moves (setting "Animation smoothness"), 200 ms while playing, 450 ms idle, slow when
  the widget is fully covered. Drawing must stay cheap.
- **Threads, no async:** slow work (internet, files, Windows' own dialogs) runs as a `Job` (`job.rs`); a tick picks up
  its result. Nothing on the UI thread waits for the internet.
- **Drawing:** `draw/` is Pillow's integer code in Rust (pixels equal to Python's), text with FreeType
  (`draw/text.rs`: Japanese / Korean / emoji fallback fonts). `Painter` and `Style` know the design language.
- **Coordinates** are logical px; physical = value x scale (dpi x size setting).
- **What is drawn when:** `App::render` compares a `Drawn` value with the last one. New visual state belongs in
  `Drawn` (or `ListKey`), otherwise it doesn't show. The progress strip and the scrolling title update partially.
- **Data sources:** `media.rs` (GSMTC: track, cover, commands), `web/` (Spotify: PKCE login, queue, like, search,
  devices), `volume.rs` (Core Audio: Spotify's volume, peak meters), `lyrics.rs` (lrclib.net), `win/hotkeys.rs`.
  All requests go through `net::Http`, which tests replace.
- **UI parts:** `widget/` (normal, mini, the list card with its tabs, toast, share card, recap), `menu/` (right-click menu:
  `rows()` gives each page's rows, `panel.rs` draws them, `app/menu.rs` acts), `dialog/` (windows with a title bar, built
  on `Sheet`; the text field is Windows' own EDIT control, `win/dialog.rs`).
- **Updates:** `update.rs`: `latest_release()` -> `pick_update()` (newer tag, CoverglowSetup.exe from this repo with a digest
  only); menu "Update to ..." -> `app/update.rs`: `download_update()` checks size + GitHub's SHA-256, then the installer runs
  silently (`installer_args()`: `/VERYSILENT /DIR=<exe folder> /RELAUNCH=1`, scope from the folder); `Coverglow.iss` restarts the app.
- **Colors:** Material You palette from the album cover (`palette.rs`). Don't hard-code colors.
- **Design language:** setting `ui` = `material` / `shadcn` / `neu`. shadcn: corners at most 10 px, Geist font, colors from
  shadcn-ui/ui `themes.ts`. neu (Neumorphic): the RYOCS themes, Poppins font, raised and sunken shapes.
- **Language:** `rust/lang/<code>.json` (tr, en, es, pl). Add every new string to all, use it via `App::t("key")`.
  Code comments, logs and docs are in English.
- **Settings:** `config.json` (defaults in `set_defaults`, `app.rs`; the refresh token is encrypted for the Windows user).
  Files are in `%APPDATA%\Coverglow`: config.json, stats.json (live stats), stats_import.json (imported Spotify history),
  history.json, last_track.json, widget.log, and `cache/` (disposable). Formats are the same as in 1.4.
  A file that can't be read is never overwritten (`store.rs`: `set_aside`), except in `cache/`.
- **Two kinds of builds:** without the feature `real-data` it is a dev build: folder `%APPDATA%\Coverglow-dev`, own mutex, no
  startup entry, no updates. Only `rust/tools/release.ps1` builds the real one.

## Rules
- The refresh_token in `config.json` is secret: never print, log or commit it. Personal data files must
  stay in `.gitignore`.
- Don't send commands that play/change the user's music (play, queue, transfer, seek) for testing on your
  own; ask first if needed.
- If you call the Spotify Web API from a script, stop the running exe first (`Stop-Process -Name
  Coverglow`) and restart it afterwards: two copies can clash when the token refreshes.
- Spotify notes: the old `/me/tracks` endpoint returns 403, `/me/library` is used. Playback control needs
  Premium. If you add a new scope the user must reconnect their account; say so.
- Don't break existing features: mini mode, growing upward at the bottom of the screen, toast over
  fullscreen apps, glass background, Discord ducking, stats caches, the menu keeping its bottom edge when
  it opens upward.

## Workflow
1. Read the relevant code, then change it. Use existing helpers and patterns.
2. Write the test first. `cd rust; cargo test`, and `cargo clippy --all-targets` without remarks. No test may contact
   Spotify, lrclib or GitHub, touch the real clipboard or the real startup entry, or show a file dialog.
   The picture tests need `python rust/tools/golden_draw.py` once per PC (it draws with the Python app from git).
   GitHub runs the tests that need no pictures (`.github/workflows/check.yml`).
3. Release: bump the version in `rust/Cargo.toml`, `rust/coverglow.rc` and `Coverglow.iss` (a test checks they agree), then
   `powershell -ExecutionPolicy Bypass -File rust\tools\release.ps1` -> `dist\CoverglowSetup.exe`. Publish only with the
   user's approval. The user starts exe and installer.
4. Commit and push (short English commit message).
5. At the end, state clearly what you changed, what you tested and what you couldn't try in real use.
