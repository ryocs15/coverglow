# Coverglow 2.0 Rust port, Stage 7: Updates, installer, release Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Coverglow 2.0.0 reaches everyone who has 1.4.0 through the "Update to v2.0.0" row in their menu, and can update itself from then on.

**Architecture:** `update.rs` gets the two parts that need the internet (look for a release, download and check it), both over the existing `Http` trait. `app/update.rs` runs them as
`Job`s and starts the installer through `Desktop`. The Inno Setup script stays as it is but packs the Rust exe. One script builds everything for a release, so the exe can't be built with the wrong data folder.

**Tech Stack:** as in Stage 6. One new crate: `sha2` (same family as `sha1`, which is there).

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## What changes for the user

| Where | What |
|---|---|
| Menu, "Start with Windows" | works again (grey since Stage 4) |
| Menu, "Update to vX.Y.Z" above "Close" | appears when GitHub has a newer version; one click installs it |
| Windows' "Installed apps" | shows 2.0.0 |
| GitHub, branch `main` | holds the Rust app; the Python app lives on in the branch `python-1.4` |

**1.4.1 is never published:** it was built on 27 December and not released; 2.0.0 holds everything that is in it. Users go from 1.4.0 to 2.0.0.

**Python files leave `main`** (`coverglow.py`, `test_core.py`, `Coverglow.spec`, `requirements.txt`, `tools/screenshots.py`, `tools/smoke_exe.py`). Nothing is lost: they are in the branch `python-1.4`
and in the history. The comparison tools take the Python app from commit 9938df7 instead of the folder.

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7.
- English only in code, comments, logs, commits. UI text only from `rust/lang/*.json`; all texts (`upd_*`) are there.
- **Only a file that GitHub listed is ever started:** name `CoverglowSetup.exe`, address starting with `UPDATE_PREFIX`, size and SHA-256 as listed. A release without a digest is not offered.
- Addresses and names stay as in 1.4.x: `https://api.github.com/repos/ryocs15/coverglow/releases/latest`, asset `CoverglowSetup.exe`, the installer's `AppId`, `/RELAUNCH=1`, `PrivilegesRequired=lowest`.
- Builds without `real-data` never look for updates, never start an installer and never touch the `Run` key.
- No test and no tool of mine contacts GitHub, starts an installer or touches the real `Run` key. The user starts exe and installer.
- Login data stays secret as before; the user's settings and stats are never deleted by an update.
- **Each of these needs the user's own yes at that moment:** push to GitHub, create the draft release, publish it.
- Commits: short English message ending with the current attribution line, on branch `rust-port` until Task 8.

## Review Focus

1. **The download is cut off, altered or a web page instead of the file**: nothing is started, no file stays behind, the menu row works again. Pinned in Task 3: `a_download_that_differs_is_thrown_away`.
2. **The user says No to the admin question, or the installer can't start**: the widget goes on, and the row works again after 2 minutes. Pinned in Task 3: `a_refused_installer_changes_nothing`.
3. **The installer ends the app by force while the volume is lowered or stats aren't saved**: both are written before it starts; the volume comes back at the next start. Pinned in Task 3: `everything_is_saved_before_the_installer_starts`.
4. **The PC starts without internet, or GitHub refuses (403 rate limit)**: no message, one log line, another look after 6 hours. Pinned in Task 2: `no_internet_no_message`.
5. **An update found while the menu is open**: the menu shows the row without closing, and a click hits the row the user sees. Pinned in Task 2: `the_open_menu_gets_the_row`.

## File Structure

```
rust/src/update.rs          + latest_release, download_update
rust/src/app/update.rs      new: when to look, the click, the messages, the installer
rust/src/app/menu.rs, menu/mod.rs   the update row; "Start with Windows"
rust/src/app.rs             Desktop::run_installer, Desktop::startup, Desktop::set_startup
rust/src/win/host.rs        the same for the real desktop
rust/tests/exe.rs           new: the real exe starts in a temporary folder
rust/tools/release.ps1      new: tests, exe, installer, checks
rust/tools/golden*.py       take coverglow.py from git
Coverglow.iss               packs the Rust exe, version 2.0.0
README.md, CLAUDE.md        describe the Rust app
```

---

### Task 1: Three leftovers of Stage 6

**Files:** Modify `rust/src/app/dialog.rs`, `rust/src/app/import.rs`, `rust/src/win/dialog.rs`, `rust/src/win/host.rs`, `rust/tests/app.rs`, `rust/tests/window.rs`.

The review of Stage 6 left them open; they are small and a release is the time to close them.

- [ ] **Step 1: Tests.** `an_import_without_the_window_makes_no_index` (a counter on `App::index` calls, readable by tests: 0 after an import with the history window closed),
  `a_window_grows_on_the_monitor_that_holds_its_middle` (pure function `monitor_of(window: Rect, all: &[Monitor]) -> Option<Monitor>`: left edge 10 px on the left monitor, the rest on the right → right),
  `saving_while_a_question_is_open_raises_it` (Save in the recap with an open question → `Desktop::raise_question` is called once, no second question).
