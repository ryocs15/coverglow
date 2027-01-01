<p align="center">
  <img src="icon.png" width="112" alt="Coverglow icon">
</p>

<h1 align="center">Coverglow</h1>

<p align="center">
  A desktop widget for Spotify on Windows.<br>
  It sits on the desktop below your windows, colors itself from the current album cover (Material You),<br>
  and shows the queue, synced lyrics and your listening stats.
</p>

<p align="center">
  <a href="https://github.com/ryocs15/coverglow/releases/latest"><img src="https://img.shields.io/github/v/release/ryocs15/coverglow?style=flat-square&color=6c8cff" alt="Latest release"></a>
  <a href="https://github.com/ryocs15/coverglow/releases"><img src="https://img.shields.io/github/downloads/ryocs15/coverglow/total?style=flat-square&color=6c8cff" alt="Downloads"></a>
  <a href="https://github.com/ryocs15/coverglow/actions/workflows/check.yml"><img src="https://img.shields.io/github/actions/workflow/status/ryocs15/coverglow/check.yml?branch=main&style=flat-square&label=checks" alt="Checks"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/built%20with-Rust-b7410e?style=flat-square" alt="Built with Rust">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/ryocs15/coverglow?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="https://github.com/ryocs15/coverglow/releases/latest"><b>⬇ Download CoverglowSetup.exe</b></a>
  &nbsp;·&nbsp; Windows 10 / 11
</p>

![Coverglow widgets showing the queue, lyrics and stats tabs](docs/hero.png)

<sub>Screenshots use made-up tracks and generated covers.</sub>

## Features

