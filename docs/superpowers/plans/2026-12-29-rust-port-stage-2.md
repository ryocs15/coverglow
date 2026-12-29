# Coverglow 2.0 Rust port, Stage 2: drawing, text and parity tool Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rust draws the normal widget (card, cover, texts, buttons, progress strip) into an image that
is byte-for-byte the image Python 1.4.1 draws, in every design, theme, background, language and scale.

**Architecture:** Pillow's integer drawing code is ported function by function, and text goes through the
same FreeType version Pillow uses, so results are equal instead of "close". On top of that sit twins of
Coverglow's own drawing helpers and of `_render_base` / `_render_strip`. A Python script renders fixed
inputs with the frozen app; Rust tests compare every byte.

**Tech Stack:** Rust 1.100 (edition 2024), FreeType 2.14.3 (C source in the repo, built by `cc` in
`build.rs`; the VS 2022 build tools are installed), `unicode-normalization` (combining marks). No
drawing or image crate.

**Spec:** `docs/superpowers/specs/2026-12-29-rust-port-design.md`

## Why FreeType and not DirectWrite

The spec's first idea was DirectWrite, `tiny-skia` and a small pixel tolerance. A throwaway test on
2026-12-29 rendered 1,484 texts (14 sizes, all fonts the app uses, sub-pixel offsets) with both engines:

- Pillow here has no Raqm: it lays text out glyph by glyph with plain FreeType. That is easy to copy.
- With FreeType 2.13.2 (what the `freetype-sys` crate bundles) every Windows font was identical, byte for
  byte. Geist and Poppins differed in some texts; their pixels depend on the FreeType version, and
  Pillow 13.0.0 has 2.14.3.
- `freetype-sys` 0.23 / 0.24 also fails to build on MSVC (`zlib.h` not found).

So FreeType 2.14.3 is built from source, and the target is **equal bytes, no tolerance**.

## Global Constraints

- Baseline: Python 1.4.1, commit 9938df7, with Pillow 13.0.0. Never edit `coverglow.py`,
  `test_core.py`, `tools/*.py`, `Coverglow.iss`, `Coverglow.spec`.
- English only in code, comments, logs and commits. UI text only from `rust/lang/*.json`.
- Python's `round()` is half-to-even: use `num::py_round` / `py_round_u8` for every `round()` in the
  Python code; where Pillow's C code rounds, copy the C expression.
