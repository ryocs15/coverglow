//! Text masks from FreeType, laid out glyph by glyph as Pillow does without Raqm
//! (_imagingft.c: text_layout_fallback, bounding_box_and_anchors, font_render_impl).

use std::collections::HashMap;
use std::ffi::{c_int, c_long, c_uint, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use std::sync::{LazyLock, Mutex, MutexGuard};

#[repr(C)]
struct Glyph {
    advance: c_int,
    x_min: c_int,
    y_min: c_int,
    x_max: c_int,
    y_max: c_int,
    left: c_int,
    top: c_int,
    width: c_int,
    rows: c_int,
    pitch: c_int,
    mode: c_int,
    pixels: *const u8,
}

#[repr(C)]
#[derive(Default)]
struct Metrics {
    ascender: c_int,
    descender: c_int,
    kerning: c_int,
}

// vendor/shim.c
unsafe extern "C" {
    fn cg_init(lib: *mut *mut c_void) -> c_int;
    fn cg_open(lib: *mut c_void, path: *const u16, px: c_uint, face: *mut *mut c_void, m: *mut Metrics) -> c_int;
    fn cg_open_memory(
        lib: *mut c_void,
        data: *const u8,
        size: c_long,
        px: c_uint,
        face: *mut *mut c_void,
        m: *mut Metrics,
    ) -> c_int;
    fn cg_close(face: *mut c_void);
    fn cg_index(face: *mut c_void, ch: c_uint) -> c_uint;
    fn cg_kerning(face: *mut c_void, left: c_uint, right: c_uint) -> c_int;
    fn cg_ink(face: *mut c_void, r: u8, g: u8, b: u8);
    fn cg_glyph(face: *mut c_void, index: c_uint, color: c_int, render: c_int, out: *mut Glyph) -> c_int;
}

struct Library(*mut c_void);
// SAFETY: only used through the mutex below.
unsafe impl Send for Library {}

/// FreeType wants opening and closing fonts serialised; a font itself is used by one thread.
static LIBRARY: LazyLock<Mutex<Library>> = LazyLock::new(|| {
    let mut lib = ptr::null_mut();
    // SAFETY: lib is a valid place for the result; it stays null on failure, which open() checks.
    unsafe { cg_init(&mut lib) };
    Mutex::new(Library(lib))
});

fn library() -> MutexGuard<'static, Library> {
    LIBRARY.lock().unwrap_or_else(|e| e.into_inner())
}

/// 26.6 fixed point to whole pixels.
fn pixel(x: i32) -> i32 {
    ((x + 32) & -64) >> 6
}

/// Pillow's MULDIV255.
pub(crate) fn mul255(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    ((t >> 8) + t) >> 8
}

/// Rendered text: 1 byte per pixel (coverage) or 4 (RGBA), and where its top left corner lies
/// relative to the start of the baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub w: usize,
    pub h: usize,
    pub offset: (i32, i32),
    pub data: Vec<u8>,
}

/// A font file at one size.
pub struct Face {
    face: *mut c_void,
    metrics: Metrics,
    /// Glyph index and advance per character (and colour mode): loading a glyph is slow.
    glyphs: HashMap<(char, bool), (u32, i32)>,
}

// SAFETY: a face has no thread affinity; &mut self keeps it to one thread at a time.
unsafe impl Send for Face {}

impl Drop for Face {
    fn drop(&mut self) {
        let _lib = library();
        // SAFETY: the face was opened by cg_open and is closed only here.
        unsafe { cg_close(self.face) };
    }
}