- **Stays on the desktop** like a Rainmeter skin: it sits below your windows, stays visible after Win+D, and is hidden from the taskbar and Alt+Tab.
- **Material You colors** taken from the album cover, in dark, light or system theme.
- **Controls:** a wavy progress bar you can click, drag or scroll to seek, plus shuffle, repeat, previous/play/next and like. Scroll the mouse wheel over the cover to change Spotify's volume.
- **Tabs**
  - **Up next:** click a track to jump to it.
  - **History:** recently played tracks.
  - **Playlists:** click one to play it.
  - **Lyrics:** synced lyrics from [LRCLIB](https://lrclib.net); click a line to seek to it, fix the timing per song with − / +.
  - **Stats:** listening time, plays, streaks, top artists and tracks, and an hour-of-day heat map.
- **Import your Spotify data export** (the zip from *Download your data*) to see stats for your whole history. A yearly **Recap** card summarises each year.
- **Mini mode:** a compact bar with a scrolling title.
- **Three design languages:** Material You, shadcn/ui and Neumorphic (soft UI).
- **Backgrounds:** solid, glass (blurred wallpaper) or translucent.
- **Track toasts**, which also appear on top of fullscreen games (can be turned off). They show how often you played the song; with the mouse on one you can like it, go back or pause. Optionally the next song shows shortly before the current one ends.
- **Global hotkeys** with the keys you choose.
- **Alarm** and **sleep timer:** after some minutes or at the end of the song.
- **Discord ducking:** lowers Spotify while someone is talking; pick the level and other apps (Teams, Zoom, …).
- **Share card:** copies an image of the current track to the clipboard.
- **Works offline:** the queue, playlists, lyrics and covers are kept on disk, so they show right after startup and while the internet is down (marked *Offline*).
- **Light on data:** replies are compressed and the queue is only checked often while the Up next tab is on screen.
- **Four UI languages:** English, Turkish, Spanish and Polish, picked from the Windows display language.

### Design languages

Material You, shadcn/ui, and Neumorphic in light and dark:

![Material You, shadcn/ui and Neumorphic widgets](docs/themes.png)

### Mini mode and settings

<p>
  <img src="docs/mini.png" height="300" alt="Mini mode in three designs">
  &nbsp;
  <img src="docs/menu.png" height="300" alt="Appearance settings menu">
</p>

## Download

1. Get `CoverglowSetup.exe` from the [latest release](https://github.com/ryocs15/coverglow/releases/latest).
2. Run it and pick an install folder. No admin rights needed. The setup is unsigned, so SmartScreen may warn the first time: choose *More info → Run anyway*.
3. Coverglow starts after setup and with Windows. Settings, stats and the log are kept in `%APPDATA%\Coverglow`, so they survive updates and reinstalls.

When a new release is out, the menu shows *Update to vX.Y.Z*: one click downloads it, checks it and installs it over the old one, then Coverglow starts again (no browser). You can also run a new setup by hand over the old install. Uninstall from Windows Settings → Apps; it asks whether to delete your settings and stats too (default: keep them).

To quit, right-click the widget and pick **Close** from the menu.

## Requirements

- Windows 10 or 11 with the Spotify desktop app.
- Playback info and controls come from the Windows media API, so **no Spotify account link and no API key are needed** for the basics.
- Linking your Spotify account (optional) adds:
  - the up-next queue
  - your playlists
  - like/unlike
  - search
  - track details
  - transfer to device

  Playback control through the Web API needs Spotify Premium.

## Build from source

You need [Rust](https://rustup.rs) and the Visual Studio Build Tools with the Windows SDK.

```powershell
cd rust
cargo run --release
```

A build like this is a separate test copy: it keeps its files in `%APPDATA%\Coverglow-dev` (on its first start it copies your settings and stats there, without the Spotify login), never starts with Windows and never updates itself, so it can run next to the installed app.

The real exe and the installer come from one script, which also needs [Inno Setup 6](https://jrsoftware.org/isinfo.php):

```powershell
powershell -ExecutionPolicy Bypass -File rust\tools\release.ps1
```

It runs the tests and writes `dist\Coverglow.exe` and `dist\CoverglowSetup.exe`.

## Linking your Spotify account (optional)

The widget uses the PKCE flow, so no client secret is stored.

1. Create an app at the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard).
2. Add `http://127.0.0.1:8888/callback` as a Redirect URI.
3. Right-click the widget and choose **Spotify account → Connect Spotify account…**, then paste your app's Client ID.

The refresh token is saved in `config.json`, which is git-ignored. Keep that file private.

## Usage

- **Right click:** open the settings menu.
- **Click the cover:** song details (with Spotify closed: open Spotify).
- **Click the artist or album:** open its page in Spotify.
- **Ctrl + mouse wheel:** resize the widget.
- **Drag:** move the widget.

### Hotkeys

| Keys | Action |
|---|---|
| Ctrl+Alt+P | Play / pause |
| Ctrl+Alt+→ / ← | Next / previous |
| Ctrl+Alt+↑ / ↓ | Volume up / down |
| Ctrl+Alt+S | Search |
| Ctrl+Alt+L | Like / unlike |

To change them, right-click the widget, open **Keyboard shortcuts**, click one and press the new keys.

## How it works

- Everything is in one small exe, written in Rust (`rust/`).
- The widget is drawn in memory and pushed to a per-pixel-alpha layered window (`UpdateLayeredWindowIndirect`).
- Track info comes from the Windows Global System Media Transport Controls (GSMTC).
- The queue, likes and search use the Spotify Web API.
- Per-app volume and peak meters use Windows' Core Audio.

`CLAUDE.md` has a longer architecture note. Coverglow 1.x was written in Python; it is in the branch [`python-1.4`](https://github.com/ryocs15/coverglow/tree/python-1.4), and many tests still compare the two pixel by pixel. For those, draw the pictures once with `python rust/tools/golden_draw.py` (needs the Python packages of that branch's `requirements.txt`), then:

```powershell
cd rust
cargo test
```

## Credits

- [Geist](https://github.com/vercel/geist-font) font by Vercel (SIL Open Font License, see `fonts/Geist-OFL.txt`).
- [Poppins](https://github.com/itfoundry/Poppins) font by the Poppins Project Authors (SIL Open Font License, see `fonts/Poppins-OFL.txt`).
- Text is drawn with [FreeType](https://freetype.org) (FreeType License), and the drawing code follows [Pillow](https://python-pillow.github.io) (MIT-CMU). See `rust/THIRD-PARTY.md`.
- Lyrics by [LRCLIB](https://lrclib.net).
- shadcn/ui colors from [shadcn-ui/ui](https://github.com/shadcn-ui/ui).

## License

MIT, see [LICENSE](LICENSE). The Geist and Poppins fonts keep their own OFL license.

This is an unofficial project and is not affiliated with Spotify.