- [ ] **Step 2: Run** `cargo test --test app --test window` → FAIL.
- [ ] **Step 3: Implement.** `Deed::RenewIndex` returns early without an open history window. `DialogWindow::resize` uses `monitor_of`. `App::ask` with a question open calls `Desktop::raise_question()`, which brings Windows' own message or file window
  to the front (the host finds it as the visible window of class `#32770` of this process); that is what an unanswered click needs.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: leftovers of stage 6".

### Task 2: Look for updates; start with Windows

**Files:** Create `rust/src/app/update.rs`; modify `rust/src/update.rs`, `rust/src/app.rs`, `rust/src/app/menu.rs`, `rust/src/menu/mod.rs`, `rust/src/win/host.rs`, `rust/tests/update.rs`, `rust/tests/app.rs`, `rust/tests/menu.rs`, `rust/tools/golden_draw.py`.

**Interfaces:**
- Produces:
  - `pub fn latest_release(http: &dyn Http) -> Result<Option<Update>, NetError>`: GET with `Accept: application/vnd.github+json`, 10 s, then `pick_update`.
  - `App::follow_update(&mut self, now: f64)`, called each tick; first look at the start, then every `6 * 3600` s, on a `Job`.
  - `MenuState::update: Option<&str>` (the tag), `Action::Update`; `MenuState::startup` becomes `Some` in the real app.
  - `Desktop::{startup() -> Option<bool>, set_startup(on: bool)}`; `None` in dev builds.
- Which build it is comes from `Desktop`, not from `cfg!` inside `App`, so tests cover both: `Desktop::installed() -> Option<PathBuf>` is the exe's folder, `None` in dev builds.

- [ ] **Step 1: Tests.** In `tests/update.rs`: `the_latest_release_is_asked_for` (address, header, a real answer shortened to the used keys), `an_odd_answer_is_no_update` (list, number, `assets: null`, empty body).
  In `tests/app.rs`: `an_update_shows_in_the_menu` ("Update to v99.0.0" above "Close"), `it_looks_again_after_six_hours`, `an_update_that_was_withdrawn_goes_away`, `no_internet_no_message`, `the_open_menu_gets_the_row`,
  `a_dev_build_never_looks` (no request, no row), `start_with_windows_can_be_switched` (setting and entry; the entry is `"<exe>"` in quotes; off removes it).
  `golden_draw.py`: `MENU_LATER` becomes empty; main page with an update in 3 designs × 2 languages, "Start with Windows" on and off.
- [ ] **Step 2: Run** `cargo test --test update --test app --test menu` → FAIL.
- [ ] **Step 3: Implement.** The log line for a failed look is `update check: …` with the error's own text (it holds no address).
- [ ] **Step 4: Run** → PASS, menu pictures byte for byte equal. **Step 5: Commit** "Rust port: update check and start with Windows".

### Task 3: Download and install

**Files:** Modify `rust/Cargo.toml` (`sha2 = "0.10"`), `rust/src/update.rs`, `rust/src/app/update.rs`, `rust/src/app.rs`, `rust/src/win/host.rs`, `rust/tests/update.rs`, `rust/tests/app.rs`.

**Interfaces:**
- Consumes: `Update`, `installer_args`, `Job`, `App::say`.
- Produces:
  - `pub fn download_update(http: &dyn Http, u: &Update, folder: &Path) -> io::Result<PathBuf>`: empties the folder, checks length (if listed) and SHA-256 **before** writing, writes `CoverglowSetup-<tag>.exe.part`, renames. Time limit 10 minutes.
  - `Desktop::run_installer(&mut self, args: &[String]) -> io::Result<()>`: `std::process::Command` with `DETACHED_PROCESS`, so it outlives us.
- The tag becomes part of a file name: only letters, digits, `.` and `-` are taken over.

- [ ] **Step 1: Tests.** `downloaded_update_must_match_the_listed_digest` (Python twin: right file kept with its content; wrong digest → error, folder empty), `a_download_that_differs_is_thrown_away` (too short, too long, HTML page, dropped connection),
  `old_installers_are_removed`, `a_tag_cannot_leave_the_folder` (`v9/../../x`).
  In `tests/app.rs`: `a_click_installs_the_update` (messages `upd_dl`, `upd_inst`; arguments: silent, `/DIR=<folder>`, `/CURRENTUSER`, `/RELAUNCH=1`), `everything_is_saved_before_the_installer_starts` (stats and settings on disk at the moment of the call),
  `a_failed_download_says_so` (`upd_fail`, row works again at once), `a_refused_installer_changes_nothing`, `a_second_click_does_nothing` (until 120 s after the installer was started), `a_dev_build_never_installs` (`upd_src`).
- [ ] **Step 2: Run** `cargo test --test update --test app` → FAIL.
- [ ] **Step 3: Implement** `_install_update`, `_run_installer`, `_update_failed`. Folder: `%TEMP%\Coverglow-update`. The app does not close itself; the installer does that, as in 1.4.x.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: download and install updates".

### Task 4: The exe, the installer, one release script

**Files:** Modify `Coverglow.iss`; create `rust/tools/release.ps1`, `rust/tests/exe.rs`; modify `rust/tests/update.rs`.

