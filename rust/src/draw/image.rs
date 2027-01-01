//! Images and compositing with Pillow's rounding (AlphaComposite.c, Paste.c, Blend.c, Chops.c).

use super::ft::mul255;
use crate::palette::Rgb as Color;

/// N bytes per pixel, rows from the top, no padding.
#[derive(Clone, Debug, PartialEq)]
pub struct Image<const N: usize> {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

pub type Mask = Image<1>;
pub type Rgb = Image<3>;
/// Straight alpha, not premultiplied.
pub type Rgba = Image<4>;

/// Pillow's BLEND: `below` covered by `above` at a / 255.
fn cover(a: u8, below: u8, above: u8) -> u8 {
    let t = below as u32 * (255 - a as u32) + above as u32 * a as u32;
    mul255(t, 1) as u8
}

impl<const N: usize> Image<N> {
    pub fn new(w: usize, h: usize, fill: [u8; N]) -> Self {
        Image { w, h, data: fill.repeat(w * h) }
    }

    pub fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let at = (y * self.w + x) * N;
        &self.data[at..at + N]
    }

    /// For every row where an image of (w, h) placed at (x, y) overlaps this one: the overlapping
    /// bytes here, and where they start in the other one (in pixels).
    fn overlap(&mut self, w: usize, h: usize, x: i32, y: i32) -> impl Iterator<Item = (&mut [u8], usize)> {
        let (sw, sh, w, h) = (self.w as i32, self.h as i32, w as i32, h as i32);
        let (x0, x1) = (x.max(0), (x + w).min(sw).max(x.max(0)));
        let rows = y.max(0)..(y + h).min(sh).max(y.max(0));
        let first = rows.start as usize;
        let empty = x0 >= x1;
        self.data
            .chunks_mut((self.w * N).max(1))
            .skip(first)
            .take(if empty { 0 } else { rows.len() })
            .enumerate()
            .map(move |(i, row)| {
                let from = (first as i32 + i as i32 - y) * w + x0 - x;
                (&mut row[x0 as usize * N..x1 as usize * N], from as usize)
            })
    }

    /// The part inside the box; what lies outside the image is 0.
    pub fn crop(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let mut out = Image::new((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize, [0; N]);
        out.paste(self, -x0, -y0);
        out
    }

    pub fn paste(&mut self, src: &Self, x: i32, y: i32) {
        for (row, from) in self.overlap(src.w, src.h, x, y) {
            row.copy_from_slice(&src.data[from * N..from * N + row.len()]);
        }
    }

    /// src where the mask (of the same size) is 255, mixed where it is between.
    pub fn paste_masked(&mut self, src: &Self, mask: &Mask, x: i32, y: i32) {
        for (row, from) in self.overlap(src.w, src.h, x, y) {
            let src = src.data[from * N..].chunks(N);
            for ((to, src), a) in row.chunks_mut(N).zip(src).zip(&mask.data[from..]) {
                for (to, src) in to.iter_mut().zip(src) {
                    *to = cover(*a, *to, *src);
                }
            }
        }
    }

    /// Larger: column x and row y come this many more times.
    pub fn stretched(&self, (x, wider): (usize, usize), (y, higher): (usize, usize)) -> Self {
        let mut data = Vec::with_capacity((self.w + wider) * (self.h + higher) * N);
        for (i, row) in self.data.chunks(self.w * N).enumerate() {
            let from = data.len();
            data.extend_from_slice(&row[..x * N]);
            data.extend(row[x * N..][..N].repeat(wider));
            data.extend_from_slice(&row[x * N..]);
            if i == y {
                let line = data[from..].to_vec();
                data.extend(line.repeat(higher));
            }
        }
        Image { w: self.w + wider, h: self.h + higher, data }
    }

    pub fn map(&self, f: impl Fn(u8) -> u8) -> Self {
        Image { w: self.w, h: self.h, data: self.data.iter().map(|v| f(*v)).collect() }
    }

    /// Both images have the same size.
    fn zip(&self, other: &Self, f: impl Fn(u8, u8) -> u8) -> Self {
        debug_assert_eq!((self.w, self.h), (other.w, other.h));
        let data = self.data.iter().zip(&other.data).map(|(a, b)| f(*a, *b)).collect();
        Image { w: self.w, h: self.h, data }
    }

    /// This image at t = 0, other at t = 1.
    pub fn blend(&self, other: &Self, t: f32) -> Self {
        self.zip(other, |a, b| (a as f32 + t * (b as f32 - a as f32)) as u8)
    }
}

impl Mask {
    pub fn multiply(&self, other: &Mask) -> Mask {
        self.zip(other, |a, b| (a as u32 * b as u32 / 255) as u8)
    }