- Pixel fixtures come from `rust/tools/golden_draw.py` into `rust/tests/golden/draw/` (git-ignored:
  they depend on this PC's Windows fonts). A test whose fixture is missing fails with
  `run rust/tools/golden_draw.py first`.
- Fixtures never use the user's real config, covers, wallpaper or history: `golden_draw.py` imports a
  copy of the app from a temp folder, like `golden.py`, with generated covers.
- Pillow's source is read in the scratchpad, never committed. Ported functions are named in
  `rust/THIRD-PARTY.md` with Pillow's license (MIT-CMU) and FreeType's (FTL).
- Commits: short English message ending with the current attribution line, on branch `rust-port`.
- Python: `"/c/Users/The Windows User/AppData/Local/Programs/Python/Python315/python.exe"`. Cargo
  commands run in `rust/`.

## Review Focus

1. **A font that is missing or unreadable** (`SegoeIcons.ttf` is absent on Windows 10; a language pack
   removed) must fall back like Python and never panic. Pinned in Task 6: `a_missing_font_falls_back`.
2. **Titles with emoji, Japanese, Korean, combining marks, or nothing at all** must draw as in Python,
   and `fit_text` must cut between characters, never inside one. Pinned in Task 6 golden texts.
3. **Shapes partly or fully outside the image, or thinner than a pixel** (progress at 0% and 100%, scale
   0.6) must be clipped, not panic. Pinned in Task 5 `shapes_match_python` and Task 8 strip states.
4. **Odd covers** (1x1, very wide, one flat colour, all black) must give Python's crop and colour.
   Pinned in Task 7.
5. **Caches must not leak or mix looks**: switching design or scale must never reuse a mask, shadow or
   text of the old look. Pinned in Task 8: `one_painter_draws_all_states_in_any_order`.

## File Structure

```
rust/
  build.rs                 compiles vendor/freetype
  vendor/freetype/         FreeType 2.14.3: include/ and the modules listed in Task 1, FTL.TXT
  THIRD-PARTY.md           licenses, list of functions ported from Pillow
  tools/golden_draw.py     fixtures and the side-by-side picture
  src/draw/mod.rs          re-exports
  src/draw/image.rs        Image<N>, crop, paste, compositing, channel maths
  src/draw/scale.rs        resize (box, bilinear, bicubic, Lanczos), Gaussian blur
  src/draw/shapes.rs       ellipse, pie slice, rectangle, rounded rectangle, curved line
  src/draw/quantize.rs     median cut, seed_from_image
  src/draw/ft.rs           the only unsafe FreeType code: Face, glyph run mask, length
  src/draw/text.rs         TextFont, fallback fonts, fit_text, wrap_text
  src/draw/painter.rs      Style, Painter: rr, neu_*, rounded_image, mask / shadow caches
  src/widget/mod.rs        layout constants, View, Look, Hit
  src/widget/normal.rs     card, base image, progress strip
  tests/draw_*.rs, tests/widget.rs, tests/common/mod.rs
```

---

### Task 1: FreeType 2.14.3 gives Pillow's text pixels (gate)

If this task can't reach zero differences, stop and report: the rest of the plan rests on it.

**Files:** Create `rust/vendor/freetype/`, `rust/build.rs`, `rust/THIRD-PARTY.md`, `rust/src/draw/mod.rs`,
`rust/src/draw/ft.rs`, `rust/tools/golden_draw.py`, `rust/tests/common/mod.rs`, `rust/tests/draw_ft.rs`.
Modify `rust/Cargo.toml` (build-dependency `cc`), `rust/.gitignore` (`tests/golden/draw/`), `rust/src/lib.rs`.

**Interfaces:**
- Produces:
  - `pub struct Face` with `Face::open(path: &Path, px: u32) -> Option<Face>` (face index 0,
    `FT_Set_Pixel_Sizes(0, px)`), `ascent(&self) -> i32`, `descent(&self) -> i32`
    (Pillow's `getmetrics`), `has(&self, c: char) -> bool` (glyph index not 0),
    `length(&self, text: &str, color: bool) -> f64` (26.6 sum / 64),
    `mask(&self, text: &str, start: (f32, f32)) -> Run`, `color_mask(&self, text, start, ink: [u8; 3]) -> Run`.
    `Face` is `Send`; the FreeType library is one global behind a `Mutex`.
  - `pub struct Run { pub w: usize, pub h: usize, pub offset: (i32, i32), pub data: Vec<u8> }` (1 byte per
    pixel, or 4 for `color_mask`).
  - `common::fixture(name: &str) -> Vec<u8>` and `common::json(name) -> Value`.
  - `golden_draw.py` writes `tests/golden/draw/<part>.json` + `<part>.bin`: JSON cases hold
    `at`, `w`, `h`, `n` (offset into the .bin, size, bytes per pixel). Parts are functions so
    `golden_draw.py ft` writes one part and no argument writes all.

- [ ] **Step 1: Get the two sources** (the user approves this with the plan): into the scratchpad,
  `git clone --depth 1 -b VER-2-14-3 https://github.com/freetype/freetype` and
  `git clone --depth 1 -b 13.0.0 https://github.com/python-pillow/Pillow`. Check the FreeType commit is
  `0a0221a1347e2f1e07c395263540026e9a0aa7c7`.
- [ ] **Step 2: Vendor** `include/`, `docs/FTL.TXT` and `src/{autofit,base,psnames,raster,sfnt,smooth,truetype}`.
  `include/freetype/config/ftmodule.h` lists only autofit, truetype, psnames, raster, sfnt, smooth.
  `build.rs` compiles `autofit.c ftbase.c ftinit.c ftsystem.c ftglyph.c ftbitmap.c ftmm.c psnames.c raster.c
  sfnt.c smooth.c truetype.c` with `FT2_BUILD_LIBRARY`, always optimised (`opt_level(2)`); add a file only if
  the linker asks for it.
- [ ] **Step 3: Fixture `ft`.** For Segoe UI, Segoe UI Semibold, both Geist and both Poppins weights the app
  uses, Yu Gothic M, MS Gothic, Malgun, YaHei, Leelawadee, Segoe UI Symbol, Segoe UI Emoji (colour) and
  Segoe Fluent Icons, at sizes 6, 8, 10-15, 17-19, 21, 24, 28, 34, 41, 51 and starts `(0, 0)`, `(0.3, 0.6)`:
  Latin, Turkish and digit texts (`AVATAR Tokyo, To.` for kerning), one text in the font's own script:
  `getlength`, `getmetrics`, `getmask2(..., anchor="ls")` bytes, size and offset.
- [ ] **Step 4: Test** `text_masks_match_pillow`: every case equal in length, metrics, size, offset, bytes; on
  failure print the count per font. Run `cargo test --test draw_ft` → FAIL (no `ft` module).
- [ ] **Step 5: Implement `ft.rs`** as a twin of `text_layout_fallback`, `bounding_box_and_anchors` (anchor
  `ls`), `font_render_impl` (no stroke) and `font_getlength_impl` in Pillow's `src/_imagingft.c`. Two details
  that are easy to lose: kerning is added to the previous glyph's advance as whole pixels without
  shifting back to 26.6 (`x_advance += PIXEL(delta.x)`), and glyphs are placed at whole pixels, `start` only
  shifting the rounding.
- [ ] **Step 6: Run** → PASS with 0 differences. If only Geist / Poppins differ, compare
  `ftoption.h` with the options in Pillow's `winbuild/` build scripts before anything else.
- [ ] **Step 7: Commit** "Rust port: FreeType text masks equal to Pillow".

### Task 2: Images and compositing

**Files:** Create `rust/src/draw/image.rs`, `rust/tests/draw_image.rs`; extend `golden_draw.py` (part `image`).

**Interfaces:**
- Produces: `pub struct Image<const N: usize> { pub w: usize, pub h: usize, pub data: Vec<u8> }`,
  `type Mask = Image<1>`, `type Rgb = Image<3>`, `type Rgba = Image<4>` (the colour type stays
  `palette::Rgb`; import it as `Color` in `draw`), with:
  - `new(w, h, fill: [u8; N])`, `crop(&self, x0: i32, y0: i32, x1: i32, y1: i32)` (outside is 0, like Pillow),
    `paste(&mut self, src: &Self, x: i32, y: i32)`, `paste_masked(&mut self, src: &Self, mask: &Mask, x, y)`,
    `map(&self, f: impl Fn(u8) -> u8)`.
  - `Rgba::composite(&mut self, src: &Rgba, x: i32, y: i32)` (`alpha_composite` in place, clipped),
    `Rgba::solid(color: Color, alpha: &Mask)`, `alpha(&self) -> Mask`, `blend(a: &Self, b: &Self, t: f32)`,
    `Rgba::fill_mask(&mut self, x: i32, y: i32, mask: &Mask, ink: [u8; 4])` (`draw_bitmap`, how
    `ImageDraw.text` puts text on an image).
  - `Mask::{multiply, lighter, subtract, invert}`.

- [ ] **Step 1: Tests.** `image_ops_match_pillow`: for 20 seeded random image pairs (with fully transparent,
  opaque and mixed alpha, sizes 1x1 to 40x30, offsets partly outside) every operation above equals the
  fixture. `blend` at 0.45, 0.5 and 0.58.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** from `AlphaComposite.c`, `Paste.c` (`paste_mask_L`),
  `Fill.c` / `Paste.c` (`fill_mask_L`), `Blend.c`, `Chops.c`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: images and compositing".

### Task 3: Resize and blur

**Files:** Create `rust/src/draw/scale.rs`, `rust/tests/draw_scale.rs`; `golden_draw.py` part `scale`.

**Interfaces:**
- Consumes: `Image<N>`.
- Produces: `pub enum Filter { Box, Bilinear, Bicubic, Lanczos }`,
  `pub fn resize<const N: usize>(src: &Image<N>, w: usize, h: usize, filter: Filter) -> Image<N>`,
  `pub fn gaussian_blur<const N: usize>(src: &Image<N>, sigma: f32) -> Image<N>`.

- [ ] **Step 1: Tests.** `resize_matches_pillow`: RGB and mask, every filter, up and down, sizes 600→120, 48,
  69, 1→120, 640x360→48x48, and the 4:1 box used for masks. `blur_matches_pillow`: masks and RGB, sigma
  1.5, 3, 3.5, 4.5, 9 and those x 1.5, on images down to 1x1.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** from `Resample.c` (8-bit path: fixed-point coefficients,
  horizontal then vertical, skipping a pass that isn't needed) and `BoxBlur.c` (`ImagingGaussianBlur`, 3
  passes). **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: resize and blur".

### Task 4: Pillow's shapes

**Files:** Create `rust/src/draw/shapes.rs`, `rust/tests/draw_shapes.rs`; `golden_draw.py` part `shapes`.

**Interfaces:**
- Consumes: `Mask`.
- Produces (all fill a `Mask` with 255, coordinates as Python passes them):
  `ellipse(m: &mut Mask, b: [f64; 4])`, `rounded_rectangle(m: &mut Mask, b: [f64; 4], radius: f64)`,
  `curve_line(m: &mut Mask, points: &[(f64, f64)], width: i32)` (`ImageDraw.line(..., joint="curve")`).

- [ ] **Step 1: Tests.** `shapes_match_pillow`: 200 seeded boxes for ellipse and rounded rectangle (fractional
  corners, radius 0 to more than half, 1 px wide, partly outside), and the wave polyline of
  `_wave_tile` for amplitudes 0, 0.25, 1.5, 3, 5.25 at scales 0.6, 1, 1.5, 1.8.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** from `ImageDraw.py` (`rounded_rectangle`, `line`) and
  `Draw.c` (`ellipseNew`, `clipEllipseNew` for pie slices, `ImagingDrawRectangle`,
  `ImagingDrawWideLine`, `polygon_generic`). Outlines, chords and arcs are not used: leave them out.
  **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: shapes".

### Task 5: Coverglow's drawing helpers

**Files:** Create `rust/src/draw/painter.rs`, `rust/tests/draw_painter.rs`; `golden_draw.py` part `painter`.

**Interfaces:**
- Consumes: Tasks 2-4, `palette::{Palette, mix}`.
- Produces:
  - `#[derive(Clone, Copy, PartialEq)] pub enum Ui { Material, Shadcn, Neu }` with `from_config(&str) -> Ui`
    (unknown names: Material).
  - `pub struct Style { pub ui: Ui, pub r: f64, pub btn: f64, pub hi: Color, pub lo: Color, pub surf: Color, pub glass: bool, pub clear: bool, pub see: bool }`
    and `Style::new(ui: Ui, s: f64)` (Python `STYLE` + `set_style`; no global).
  - `#[derive(Clone, Copy)] pub struct Shape { pub x0, pub y0, pub x1, pub y1, pub r: f64, pub ellipse: bool }`
    with `Shape::rect(x0, y0, x1, y1, r)` and `Shape::circle(x0, y0, x1, y1)`.
  - `pub struct Painter { pub style: Style, .. }` with `new(style)`, `rr(&mut self, img: &mut Rgba, s: Shape, color: Color, alpha: u8)`
    (including the automatic raised round button of neu), `neu_raise(img, s)`,
    `neu_btn(img, s, color, pressed: bool)`, `neu_inset(img, s)`, `neu_glass(img, s)`,
    `shape_mask(&mut self, w, h, s: Shape) -> Rc<Mask>` (`_rr_mask`), `rounded_image(&mut self, src: &Rgb, size: usize, radius: f64) -> Rgba`,
    `pub fn glass_crop(small: &Rgb, mon: (i32, i32), x: i32, y: i32, w: usize, h: usize) -> Rgb`.
  - Caches keyed like Python's, cleared past 400 masks / 60 blurs.

- [ ] **Step 1: Tests.** `shapes_match_python`: for each Ui x scale 0.6, 1, 1.5, 1.8 x (solid, glass, clear):
  every helper on a non-empty card, with buttons, pressed buttons, boxes over the image edge, 0.4 px
  boxes, alpha 26, 110, 255. `glass_crop_matches_python`, `rounded_image_matches_python`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the twins of `coverglow.py` lines 1564-1755 and
  `_glass_crop`. **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: drawing helpers".

### Task 6: Text with fallback fonts

**Files:** Create `rust/src/draw/text.rs`, `rust/tests/draw_text.rs`; `golden_draw.py` part `text`. Modify
`Cargo.toml` (`unicode-normalization`).

**Interfaces:**
- Consumes: `ft::Face`, `Rgba`, `Ui`.
- Produces: `pub struct FontDirs { pub windows: PathBuf, pub bundled: PathBuf }`;
  `pub enum Weight { Regular, Semibold }`;
  `pub struct TextFont` with `new(dirs: &FontDirs, ui: Ui, weight: Weight, px: f64, scale: f64) -> TextFont`,
  `icons(dirs: &FontDirs, px: f64, scale: f64) -> TextFont` (`SegoeIcons.ttf`, else `segmdl2.ttf`; no fallback runs),
  `asc`, `desc: i32`, `length(&mut self, text: &str) -> f64`,
  `draw(&mut self, img: &mut Rgba, x: f64, y: f64, text: &str, fill: [u8; 4], anchor: Anchor)`;
  `pub struct Anchor { pub h: H, pub v: V }` with `LA, LM, MM, RM` constants;
  `fit_text(text: &str, font: &mut TextFont, maxw: f64) -> String`,
  `wrap_text(text: &str, font: &mut TextFont, maxw: f64, maxlines: usize) -> Vec<String>`.
  A font that can't be opened falls back to `segoeui.ttf`; if that is missing too the text is skipped and
  logged once.

- [ ] **Step 1: Tests.** `text_matches_python`: for the three designs at scale 1 and 1.5, sizes 10-34: Latin,
  Turkish, `夜明けのうた`, `안녕하세요`, `你好世界`, `สวัสดี`, `नमस्ते`, `🎵🔥 mix ❤️`, `e\u0301`,
  `👨‍👩‍👧`, a lone unknown character, the empty text; compare length, font of each run, pixels at fractional
  positions for all four anchors (also partly outside, where Python draws without the cached layer), and
  `fit_text` / `wrap_text` at 6 widths. `a_missing_font_falls_back`: a `FontDirs` pointing at an empty
  folder draws nothing and doesn't panic; one without `SegoeIcons.ttf` uses `segmdl2.ttf`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the twins of `coverglow.py` lines 1760-1995. Coverage of a
  font is `Face::has`; `unicodedata.combining(c)` is `canonical_combining_class(c) != 0`.
  **Step 4: Run** → PASS. **Step 5: Commit** "Rust port: text with fallback fonts".

### Task 7: Colour from the cover

**Files:** Create `rust/src/draw/quantize.rs`, `rust/tests/draw_quantize.rs`; `golden_draw.py` part `seed`.

**Interfaces:** Consumes `resize` (Bicubic, Pillow's default), `palette::rgb_to_hls`. Produces
`pub fn seed_from_image(img: &Rgb) -> palette::Seed`.

- [ ] **Step 1: Test** `seed_matches_python`: 60 generated covers (gradients, circles, noise) plus 1x1,
  2000x10, flat red, black, white, grey, two colours: equal to the last bit.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `quantize(10, MEDIANCUT)` from `Quant.c` (pixel hash,
  the three axis lists, `median_cut`, palette averages, pixel mapping), colours counted in palette order as
  `getcolors` does, then the scoring of `seed_from_image`. **Step 4: Run** → PASS.
- [ ] **Step 5: Commit** "Rust port: colour from the cover".

### Task 8: The normal widget

**Files:** Create `rust/src/widget/mod.rs`, `rust/src/widget/normal.rs`, `rust/tests/widget.rs`;
`golden_draw.py` part `widget`.

**Interfaces:**
- Consumes: everything above, `lang::t_in`, `fmt::fmt_time`, `palette::*`.
- Produces:
  - Layout constants of `coverglow.py` lines 201-229 (`W`, `MAIN_H`, `BAR_X0`, ... and the icon characters).
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Hit { Art, Like, Open, Artist, Album, Seek, Shuffle, Repeat, Prev, Play, Next }`
    and `pub struct HitBox { pub hit: Hit, pub x0, pub y0, pub x1, pub y1: f64 }` (logical pixels).
  - `pub enum Track<'a> { Live { .. }, Offline { .. }, None }` with title, artist, album for the first two;
    `pub struct View<'a> { pub track: Track<'a>, pub playing: bool, pub shuffle: bool, pub repeat: u8, pub liked: bool, pub can_like: bool, pub hover: Option<Hit>, pub pressed: Option<Hit>, pub volume: Option<u8>, pub sleep_min: Option<u32>, pub play_r: f64 }`.
  - `pub enum Background { Solid, Glass, Clear }`;
    `pub struct Look { pub ui: Ui, pub light: bool, pub accent: Option<Seed>, pub background: Background, pub scale: f64, pub lang: Lang }`
    (`accent: None` = from cover) and `pub fn scheme(look: &Look, seed: Seed) -> Palette` (`_scheme`).
  - `pub struct Strip { pub frac: f64, pub shown: f64, pub end: f64, pub amp: f64, pub phase: f64, pub active: bool }`.
  - `pub struct Widget` with `new(look: Look, dirs: FontDirs) -> Widget`, `set_look(&mut self, look: Look)`,
    `set_cover(&mut self, cover: Option<Rgb>)`, `set_glass(&mut self, behind: Option<Rgb>)`,
    `base(&mut self, view: &View, size: (usize, usize)) -> (Rgba, Vec<HitBox>)`,
    `strip(&mut self, base: &Rgba, s: &Strip) -> Rgba`, `strip_y(&self) -> i32`.

- [ ] **Step 1: Fixture `widget`** renders `_render_base` and `_render_strip` through the real `App`, as
  `tools/screenshots.py` does, with `show_queue` off, and stores all inputs in the JSON:
  - looks: 3 designs x light / dark x solid / glass / clear at scale 1 and 1.5 (dpi x size), plus 0.6 and
    1.8 for solid; accents auto, blue, mono; both languages. Glass uses a generated picture.
  - views: playing, paused, no track, offline, no cover, long title in two lines, Japanese title, emoji
    title, no album, each `Hit` hovered, each button pressed, volume 0 / 45 / 100, sleep timer 25, liked,
    like not possible, shuffle and repeat 1 / 2, `play_r` 16, 21.3, 28.
  - strips: frac 0, 0.004, 0.33, 0.996, 1; amp 0, 1.1, 3; phase 0, 17.3; active; songs over an hour.
  - every view once in each design (dark, solid), every look once with the "playing" view: about 250
    pictures, written in under a minute.
- [ ] **Step 2: Tests.** `the_widget_matches_python`: images equal, hit boxes equal within 1e-9; failing
  states are written to `target/parity/` and named in the message with their count of different pixels.
  `one_painter_draws_all_states_in_any_order`: one `Widget` renders all states in a shuffled order
  (fixed seed) and still matches.
- [ ] **Step 3: Run** → FAIL. **Step 4: Implement** the twins of `_scheme`, `_card`, `_neu_card`, `_card_border`,
  `_draw_volume`, `_render_base` (without the queue card), `_wave_tile`, `_render_strip` (without the mini
  branch). **Step 5: Run** → PASS.
- [ ] **Step 6: Commit** "Rust port: the normal widget".

### Task 9: Side-by-side picture, speed, stage check

**Files:** Modify `rust/tools/golden_draw.py`, `rust/tests/widget.rs`; create `rust/examples/render.rs`.

- [ ] **Step 1:** `cargo run --release --example render -- <dir>` draws 12 chosen states (each design in
  light and dark, solid and glass) as raw files and prints the median time of `base` + `strip` over 200
  runs. `golden_draw.py sheet <dir>` writes `target/parity/sheet.png`: Python left, Rust right, difference
  (x16) next to them, and prints Python's median time for the same calls.
- [ ] **Step 2: Run both.** Expected: the difference column is black; Rust's times are lower than Python's.
  Show the user the sheet.
- [ ] **Step 3: Run** `cargo clippy --all-targets -- -D warnings`, `cargo test`, `test_core.py` → clean, all
  pass. `git diff 9938df7 --stat -- . ':!rust' ':!docs'` → empty.
- [ ] **Step 4: Commit** "Rust port: stage 2 done".

## Not in this stage

Mini mode, the queue card and its tabs, menu, toast and dialogs (Stages 4-6 use the same tools and add
their own states). Opening JPEG / PNG covers and the wallpaper file (Stage 3): decoders may differ from
Pillow's by a level or two per pixel, which this stage avoids by feeding both apps the same raw pixels.
