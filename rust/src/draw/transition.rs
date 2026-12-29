//! A change of view: the old and new pictures cross-fade while the card grows or shrinks.

use super::image::{Mask, Rgba};
use super::painter::{Painter, Shape};
use crate::num::py_round;

pub struct Transition {
    old: Rgba,
    new: Rgba,
    heights: (f64, f64),
    /// Width of the card; the pictures may be wider.
    width: i32,
    radii: (f64, f64),
    /// The bottom edge stays where it is (else the top edge).
    from_bottom: bool,
    seconds: f64,
    start: f64,
}

impl Transition {
    /// The upper old_h / new_h rows of the pictures are the card.
    #[allow(clippy::too_many_arguments)] // two pictures, their sizes and the timing
    pub fn new(
        old: &Rgba,
        old_h: usize,
        new: &Rgba,
        new_h: usize,
        width: usize,
        radii: (f64, f64),
        from_bottom: bool,
        seconds: f64,
        now: f64,
    ) -> Transition {
        let h = old_h.max(new_h);
        let place = |img: &Rgba, own: usize| {
            let mut out = Rgba::new(img.w, h, [0; 4]);
            let y = if from_bottom { h - own } else { 0 };
            out.paste(&img.crop(0, 0, img.w as i32, own as i32), 0, y as i32);
            out
        };
        Transition {
            old: place(old, old_h),
            new: place(new, new_h),
            heights: (old_h as f64, new_h as f64),
            width: width as i32,
            radii,
            from_bottom,
            seconds,
            start: now,
        }
    }

    /// Does the card get higher?
    pub fn grows(&self) -> bool {
        self.heights.1 > self.heights.0
    }

    /// The picture for this moment, and whether it is the last one.
    pub fn frame(&self, painter: &mut Painter, now: f64) -> (Rgba, bool) {
        let t = ((now - self.start) / self.seconds).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        let between = |(a, b): (f64, f64)| a + (b - a) * e;
        let h = between(self.heights);
        let top = if self.from_bottom { self.old.h as f64 - h } else { 0.0 };
        let (y0, y1) = (py_round(top) as i32, py_round(top + h) as i32);
        let r = (py_round(between(self.radii)) as i32).min((y1 - y0) / 2).min(self.width / 2).max(1);

        let mut frame = self.old.blend(&self.new, e as f32);
        let mut mask = Mask::new(frame.w, frame.h, [0]);
        mask.paste(&Mask::new(self.width as usize, (y1 - y0).max(0) as usize, [255]), 0, y0);
        let d = 2.0 * r as f64;
        let corners = painter.shape_mask(d as usize, d as usize, Shape::rect(0.0, 0.0, d, d, r as f64));
        for (cx, x) in [(0, 0), (r, self.width - r)] {
            for (cy, y) in [(0, y0), (r, y1 - r)] {
                mask.paste(&corners.crop(cx, cy, cx + r, cy + r), x, y);
            }
        }
        let alpha = frame.alpha().multiply(&mask);
        frame.set_alpha(&alpha);
        (frame, t >= 1.0)
    }
}