    pub fn lighter(&self, other: &Mask) -> Mask {
        self.zip(other, u8::max)
    }

    pub fn subtract(&self, other: &Mask) -> Mask {
        self.zip(other, u8::saturating_sub)
    }

    pub fn invert(&self) -> Mask {
        self.map(|v| 255 - v)
    }

    /// The mask at alpha / 255 of its strength.
    pub fn fade(&self, alpha: u8) -> Mask {
        self.map(|v| (v as u32 * alpha as u32 / 255) as u8)
    }
}

impl Rgb {
    /// Opaque.
    pub fn to_rgba(&self) -> Rgba {
        let data = self.data.chunks(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        Image { w: self.w, h: self.h, data }
    }
}

impl Rgba {
    /// One colour, as opaque as the mask says.
    pub fn solid([r, g, b]: Color, alpha: &Mask) -> Rgba {
        let data = alpha.data.iter().flat_map(|a| [r, g, b, *a]).collect();
        Image { w: alpha.w, h: alpha.h, data }
    }

    /// Without the alpha channel.
    pub fn to_rgb(&self) -> Rgb {
        let data = self.data.as_chunks::<4>().0.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]).collect();
        Image { w: self.w, h: self.h, data }
    }

    pub fn alpha(&self) -> Mask {
        let data = self.data.chunks(4).map(|p| p[3]).collect();
        Image { w: self.w, h: self.h, data }
    }

    /// Replace the alpha channel by a mask of the same size.
    pub fn set_alpha(&mut self, alpha: &Mask) {
        for (p, a) in self.data.chunks_mut(4).zip(&alpha.data) {
            p[3] = *a;
        }
    }

    /// The bytes Windows wants for a window with transparency.
    pub fn premultiplied_bgra(&self) -> Vec<u8> {
        let mut out = self.data.clone();
        for p in out.as_chunks_mut::<4>().0 {
            let [r, g, b, a] = *p;
            let dim = |v: u8| mul255(v as u32, a as u32) as u8;
            *p = [dim(b), dim(g), dim(r), a];
        }
        out
    }

    /// Lay src over this image (Pillow's alpha_composite).
    pub fn composite(&mut self, src: &Rgba, x: i32, y: i32) {
        const BITS: u32 = 7;
        for (row, from) in self.overlap(src.w, src.h, x, y) {
            for (to, src) in row.chunks_mut(4).zip(src.data[from * 4..].chunks(4)) {
                let a = src[3] as u32;
                if a == 0 {
                    continue;
                }
                let out = a * 255 + to[3] as u32 * (255 - a);
                let above = a * 255 * 255 * (1 << BITS) / out;
                let below = 255 * (1 << BITS) - above;
                for (to, src) in to.iter_mut().zip(&src[..3]) {
                    let t = *src as u32 * above + *to as u32 * below + (0x80 << BITS);
                    *to = ((((t >> 8) + t) >> 8) >> BITS) as u8;
                }
                to[3] = mul255(out, 1) as u8;
            }
        }
    }

    /// Fill with ink through a mask, as ImageDraw puts text on an image.
    pub fn fill_mask(&mut self, x: i32, y: i32, mask: &Mask, ink: [u8; 4]) {
        for (row, from) in self.overlap(mask.w, mask.h, x, y) {
            for (to, a) in row.chunks_mut(4).zip(&mask.data[from..]) {
                // on a fully transparent pixel the colour is taken whole, or edges would be dark
                let color = if to[3] == 0 && *a != 0 { 255 } else { *a };
                for (i, (to, ink)) in to.iter_mut().zip(ink).enumerate() {
                    *to = cover(if i == 3 { *a } else { color }, *to, ink);
                }
            }
        }
    }
}