impl Face {
    pub fn open(path: &Path, px: u32) -> Option<Face> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: wide is a null-terminated path that lives through the call.
        Face::with(|lib, face, metrics| unsafe { cg_open(lib, wide.as_ptr(), px, face, metrics) })
    }

    /// A font that is part of the program.
    pub fn from_static(data: &'static [u8], px: u32) -> Option<Face> {
        // SAFETY: the data is never freed, so it outlives the face.
        Face::with(|lib, face, metrics| unsafe {
            cg_open_memory(lib, data.as_ptr(), data.len() as c_long, px, face, metrics)
        })
    }

    fn with(open: impl FnOnce(*mut c_void, &mut *mut c_void, &mut Metrics) -> c_int) -> Option<Face> {
        let lib = library();
        let (mut face, mut metrics) = (ptr::null_mut(), Metrics::default());
        let ok = !lib.0.is_null() && open(lib.0, &mut face, &mut metrics) == 0;
        ok.then(|| Face { face, metrics, glyphs: HashMap::new() }) // not then_some: dropping a Face takes the lock
    }

    pub fn ascent(&self) -> i32 {
        pixel(self.metrics.ascender)
    }

    pub fn descent(&self) -> i32 {
        pixel(-self.metrics.descender)
    }

    pub fn has(&self, c: char) -> bool {
        self.index(c) != 0
    }

    fn index(&self, c: char) -> u32 {
        // SAFETY: self.face is open.
        unsafe { cg_index(self.face, c as u32) }
    }

    /// None if the font has a broken glyph there.
    fn glyph(&mut self, index: u32, color: bool, render: bool) -> Option<Glyph> {
        let mut g = Glyph {
            advance: 0,
            x_min: 0,
            y_min: 0,
            x_max: 0,
            y_max: 0,
            left: 0,
            top: 0,
            width: 0,
            rows: 0,
            pitch: 0,
            mode: 0,
            pixels: ptr::null(),
        };
        // SAFETY: self.face is open and g is a valid place for the result.
        (unsafe { cg_glyph(self.face, index, color as c_int, render as c_int, &mut g) } == 0).then_some(g)
    }

    /// (glyph index, advance in 26.6) per character.
    fn layout(&mut self, text: &str, color: bool) -> Vec<(u32, i32)> {
        let mut out: Vec<(u32, i32)> = Vec::new();
        for c in text.chars() {
            let (index, advance) = match self.glyphs.get(&(c, color)) {
                Some(known) => *known,
                None => {
                    let index = self.index(c);
                    let advance = self.glyph(index, color, false).map_or(0, |g| g.advance);
                    self.glyphs.insert((c, color), (index, advance));
                    (index, advance)
                }
            };
            if let Some(last) = out.last_mut().filter(|l| self.metrics.kerning != 0 && l.0 != 0 && index != 0) {
                // Pillow adds whole pixels to a 26.6 number here, so kerning is next to nothing;
                // kept, or every line would get another width
                // SAFETY: self.face is open.
                last.1 += pixel(unsafe { cg_kerning(self.face, last.0, index) });
            }
            out.push((index, advance));
        }
        out
    }

    /// Width in pixels, fractions included.
    pub fn length(&mut self, text: &str, color: bool) -> f64 {
        self.layout(text, color).iter().map(|g| g.1).sum::<i32>() as f64 / 64.0
    }

    /// From the middle of the text (half its width, middle between ascender and descender) to the
    /// start of its baseline, in whole pixels: Pillow's anchor "mm".
    pub fn middle(&mut self, text: &str) -> (i32, i32) {
        let width: i32 = self.layout(text, false).iter().map(|g| g.1).sum();
        (-pixel(width / 2), pixel((self.metrics.ascender + self.metrics.descender) / 2))
    }

    /// Coverage of the text; start is the fraction of a pixel the pen begins at.
    pub fn mask(&mut self, text: &str, start: (f32, f32)) -> Run {
        self.render(text, start, None)
    }

    /// The text in RGBA: colour glyphs in their own colours, others in ink.
    pub fn color_mask(&mut self, text: &str, start: (f32, f32), ink: [u8; 3]) -> Run {
        self.render(text, start, Some(ink))
    }

    fn render(&mut self, text: &str, start: (f32, f32), ink: Option<[u8; 3]>) -> Run {
        let color = ink.is_some();
        if let Some([r, g, b]) = ink {
            // SAFETY: self.face is open.
            unsafe { cg_ink(self.face, r, g, b) };
        }
        let glyphs = self.layout(text, color);
        let (mut x_min, mut x_max, mut y_min, mut y_max, mut pen) = (0, 0, 0, 0, 0);
        for &(index, advance) in &glyphs {
            let px = pixel(pen);
            pen += advance;
            x_max = x_max.max(pixel(pen));
            let Some(g) = self.glyph(index, color, false) else { continue };
            (x_min, x_max) = (x_min.min(g.x_min + px), x_max.max(g.x_max + px));
            (y_min, y_max) = (y_min.min(g.y_min), y_max.max(g.y_max));
        }
        let w = x_max - x_min + start.0.ceil() as i32;
        let h = y_max - y_min + start.1.ceil() as i32;
        let n = if color { 4 } else { 1 };
        let mut data = vec![0; (w * h) as usize * n];

        // the bitmaps may reach further than the outlines' boxes
        let (mut left, mut top, mut pen) = (0, 0, 0);
        for &(index, advance) in &glyphs {
            if let Some(g) = self.glyph(index, color, true) {
                (left, top) = (left.min(g.left + pixel(pen)), top.max(g.top));
            }
            pen += advance;
        }
        let mut pen = ((-left as f32 + start.0) * 64.0).round() as i32;
        let py = pixel(((-top as f32 - start.1) * 64.0).round() as i32);
        for (index, advance) in glyphs {
            if let Some(g) = self.glyph(index, color, true).filter(|g| !g.pixels.is_null()) {
                let (x0, y0) = (pixel(pen) + g.left, -(py + g.top));
                for row in (0..g.rows).filter(|r| (0..h).contains(&(y0 + r))) {
                    for col in (0..g.width).filter(|c| (0..w).contains(&(x0 + c))) {
                        let at = ((y0 + row) * w + x0 + col) as usize * n;
                        blend(&mut data[at..at + n], g.pixel(row, col), ink);
                    }
                }
            }
            pen += advance;
        }
        Run { w: w as usize, h: h as usize, offset: (x_min, -y_max), data }
    }
}