- [ ] **Step 1: Tests.** `version_compare_and_installer_in_sync`: `Cargo.toml`, `AppVersion` in `Coverglow.iss` and all four places in `coverglow.rc` say the same.
  `tests/exe.rs`, the twin of `tools/smoke_exe.py`: `the_exe_starts` runs the dev exe (`CARGO_BIN_EXE_Coverglow`) for 3 s with `APPDATA` set to a temporary folder and settings with `startup`, `duck`, `hotkeys` off;
  it is alive, its log holds `started 2.0.0` and no other line, then the test ends that very process. If a dev copy is running already (its mutex exists) the test says so and passes.
- [ ] **Step 2: Run** `cargo test --test update --test exe` → the version test FAILs (1.4.1 in `Coverglow.iss`).
- [ ] **Step 3: Implement.** `Coverglow.iss`: `AppVersion "2.0.0"`; the packed file stays `dist\Coverglow.exe`; licences of Geist, Poppins and FreeType go along as `licenses\*.txt`.
  `release.ps1` stops at the first failure: all tests → `cargo build --release --features real-data` → copy to `dist\Coverglow.exe` → check that the exe holds `Local\Coverglow` and not `Coverglow-dev`, that its version is right and that it has an icon → `ISCC` → print size and SHA-256 of `dist\CoverglowSetup.exe`.
- [ ] **Step 4: Run** the script → everything passes, `dist\CoverglowSetup.exe` is about 5 MB instead of 22 MB.
- [ ] **Step 5: Commit** "Installer packs the Rust app".

### Task 5: README, CLAUDE.md, Python moves out

**Files:** Modify `README.md`, `CLAUDE.md`, `.gitignore`, `rust/tools/golden.py`, `rust/tools/golden_draw.py`; delete the Python files listed above. Create the local branch `python-1.4` at 9938df7 first.

- [ ] **Step 1:** Both golden tools read `git show 9938df7:coverglow.py` instead of the file (git from `PATH` or `%LOCALAPPDATA%\Programs\MinGit\cmd`). Run both; `git status` shows no changed golden file.
- [ ] **Step 2:** `git branch python-1.4 9938df7`, then `git rm` the files. All Rust tests → PASS.
- [ ] **Step 3: README.** Changed: "Run from source" and "Build the exe" (`cargo run`, `rust\tools\release.ps1`, needs Rust, the Windows SDK and Inno Setup), "How it works", tests, "Click the cover: song details", credits (+ FreeType, whose licence asks for it), a line that 1.x was Python and where it is.
  Everything else stays; the pictures stay, the look is the same.
- [ ] **Step 4: CLAUDE.md.** The parts Project, Architecture and Workflow describe `rust/`; the sections about rules, secrets, Spotify notes and design stay word for word where they still hold.
- [ ] **Step 5: Commit** "The Python app moves to the branch python-1.4".

### Task 6: Stage check

- [ ] **Step 1: Run** all tests, clippy. Every test of `test_core.py` at 9938df7 has its Rust twin; none is left for later.
- [ ] **Step 2:** One fresh reviewer for the whole stage, with the Review Focus above; fix what is important, test first.
- [ ] **Step 3:** `release.ps1` → `dist\CoverglowSetup.exe`. **Step 4: Commit** "Rust port: stage 7 done".

### Task 7: The user tries the installer

Each step is one line to run in the Terminal panel or a click; settings are backed up first, as on 29 December.

- [ ] **Step 1:** The way 1.4.0 will do it: the user runs the installer with the updater's own arguments (`/VERYSILENT … /RELAUNCH=1`). Expected: the widget closes, comes back as 2.0.0 with settings, login and stats; "Installed apps" shows 2.0.0.
- [ ] **Step 2:** From real Python: install 1.4.0 from GitHub, start it once, then step 1 again. Expected: the same; the reverse way works too (1.4.0 reads the files that 2.0.0 wrote).
- [ ] **Step 3:** Use it as the everyday app until the user is content; `compare.ps1` after some hours for memory (29 December: 38 MB, 0.4 % of a core).

### Task 8: Release, each step with its own yes

- [ ] **Step 1: Ask, then** move `main` forward to `rust-port` (no merge commit needed, `main` has nothing of its own) and push `main` and `python-1.4`.
- [ ] **Step 2: Ask, then** create the release `v2.0.0` as a **draft** with `CoverglowSetup.exe`: nobody sees it, no 1.4.0 finds it. Show the user the release text (short: new engine, a quarter of the size, less memory, the same look, settings stay, "Hours" label fixed).
  The user downloads it from the draft in the browser and runs it: does Windows (SmartScreen, Defender) complain more than before?
- [ ] **Step 3: Ask, then** publish it as latest. Check: GitHub's answer passes `pick_update` with version 1.4.0, and the listed SHA-256 equals that of our file.
- [ ] **Step 4:** The new updater for real: a local build that calls itself 1.9.9 (not committed) is installed by the user; its menu offers v2.0.0, one click installs it.
- [ ] **If something is wrong after publishing:** mark 1.4.0 as latest again on GitHub (2.0.0 is then no longer offered), fix, release 2.0.1.
