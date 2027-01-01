//! Coverglow's drawing helpers: rounded shapes in the three design languages, neumorphic shadows,
//! rounded covers and the glass background.

use super::image::{Image, Mask, Rgb, Rgba};
use super::scale::{Filter, gaussian_blur, resize};
use super::shapes;
use crate::num::py_round;
use crate::palette::Rgb as Color;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ui {
    /// Material You: big radii, tonal fills.
    Material,
    /// shadcn/ui: neutral colours, thin borders, small corners.
    Shadcn,
    /// Neumorphic: soft raised shapes.
    Neu,
}

impl Ui {
    pub fn from_config(name: &str) -> Ui {
        match name {
            "shadcn" => Ui::Shadcn,
            "neu" => Ui::Neu,
            _ => Ui::Material,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub ui: Ui,
    /// shadcn: largest corner radius (--radius 0.625rem).
    pub r: f64,
    /// Circles at least this wide are buttons: square in shadcn, raised in neu.
    pub btn: f64,
    /// neu: light and dark shadow.
    pub hi: Color,
    pub lo: Color,
    /// neu: the card's colour.
    pub surf: Color,
    /// neu: glass card in light mode (RYOCS glass look).
    pub glass: bool,
    /// neu: see-through card.
    pub clear: bool,
    /// shadcn: buttons on a glass / translucent card.
    pub see: bool,
}

impl Style {
    /// s: physical pixels per logical pixel.
    pub fn new(ui: Ui, s: f64) -> Style {
        Style {
            ui,
            r: 10.0 * s,
            btn: 30.0 * s,
            hi: [255; 3],
            lo: [197, 199, 204],
            surf: [233, 234, 236],
            glass: false,
            clear: false,
            see: false,
        }
    }
}

/// A rounded rectangle or ellipse in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub r: f64,
    pub ellipse: bool,
}

impl Shape {
    pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Shape {
        Shape { x0, y0, x1, y1, r, ellipse: false }
    }

    pub fn circle(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
        Shape { x0, y0, x1, y1, r: 0.0, ellipse: true }
    }

    fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    /// The radius, at most half of the shorter side.
    fn fitting_radius(&self) -> f64 {
        self.r.min(self.width() / 2.0).min(self.height() / 2.0).max(0.0)
    }

    pub fn moved(self, dx: f64, dy: f64) -> Shape {
        Shape { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy, ..self }
    }

    /// Smaller by b on every side.
    pub fn inset(self, b: f64) -> Shape {
        let r = (self.r - b).max(0.0);
        Shape { x0: self.x0 + b, y0: self.y0 + b, x1: self.x1 - b, y1: self.y1 - b, r, ..self }
    }

    /// The straight middle of its sides in a picture of w x h, `margin` pixels away from the corners:
    /// a column and a row, each with how many equal ones follow. It can be drawn without those, then
    /// stretched.
    pub fn straight(&self, margin: f64, (w, h): (usize, usize)) -> [(usize, usize); 2] {
        [(self.x0, self.x1, w), (self.y0, self.y1, h)].map(|(from, to, size)| {
            let first = (from + self.r + margin).ceil().max(0.0);
            let equal = (to.min(size as f64) - self.r - margin - first) as usize; // below 0 is 0
            // outside of the picture the corners are rounded the other way
            if equal > 0 && from >= 0.0 { (first as usize, equal) } else { (0, 0) }
        })
    }

    /// Without so many pixels of its middle.
    pub fn shortened(self, across: usize, down: usize) -> Shape {
        Shape { x1: self.x1 - across as f64, y1: self.y1 - down as f64, ..self }
    }

    fn is_button(&self, size: f64) -> bool {
        self.ellipse && self.width() >= size && (self.width() - self.height()).abs() < 1.0
    }