enum Pixel {
    Coverage(u32),
    /// Straight (not premultiplied) colour and alpha.
    Color([u32; 3], u32),
}

impl Glyph {
    fn pixel(&self, row: i32, col: i32) -> Pixel {
        // SAFETY: row < rows and col < width; FreeType's bitmap has `pitch` bytes per row, the mode
        // says how many belong to a pixel, and it lives until the next glyph is loaded.
        unsafe {
            let line = self.pixels.offset(row as isize * self.pitch as isize);
            match self.mode {
                1 => Pixel::Coverage(if *line.add(col as usize / 8) >> (7 - col % 8) & 1 == 1 { 255 } else { 0 }),
                7 => {
                    let p = std::slice::from_raw_parts(line.add(col as usize * 4), 4);
                    let a = p[3] as u32;
                    let straight = |v: u8| (255 * v as u32).checked_div(a).unwrap_or(0).min(255);
                    Pixel::Color([straight(p[2]), straight(p[1]), straight(p[0])], a)
                }
                2 => Pixel::Coverage(*line.add(col as usize) as u32),
                _ => Pixel::Coverage(0), // 2 and 4 bit greys: only in old bitmap fonts
            }
        }
    }
}

fn blend(to: &mut [u8], p: Pixel, ink: Option<[u8; 3]>) {
    let (color, a) = match p {
        Pixel::Coverage(a) => (ink.unwrap_or_default().map(u32::from), a),
        Pixel::Color(c, a) => (c, a),
    };
    if a == 0 {
        return;
    }
    let (rgb, alpha) = to.split_at_mut(to.len() - 1);
    let below = alpha[0] as u32;
    for (to, c) in rgb.iter_mut().zip(color) {
        let t = *to as u32 * (255 - a) + c * a + 128;
        *to = if below > 0 { (((t >> 8) + t) >> 8) as u8 } else { c as u8 };
    }
    alpha[0] = (a + mul255(below, 255 - a)).min(255) as u8;
}
