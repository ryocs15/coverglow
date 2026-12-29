//! The share card: the song as a picture for others.

use super::normal::opaque;
use super::*;
use crate::draw::scale::{Filter, gaussian_blur, resize};
use crate::draw::text::{Anchor, fit_text, wrap_text};
use crate::lang::t_in;
use crate::palette::readable;

/// Size in pixels; laid out as 400 x 500.
const SIZE: (usize, usize) = (1080, 1350);
const S: f64 = 1080.0 / 400.0;

impl Widget {
    pub fn share_card(&mut self, title: &str, artist: &str) -> Rgb {
        let (wide, high, art) = (400.0, 500.0, 280.0);
        let surface = self.pal["surface"];
        let mut img = Rgb::new(SIZE.0, SIZE.1, surface);
        if let Some(cover) = &self.cover {
            // the cover, large and blurred
            let back = resize(cover, SIZE.1, SIZE.1, Filter::Bilinear).crop(135, 0, 1215, 1350);
            img = gaussian_blur(&back, 60.0).blend(&img, 0.45);
        }
        let mut img = img.to_rgba();
        let (left, top) = ((wide - art) / 2.0, 50.0);
        let place = |down: f64| {
            let (y0, y1) = (top + down, top + art + down);
            Shape::rect(left * S, y0 * S, (left + art) * S, y1 * S, 26.0 * S)
        };
        if let Some(cover) = &self.cover {
            let mut shadow = Rgba::new(SIZE.0, SIZE.1, [0; 4]);
            self.painter.rr(&mut shadow, place(10.0), [0; 3], 110);
            img.composite(&gaussian_blur(&shadow, 30.0), 0, 0);
            let art = self.painter.rounded_image(cover, py_round(art * S) as usize, 26.0 * S);
            img.composite(&art, py_round(left * S) as i32, py_round(top * S) as i32);
        } else {
            self.painter.rr(&mut img, place(0.0), self.pal["surface_highest"], 255);
        }

        let font = |weight, px| TextFont::new(&self.dirs, self.look.ui, weight, px, S);
        let (mut large, mut small) = (font(Weight::Semibold, 24.0), font(Weight::Regular, 16.0));
        let (middle, room) = (wide / 2.0 * S, (wide - 60.0) * S);
        let mut y = top + art + 40.0;
        for line in wrap_text(title, &mut large, room, 2) {
            large.draw(&mut img, middle, y * S, &line, opaque(self.pal["on_surface"]), Anchor::MM);
            y += 30.0;
        }
        let artist = fit_text(artist, &mut small, room);
        small.draw(&mut img, middle, (y + 4.0) * S, &artist, opaque(self.pal["on_surface_variant"]), Anchor::MM);
        let accent = readable(self.pal["primary"], surface, self.pal["on_surface"], 4.5);
        let playing = format!("♫  {}", t_in(self.look.lang, "playing", &[]));
        let mut tiny = font(Weight::Semibold, 11.0);
        tiny.draw(&mut img, middle, (high - 26.0) * S, &playing, opaque(accent), Anchor::MM);
        img.to_rgb()
    }
}
