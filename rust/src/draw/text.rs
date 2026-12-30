//! Text in the design's font, with other fonts filling in the characters it lacks.

use super::bidi::visual;
use super::ft::Face;
use super::image::{Image, Mask, Rgba};
use super::painter::Ui;
use crate::log::log_error;
use crate::num::{py_round, py_round_to};
use crate::palette::Rgb as Color;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use unicode_normalization::char::canonical_combining_class;

/// Where Windows keeps its fonts.
#[derive(Clone, Debug)]
pub struct FontDirs {
    pub windows: PathBuf,
}

impl FontDirs {
    pub fn system() -> FontDirs {
        let windows = std::env::var_os("WINDIR").map_or_else(|| r"C:\Windows".into(), PathBuf::from);
        FontDirs { windows: windows.join("Fonts") }
    }
}

// Geist (github.com/vercel/geist-font) and Poppins (github.com/itfoundry/Poppins), OFL-1.1
const GEIST: &[u8] = include_bytes!("../../../fonts/Geist-Regular.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../../../fonts/Geist-SemiBold.ttf");
const POPPINS_LIGHT: &[u8] = include_bytes!("../../../fonts/Poppins-Light.ttf");
const POPPINS_MEDIUM: &[u8] = include_bytes!("../../../fonts/Poppins-Medium.ttf");

/// The ones Windows doesn't have.
pub fn own_fonts() -> [&'static [u8]; 4] {
    [GEIST, GEIST_SEMIBOLD, POPPINS_LIGHT, POPPINS_MEDIUM]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
}

/// What the given point is of the text: L / M / R (left, middle, right), A / M (top of the line,
/// middle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    LA,
    LM,
    MM,
    RM,
}

/// Fonts for characters missing in the main one: regular, bold, script.
const FALLBACK: [(&str, &str, Script); 12] = [
    ("YuGothM.ttc", "YuGothB.ttc", Script::Japanese),
    ("msgothic.ttc", "msgothic.ttc", Script::Japanese),
    ("malgun.ttf", "malgunbd.ttf", Script::Korean),
    ("msyh.ttc", "msyhbd.ttc", Script::Chinese), // simplified
    ("msjh.ttc", "msjhbd.ttc", Script::Other),   // traditional Chinese
    ("simsun.ttc", "simsun.ttc", Script::Chinese),
    ("LeelawUI.ttf", "LeelawUI.ttf", Script::Other), // Thai etc.
    ("Nirmala.ttc", "Nirmala.ttc", Script::Other),   // Indic scripts
    ("Nirmala.ttf", "NirmalaB.ttf", Script::Other),  // the same in older Windows
    ("seguisym.ttf", "seguisym.ttf", Script::Other), // symbols
    ("seguiemj.ttf", "seguiemj.ttf", Script::Emoji),
    ("segoeui.ttf", "seguisb.ttf", Script::Other), // Hebrew, Arabic, Georgian, Armenian
];

#[derive(Clone, Copy, PartialEq)]
enum Script {
    Japanese,
    Korean,
    Chinese,
    Emoji,
    Other,
}

/// The same Han character looks different in Japanese and Chinese fonts: the rest of the text
/// tells which one to try first.
fn first_script(text: &str) -> Script {
    let any = |ranges: &[(u32, u32)]| {
        text.chars().any(|c| ranges.iter().any(|(from, to)| (*from..=*to).contains(&(c as u32))))
    };
    if any(&[(0x3040, 0x30FF), (0x31F0, 0x31FF)]) {
        Script::Japanese
    } else if any(&[(0xAC00, 0xD7AF), (0x1100, 0x11FF), (0x3130, 0x318F)]) {
        Script::Korean
    } else {
        Script::Chinese
    }
}

/// Part of a text in one font: an index into FALLBACK, or None for the main font.
struct Segment {
    font: Option<usize>,
    text: String,
}

pub struct TextFont {
    /// Ascent and descent in pixels.
    pub asc: i32,
    pub desc: i32,
    size: u32,
    bold: bool,
    main: Option<Face>,
    windows: PathBuf,
    /// Opened when first needed; Some(None): the file is missing.
    fallback: [Option<Option<Face>>; FALLBACK.len()],
    segments: HashMap<String, Rc<[Segment]>>,
    lengths: HashMap<String, f64>,
    /// Rendered text by text, colour and tenths of a pixel.
    layers: HashMap<(String, [u8; 4], i32, i32), Rc<Rgba>>,
}

fn pixel_size(px: f64, scale: f64) -> u32 {
    py_round(px * scale).max(6.0) as u32
}

