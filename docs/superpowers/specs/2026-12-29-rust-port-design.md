# Coverglow 2.0: Rust port, design

## Intent

Rewrite all of Coverglow (today `coverglow.py`, ~7,900 lines, Python 3.15 + Pillow + Tkinter + winrt +
pycaw) in Rust. The user picked Rust after a comparison (Rust, C++, C#/.NET, Go, staying on Python):
the app already draws its own pixels into a layered window and only uses Tkinter for events and six
dialogs, so a language with direct Win32/WinRT access and no runtime fits best. Expected gains (not
promised, not yet measured): one small exe instead of a 20.5 MB PyInstaller bundle, and far less RAM
than today's ~110 MB (102 MB app + 8 MB launcher process).

The user did not state a single main reason; treat "smaller and lighter, same app" as the goal.

## Goals

- **Same look:** every screen (normal widget, mini mode, queue/recent/lists/lyrics/stats tabs, toast,
  right-click menu, all dialogs, recap and share cards) looks the same in all three design languages
  (`material`, `shadcn`, `neu`), all backgrounds (solid, glass, translucent), light and dark, both UI
  languages (tr, en) and every scale.
- **Same behavior:** every feature in README.md "Features" and "Usage", every setting in
  `config.json`, every hotkey, every animation, the same timings (tick pacing, poll intervals, toast
  time), the same log events in the same line format (the hourly "internet, last hour" line word for
  word; exception text may differ from Python's `repr`).
- **Same data:** the Rust app reads and writes the files the Python app leaves in
  `%APPDATA%\Coverglow` with no conversion step: `config.json` (including the DPAPI-encrypted
  `refresh_token_enc`), `stats.json`, `stats_import.json`, `history.json`, `last_track.json`,
  `widget.log`, `cache/`. A user who updates from 1.4.x keeps settings, login, stats and history.
- **Same delivery:** ships as 2.0.0 through the existing updater: same `CoverglowSetup.exe` asset name,
  same repo, same Inno Setup `AppId` `{52846197-9AA4-4AF0-962C-FC389C3B927B}`, same install folder
  and `PrivilegesRequired=lowest`. A 1.4.x user clicks "Update to 2.0.0" and gets the Rust app.
- **English only in code:** identifiers, comments, log lines, commit messages, docs. UI text stays in
  the `tr` and `en` string tables, unchanged.

## Non-goals

- No new features, no redesign, no "while we're here" improvements. Bugs found during the port are
  ported as they are unless the user agrees to fix them (write them down in a list).
- No Python changes during the port (user's decision): the Python app is frozen at 1.4.1 (commit
  9938df7). That commit is the parity baseline for tests, renders and behavior; nothing is synced later.
- No other OS. Windows 10/11 x64 only.
- No change to the Spotify app registration, scopes, redirect URI (`http://127.0.0.1:8888/callback`) or
  the lrclib / GitHub endpoints.

## Anti-goals (a failure even if it works)

- A user loses stats, history or login after updating.
- The widget looks "close" but visibly different (other font weight, other blur, other corner radius,
  colours off).
- A broken 2.0.0 reaches 1.4.x users through auto-update before the user has run it.
- The Python app gets changed or broken during the port. It stays the released app until 2.0.0.

## Constraints

- Rules from `CLAUDE.md` carry over: never print, log or commit the refresh token; personal data files
  stay git-ignored; never send play/queue/transfer/seek commands for testing without asking; stop the
  running exe before scripts that call the Spotify Web API; publish only with the user's approval;
  don't launch the exe or installer from the shell, ask the user.
- Must keep working: mini mode, growing upward at the bottom of the screen, toast over fullscreen apps
  (and its skip button over games), glass background, Discord ducking, stats caches, the menu keeping
  its bottom edge when it opens upward, single instance (`Local\Coverglow` mutex), startup entry,
  desktop pinning (below windows, survives Win+D, hidden from taskbar/Alt+Tab).
- Rust stable, already installed on this machine (cargo, clippy, rustfmt).

## Approaches considered

1. **Side-by-side rewrite, checked against Python's own renders (chosen).** New Rust project in the
   same repo on a `rust-port` branch; Python untouched and still released. Parity is proven by
   rendering the same states in both apps and diffing the PNGs, and by porting `test_core.py` first.
   Ships once complete. Cost: nothing ships until the end.
2. **Piece by piece inside the Python app** (Rust library called from Python, released step by step).
   Rejected: much glue code thrown away, and the 20 MB bundle stays until the last piece.
3. **Rewrite and improve at once.** Rejected: makes "does it match?" impossible to check, and the
   user asked for the same look and behavior.

The user chose approach 1.

## Decisions (builder's starting point; marked "my call" were not discussed with the user)

- **Layout:** `rust/` folder in the repo, one Cargo package `coverglow`, one binary. Modules follow
  the Python classes' jobs (my call): `config`, `store` (json files, cache), `log`, `lang` (string
  tables), `palette` (Material You, shadcn, neu), `draw` (shapes, blur, shadows), `text`, `surface`
  (layered window), `widget` (render + input), `menu`, `toast`, `dialogs/*`, `media` (GSMTC),
  `spotify` (Web API + PKCE), `volume` (Core Audio), `lyrics`, `hotkeys`, `stats`, `import`,
  `update`, `win` (window helpers: pinning, monitors, fullscreen detection).
- **Win32 / WinRT:** Microsoft's `windows` crate for everything the Python code reaches through
  ctypes, winrt and pycaw (my call).
- **Drawing:** Pillow's own integer code (compositing, resize, blur, shapes) ported function by
  function, so the pixels are equal, not close (my call, changed 2026-12-29 from `tiny-skia` + `image`).
  Covers are still decoded by a crate.
- **Text:** FreeType 2.14.3, the version inside Pillow 13.0.0, built from source, with the app's own
  fallback order (`_fallback_order` / `font_coverage`); Geist and Poppins from `fonts/` (my call, changed
  2026-12-29 from DirectWrite: a test gave Pillow's exact pixels with FreeType).
- **Dialogs:** normal top-level windows like today (dark/light title bar via `style_titlebar`,
  topmost, Esc closes, one instance per kind), painted with the same drawing code. Text entry uses a
  native Win32 EDIT control styled with the palette colours, as Tk's `Entry` is a native-looking
  field today. The history table (`ttk.Treeview` + scrollbar) is redrawn by hand (my call).
- **Threads, not async:** worker threads plus channels to the UI thread; WinRT async calls are waited
  on in worker threads. No tokio (my call).
- **HTTP:** a small blocking client with gzip and native TLS (`ureq` or similar; my call), keeping
  today's network accounting (`http_read` counters, the hourly "internet, last hour" log line).
- **Data formats:** serde structs that accept every key Python writes and keep unknown keys when
  saving, so a file written by Rust still loads in Python 1.4.x (needed if a user rolls back).
- **Version:** 2.0.0.
- **Dev builds stay apart from the real app (my call):** until release, the Rust build uses its own
  data folder (`%APPDATA%\Coverglow-dev`, seeded from a copy of the real one), its own mutex
  (`Local\Coverglow-dev`) and its own Spotify login, so it can run next to the installed Python app
  and never touches its files or token. One flag switches to the real names; it exists from stage 1.
- **Release gating (my call):** 2.0.0 is uploaded first as a draft or prerelease, which the updater's
  `releases/latest` query skips; it becomes latest only after the user has run it and approves.

## Proving parity

- **Logic:** every test in `test_core.py` (70 today) gets a Rust twin with the same inputs and
  expected values, written before the code it tests.
- **Look:** a parity tool renders a fixed list of states (made-up tracks and covers, as
  `tools/screenshots.py` does, never the user's real config) in Python and in Rust to PNG and diffs
  them. A state passes only when every byte is equal (changed 2026-12-29 from a 0.5% tolerance). Where a
  crate decodes a picture (covers, wallpaper) both apps are fed the same raw pixels. The list covers: each design language × light/dark × solid/glass/
  translucent, normal and mini, every tab, toast, menu pages, each dialog, recap and share card, both
  languages, scale 100% and 150%, plus CJK and emoji titles.
- **Data:** load the user's real files read-only from a copy (never the originals) and check that
  Rust reads them and that a Rust save → Python load round-trip keeps everything.
- **Real use:** the user runs the Rust build next to (not instead of) the Python app before release;
  a list of things to try comes with each stage.

## Stages (each ends with tests passing and something the user can look at)

1. Skeleton, config/store/log/lang, all pure logic from `test_core.py` (stats, import parser, poll
   timing, update picking, time formatting, palette maths).
2. Drawing and text engine + parity tool; static renders of the normal widget match.
3. Layered window, input, tick loop, media (GSMTC), volume: a working widget showing the real song.
4. The menu with all its pages, mini mode, toast, hotkeys, alarm, sleep timer, ducking, share card
   (moved ahead on 2026-12-29: the user asked for the menu after trying stage 3).
5. Spotify Web API (login, queue, likes, playlists, offline cache), the list card with its tabs, lyrics,
   stats, transfer to a device.
6. Dialogs with text or tables: search, history, song details, connect, recap, import.
7. Updater, installer (`Coverglow.iss` points at the Rust exe), smoke test, release 2.0.0 with the
   user's approval.

## Left to the builder

Module boundaries inside the layout above, crate versions, exact parity state list, how the parity
tool drives both apps, and whether to port a Python helper as-is or replace it with a crate call, as
long as the pixels and behavior match.