    /// The whole pixels the shape touches: left, top, width, height.
    pub fn pixels(&self) -> (i32, i32, i32, i32) {
        let (x, y) = (self.x0.floor() as i32, self.y0.floor() as i32);
        (x, y, self.x1.ceil() as i32 - x, self.y1.ceil() as i32 - y)
    }
}

/// Shadow offset, blur sigma, colour, alpha.
type Shadow = (f64, f64, f64, Color, u8);

pub struct Painter {
    pub style: Style,
    masks: HashMap<(usize, usize, [i32; 5], bool), Rc<Mask>>,
    /// Blurred shapes: inset, size, radius, blur, fractions of the corners.
    blurs: HashMap<(bool, [i32; 9], bool), Rc<Mask>>,
}

impl Painter {
    pub fn new(style: Style) -> Painter {
        Painter { style, masks: HashMap::new(), blurs: HashMap::new() }
    }

    /// Smooth-edged mask of a shape in an image of w x h.
    pub fn shape_mask(&mut self, w: usize, h: usize, s: Shape) -> Rc<Mask> {
        let key = (w, h, [s.x0, s.y0, s.x1, s.y1, s.r].map(hundredths), s.ellipse);
        if let Some(m) = self.masks.get(&key) {
            return m.clone();
        }
        const SS: f64 = 4.0;
        // four times the size is a lot of work, so the straight middle is left out
        let [across, down] = if s.ellipse { [(0, 0); 2] } else { s.straight(2.0, (w, h)) };
        let (s, w, h) = (s.shortened(across.1, down.1), w - across.1, h - down.1);
        let mut big = Mask::new(w * 4, h * 4, [0]);
        let b = [s.x0 * SS, s.y0 * SS, s.x1 * SS - 1.0, s.y1 * SS - 1.0];
        if s.ellipse {
            shapes::ellipse(&mut big, b);
        } else {
            shapes::rounded_rectangle(&mut big, b, s.r * SS);
        }
        let m = Rc::new(resize(&big, w, h, Filter::Box).stretched(across, down));
        if self.masks.len() > 400 {
            self.masks.clear();
        }
        self.masks.insert(key, m.clone());
        m
    }

    /// Left, top and mask of the shape; None if it is empty.
    fn boxed(&mut self, s: Shape) -> Option<(i32, i32, Rc<Mask>)> {
        let (x, y, w, h) = s.pixels();
        let local = Shape { r: s.fitting_radius(), ..s.moved(-x as f64, -y as f64) };
        (w > 0 && h > 0).then(|| (x, y, self.shape_mask(w as usize, h as usize, local)))
    }

    /// A filled shape. In shadcn corners are capped and round buttons become squares; in neu round
    /// buttons are raised.
    pub fn rr(&mut self, img: &mut Rgba, mut s: Shape, color: Color, alpha: u8) {
        if s.width() < 0.5 || s.height() < 0.5 {
            return;
        }
        if self.style.ui == Ui::Shadcn {
            if s.is_button(self.style.btn) {
                (s.ellipse, s.r) = (false, self.style.r * 0.8); // rounded-md (radius - 2px)
            } else if !s.ellipse {
                s.r = s.r.min(self.style.r);
            }
        }
        if self.style.ui == Ui::Neu && alpha == 255 && s.is_button(self.style.btn * 1.2) {
            self.neu_btn(img, Shape { r: 0.0, ..s }, color, false);
        } else {
            self.fill(img, s, color, alpha);
        }
    }

    /// A filled shape just as it is given, whatever the design.
    pub fn fill(&mut self, img: &mut Rgba, s: Shape, color: Color, alpha: u8) {
        if s.width() < 0.5 || s.height() < 0.5 {
            return;
        }
        // only the part inside the image: a mask cut off there has other edge pixels
        let (x, y) = (s.x0.floor().max(0.0), s.y0.floor().max(0.0));
        let (w, h) = ((img.w as f64).min(s.x1.ceil()) - x, (img.h as f64).min(s.y1.ceil()) - y);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let local = Shape { r: s.fitting_radius(), ..s.moved(-x, -y) };
        let mask = self.shape_mask(w as usize, h as usize, local);
        let layer = if alpha < 255 { Rgba::solid(color, &mask.fade(alpha)) } else { Rgba::solid(color, &mask) };
        img.composite(&layer, x as i32, y as i32);
    }