impl TextFont {
    /// px: logical size; scale: physical pixels per logical pixel.
    pub fn new(dirs: &FontDirs, ui: Ui, weight: Weight, px: f64, scale: f64) -> TextFont {
        let size = pixel_size(px, scale);
        let bold = weight == Weight::Semibold;
        let segoe = dirs.windows.join(if bold { "seguisb.ttf" } else { "segoeui.ttf" });
        let own = match (ui, bold) {
            (Ui::Material, _) => None,
            (Ui::Shadcn, false) => Some(GEIST),
            (Ui::Shadcn, true) => Some(GEIST_SEMIBOLD),
            (Ui::Neu, false) => Some(POPPINS_LIGHT),
            (Ui::Neu, true) => Some(POPPINS_MEDIUM),
        };
        let main = own
            .and_then(|data| Face::from_static(data, size))
            .or_else(|| [segoe, dirs.windows.join("segoeui.ttf")].iter().find_map(|p| Face::open(p, size)));
        if main.is_none() {
            log_error("no font for the text: segoeui.ttf can't be opened");
        }
        let (asc, desc) = main.as_ref().map_or((size as i32, 0), |f| (f.ascent(), f.descent()));
        TextFont {
            asc,
            desc,
            size,
            bold,
            main,
            windows: dirs.windows.clone(),
            fallback: Default::default(),
            segments: HashMap::new(),
            lengths: HashMap::new(),
            layers: HashMap::new(),
        }
    }

    fn face(&mut self, font: Option<usize>) -> Option<&mut Face> {
        let Some(i) = font else { return self.main.as_mut() };
        let (regular, bold, _) = FALLBACK[i];
        let name = if self.bold { bold } else { regular };
        self.fallback[i].get_or_insert_with(|| Face::open(&self.windows.join(name), self.size)).as_mut()
    }

    fn has(&mut self, font: Option<usize>, c: char) -> bool {
        self.face(font).is_some_and(|f| f.has(c))
    }

    fn segments(&mut self, text: &str) -> Rc<[Segment]> {
        if let Some(s) = self.segments.get(text) {
            return s.clone();
        }
        let first = first_script(text);
        let mut out: Vec<Segment> = Vec::new();
        for c in visual(text).chars() {
            if matches!(c as u32, 0xFE0E | 0xFE0F | 0x200B..=0x200F) {
                continue; // invisible joiners and direction marks
            }
            // a mark belongs to the letter before it; from right to left that may be a space in a font without it
            if canonical_combining_class(c) != 0
                && let Some(last) = out.last_mut().filter(|last| self.has(last.font, c))
            {
                last.text.push(c);
                continue;
            }
            let mut font = None;
            if c as u32 >= 0x250 && !self.has(None, c) {
                let mut order: Vec<usize> = (0..FALLBACK.len()).collect();
                order.sort_by_key(|i| FALLBACK[*i].2 != first);
                if c as u32 >= 0x1F000 {
                    order.sort_by_key(|i| FALLBACK[*i].2 != Script::Emoji); // in colour if possible
                }
                font = order.into_iter().find(|i| self.has(Some(*i), c));
            }
            match out.last_mut().filter(|last| last.font == font) {
                Some(last) => last.text.push(c),
                None => out.push(Segment { font, text: c.into() }),
            }
        }
        let out: Rc<[Segment]> = out.into();
        if self.segments.len() > 600 {
            self.segments.clear();
        }
        self.segments.insert(text.into(), out.clone());
        out
    }

    /// Width in pixels, fractions included.
    pub fn length(&mut self, text: &str) -> f64 {
        if let Some(w) = self.lengths.get(text) {
            return *w;
        }
        let segments = self.segments(text);
        let w = segments.iter().map(|s| self.segment_length(s)).sum();
        if self.lengths.len() > 2000 {
            self.lengths.clear();
        }
        self.lengths.insert(text.into(), w);
        w
    }

    fn segment_length(&mut self, s: &Segment) -> f64 {
        self.face(s.font).map_or(0.0, |f| f.length(&s.text, false))
    }

    pub fn draw(&mut self, img: &mut Rgba, x: f64, y: f64, text: &str, fill: [u8; 4], anchor: Anchor) {
        let length = self.length(text);
        let left = x - match anchor {
            Anchor::LA | Anchor::LM => 0.0,
            Anchor::MM => length / 2.0,
            Anchor::RM => length,
        };
        if !((0.0..img.w as f64).contains(&x) && (0.0..img.h as f64).contains(&y)) {
            let base = match anchor {
                Anchor::LA => y + self.asc as f64,
                _ => y + (self.asc - self.desc) as f64 / 2.0,
            };
            return self.draw_on(img, left, base, text, fill);
        }
        // from a cached layer: rendered once per text, colour and tenth of a pixel, not every frame
        let top = y - if anchor == Anchor::LA { 0.0 } else { (self.asc + self.desc) as f64 / 2.0 };
        let (ix, iy) = (left.floor(), top.floor());
        let (fx, fy) = (py_round_to(left - ix, 1), py_round_to(top - iy, 1));
        let pad = self.size as i32 / 2 + 2; // room for accents / overhang outside the metrics
        let key = (text.to_string(), fill, (fx * 10.0).round() as i32, (fy * 10.0).round() as i32);
        let layer = match self.layers.get(&key) {
            Some(layer) => layer.clone(),
            None => {
                let w = length.ceil() as i32 + 2 * pad + 1;
                let h = self.asc + self.desc + 2 * pad + 1;
                let [r, g, b, _] = fill;
                let mut layer = Rgba::new(w as usize, h as usize, [r, g, b, 0]);
                let base = pad as f64 + fy + self.asc as f64;
                self.draw_on(&mut layer, pad as f64 + fx, base, text, fill);
                if self.layers.len() > 150 {
                    self.layers.clear();
                }
                let layer = Rc::new(layer);
                self.layers.insert(key, layer.clone());
                layer
            }
        };
        img.composite(&layer, ix as i32 - pad, iy as i32 - pad);
    }