    /// Like RYOCS --up-s / --in, or their glass versions.
    fn shadows(&self, inset: bool) -> Vec<Shadow> {
        let s = self.style.btn / 30.0;
        const GLASS: Color = [50, 62, 90];
        match (self.style.glass, inset) {
            (true, true) => vec![(0.0, 2.0 * s, 3.0 * s, GLASS, 33)],
            (true, false) => vec![(0.0, 4.0 * s, 5.0 * s, GLASS, 66)],
            (false, _) => {
                // half the CSS blur radius is the sigma
                let (d, blur) = if inset { (3.0 * s, 3.5 * s) } else { (4.0 * s, 4.5 * s) };
                vec![(d, d, blur, self.style.lo, 255), (-d, -d, blur, self.style.hi, 255)]
            }
        }
    }

    fn blurred(&mut self, key: (bool, [i32; 9], bool), draw: impl FnOnce(&mut Self) -> Mask) -> Rc<Mask> {
        if let Some(m) = self.blurs.get(&key) {
            return m.clone();
        }
        let m = Rc::new(draw(self));
        if self.blurs.len() > 60 {
            self.blurs.clear();
        }
        self.blurs.insert(key, m.clone());
        m
    }

    /// Soft shadow: light at the top left, dark at the bottom right. It only lands on pixels
    /// already drawn, so it never spills outside the card.
    pub fn neu_raise(&mut self, img: &mut Rgba, s: Shape) {
        let (w, h) = (py_round(s.width()).max(1.0), py_round(s.height()).max(1.0));
        for (dx, dy, blur, color, alpha) in self.shadows(false) {
            let pad = shadow_pad(dx, dy, blur);
            let numbers = [w as i32, h as i32, py_round(s.r) as i32, tenths(blur), pad, 0, 0, 0, 0];
            let m = self.blurred((false, numbers, s.ellipse), |p| {
                let (wide, high) = (w as usize + 2 * pad as usize, h as usize + 2 * pad as usize);
                let shape = Shape { x0: 0.0, y0: 0.0, x1: w, y1: h, ..s };
                let shape = Shape { r: shape.fitting_radius(), ..shape };
                let mut m = Mask::new(wide, high, [0]);
                m.paste(&p.shape_mask(w as usize, h as usize, shape), pad, pad);
                gaussian_blur(&m, blur as f32)
            });
            let x = py_round(s.x0 - pad as f64 + dx) as i32;
            let y = py_round(s.y0 - pad as f64 + dy) as i32;
            let below = img.crop(x, y, x + m.w as i32, y + m.h as i32).alpha();
            img.composite(&Rgba::solid(color, &m.fade(alpha).multiply(&below)), x, y);
        }
    }

    /// RYOCS glass sheen: white gloss from top to bottom and a thin white inner edge.
    pub fn neu_glass(&mut self, img: &mut Rgba, s: Shape) {
        let Some((x, y, m)) = self.boxed(s) else { return };
        let gloss: Vec<u8> = (0..m.h)
            .map(|i| {
                let t = i as f64 / (m.h as f64 - 1.0).max(1.0);
                let v = if t < 0.6 { 0.42 - 0.30 * t / 0.6 } else { 0.12 + 0.10 * (t - 0.6) / 0.4 };
                py_round(255.0 * v) as u8
            })
            .collect();
        let gloss = Image { w: m.w, h: m.h, data: gloss.iter().flat_map(|v| vec![*v; m.w]).collect() };
        let b = (1.5 * self.style.btn / 30.0).max(1.0);
        let local = Shape { r: s.fitting_radius(), ..s.moved(-x as f64, -y as f64) };
        let inner = self.shape_mask(m.w, m.h, local.inset(b));
        let sheen = gloss.multiply(&m).lighter(&m.subtract(&inner).fade(190));
        img.composite(&Rgba::solid([255; 3], &sheen), x, y);
    }