    /// Straight onto the image; (x, base) is the start of the baseline.
    fn draw_on(&mut self, img: &mut Rgba, mut x: f64, base: f64, text: &str, fill: [u8; 4]) {
        for s in self.segments(text).iter() {
            let emoji = s.font.is_some_and(|i| FALLBACK[i].2 == Script::Emoji);
            let start = (x.fract() as f32, base.fract() as f32);
            let [r, g, b, alpha] = fill;
            if let Some(face) = self.face(s.font) {
                if emoji {
                    let run = face.color_mask(&s.text, start, [r, g, b]);
                    let mut color = Image { w: run.w, h: run.h, data: run.data };
                    let mask = color.alpha();
                    color.set_alpha(&Mask::new(run.w, run.h, [alpha]));
                    img.paste_masked(&color, &mask, x as i32 + run.offset.0, base as i32 + run.offset.1);
                } else {
                    let run = face.mask(&s.text, start);
                    let mask = Image { w: run.w, h: run.h, data: run.data };
                    img.fill_mask(x as i32 + run.offset.0, base as i32 + run.offset.1, &mask, fill);
                }
            }
            x += self.segment_length(s);
        }
    }
}

/// Symbols from Segoe Fluent Icons (Windows 11) or Segoe MDL2 Assets (Windows 10).
pub struct IconFont {
    face: Option<Face>,
}

impl IconFont {
    pub fn new(dirs: &FontDirs, px: f64, scale: f64) -> IconFont {
        let open = |name: &str| Face::open(&dirs.windows.join(name), pixel_size(px, scale));
        IconFont { face: open("SegoeIcons.ttf").or_else(|| open("segmdl2.ttf")) }
    }

    /// Centred on (cx, cy).
    pub fn draw(&mut self, img: &mut Rgba, cx: f64, cy: f64, icon: char, [r, g, b]: Color) {
        let Some(face) = &mut self.face else { return };
        let text = icon.to_string();
        let run = face.mask(&text, (cx.fract() as f32, cy.fract() as f32));
        let (dx, dy) = face.middle(&text);
        let mask = Image { w: run.w, h: run.h, data: run.data };
        let (x, y) = (cx as i32 + dx + run.offset.0, cy as i32 + dy + run.offset.1);
        img.fill_mask(x, y, &mask, [r, g, b, 255]);
    }
}

/// The text, cut and ended with "…" if it is wider than maxw.
pub fn fit_text(text: &str, font: &mut TextFont, maxw: f64) -> String {
    if font.length(text) <= maxw {
        return text.into();
    }
    let mut text = text;
    while !text.is_empty() && font.length(&format!("{text}…")) > maxw {
        text = text.char_indices().next_back().map_or("", |(last, _)| &text[..last]);
    }
    format!("{}…", text.trim_end())
}

/// Chinese and Japanese may break after any character.
fn breaks_anywhere(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0xA4CF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..)
}

/// At most maxlines lines of at most maxw; the last one is cut if there is more.
pub fn wrap_text(text: &str, font: &mut TextFont, maxw: f64, maxlines: usize) -> Vec<String> {
    let mut tokens: Vec<(String, bool)> = Vec::new(); // text, preceded by a space
    for (i, word) in text.split_whitespace().enumerate() {
        let mut part = String::new();
        let mut space = i > 0;
        for c in word.chars() {
            if breaks_anywhere(c) {
                if !part.is_empty() {
                    tokens.push((std::mem::take(&mut part), space));
                    space = false;
                }
                tokens.push((c.into(), space));
                space = false;
            } else {
                part.push(c);
            }
        }
        if !part.is_empty() {
            tokens.push((part, space));
        }
    }
    let join = |line: &mut String, (token, space): &(String, bool)| {
        if *space && !line.is_empty() {
            line.push(' ');
        }
        line.push_str(token);
    };
    let (mut lines, mut line) = (Vec::new(), String::new());
    for (i, token) in tokens.iter().enumerate() {
        let mut longer = line.clone();
        join(&mut longer, token);
        if line.is_empty() || font.length(&longer) <= maxw {
            line = longer;
            continue;
        }
        lines.push(std::mem::replace(&mut line, token.0.clone()));
        if lines.len() + 1 == maxlines {
            tokens[i + 1..].iter().for_each(|t| join(&mut line, t));
            break;
        }
    }
    lines.push(line);
    lines.iter().map(|l| fit_text(l, font, maxw)).collect()
}