    /// Soft UI button: card-coloured body, raised by two soft shadows, or sunk in while pressed.
    /// On a glass / translucent card the body shows the card through instead of an opaque disc.
    pub fn neu_btn(&mut self, img: &mut Rgba, s: Shape, color: Color, pressed: bool) {
        // accent-filled buttons (e.g. shuffle on) stay solid; card-coloured ones go see-through
        let apart = color.iter().zip(self.style.surf).map(|(a, b)| a.abs_diff(b)).max();
        let see = (self.style.glass || self.style.clear) && apart < Some(40);
        let under = self.boxed(s).filter(|_| see).map(|(x, y, m)| {
            let card = img.crop(x, y, x + m.w as i32, y + m.h as i32);
            (x, y, m, card)
        });
        if !pressed {
            self.neu_raise(img, s);
        }
        if let Some((x, y, m, card)) = under {
            img.paste_masked(&card, &m, x, y); // the card's back under the body, without shadow
            self.fill(img, s, color, 60);
            if self.style.glass {
                self.neu_glass(img, s);
            }
        } else {
            self.fill(img, s, color, 255);
        }
        if pressed {
            self.neu_inset(img, s);
        }
    }

    /// Shadows on the inner edge: dark at the top left, light at the bottom right.
    pub fn neu_inset(&mut self, img: &mut Rgba, s: Shape) {
        let Some((x, y, m)) = self.boxed(s) else { return };
        let (w, h) = (m.w as i32, m.h as i32);
        for (dx, dy, blur, color, alpha) in self.shadows(true) {
            let pad = shadow_pad(dx, dy, blur);
            let [a, b, c, d] = [s.x0, s.y0, s.x1, s.y1].map(|v| hundredths(v.rem_euclid(1.0)));
            let numbers = [w, h, py_round(s.r) as i32, tenths(blur), pad, a, b, c, d];
            let around = self.blurred((true, numbers, s.ellipse), |_| {
                let mut out = Mask::new((w + 2 * pad) as usize, (h + 2 * pad) as usize, [255]);
                out.paste(&m.invert(), pad, pad);
                gaussian_blur(&out, blur as f32)
            });
            let cx = py_round(pad as f64 - dx) as i32;
            let cy = py_round(pad as f64 - dy) as i32;
            let shadow = around.crop(cx, cy, cx + w, cy + h).multiply(&m).fade(alpha);
            img.composite(&Rgba::solid(color, &shadow), x, y);
        }
    }

    /// The middle square of a picture, size x size, with round corners.
    pub fn rounded_image(&mut self, src: &Rgb, size: usize, radius: f64) -> Rgba {
        let cap = if self.style.ui == Ui::Shadcn { self.style.r * 0.8 } else { f64::INFINITY };
        let (w, h) = (src.w as i32, src.h as i32);
        let m = w.min(h);
        let square = src.crop((w - m) / 2, (h - m) / 2, (w + m) / 2, (h + m) / 2);
        let mut img = resize(&square, size, size, Filter::Lanczos).to_rgba();
        let side = size as f64;
        img.set_alpha(&self.shape_mask(size, size, Shape::rect(0.0, 0.0, side, side, radius.min(cap))));
        img
    }
}

/// Room around a shape for its shadow.
fn shadow_pad(dx: f64, dy: f64, blur: f64) -> i32 {
    (dx.abs().max(dy.abs()) + blur * 3.0) as i32 + 1
}

fn hundredths(v: f64) -> i32 {
    (v * 100.0).round() as i32
}

fn tenths(v: f64) -> i32 {
    (v * 10.0).round() as i32
}

/// Piece of the quarter-size blurred wallpaper behind the screen rect (x, y, w, h), full size.
/// mon: top left corner of the monitor the wallpaper belongs to.
pub fn glass_crop(small: &Rgb, mon: (i32, i32), x: i32, y: i32, w: usize, h: usize) -> Rgb {
    let (rx, ry) = ((x - mon.0) as f64 / 4.0, (y - mon.1) as f64 / 4.0);
    let round = |v: f64| py_round(v) as i32;
    let part = small.crop(round(rx), round(ry), round(rx + w as f64 / 4.0) + 1, round(ry + h as f64 / 4.0) + 1);
    resize(&part, w + 4, h + 4, Filter::Bilinear).crop(0, 0, w as i32, h as i32)
}
