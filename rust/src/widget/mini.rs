//! Mini mode: a pill with the cover, the title and three buttons.

use super::normal::{BLACK, Canvas, WHITE, opaque};
use super::*;
use crate::draw::image::{Image, Mask};
use crate::draw::text::{Anchor, fit_text};
use crate::fmt::fmt_percent;
use crate::lang::t_in;
use crate::palette::mix;

pub const MINI_H: f64 = 80.0;
/// The thin progress line.
const BAR_Y: f64 = 73.0;
const ART: f64 = 56.0;
/// Middle of the buttons.
const CY: f64 = MINI_H / 2.0 - 2.0;

/// The scrolling title: how long it waits at the start (s), its speed and the gap before it comes
/// round again (logical pixels).
const PAUSE: f64 = 2.0;
const SPEED: f64 = 32.0;
const GAP: f64 = 48.0;

/// A title too long for its place: drawn once, twice in a row, and shown through a window that moves.
pub(super) struct Marquee {
    layer: Rgba,
    x: i32,
    y: i32,
    /// From the start of the first copy to the start of the second.
    span: i32,
    /// Fading edges: right only (at rest), and both.
    masks: [Mask; 2],
}

impl Widget {
    pub(super) fn mini_strip_rows(&self) -> (f64, f64) {
        (BAR_Y - 4.0, BAR_Y + 4.0)
    }

    pub(super) fn mini_base(&mut self, view: &View, size: (usize, usize)) -> (Rgba, Vec<HitBox>) {
        let mut c = Canvas { img: Rgba::new(size.0, size.1, [0; 4]), hits: Vec::new() };
        let card = self.rect(0.0, 0.0, W, MINI_H, MINI_H / 2.0);
        self.card(&mut c.img, card);
        self.mini_cover(&mut c, view);

        let (next, play, prev) = (W - 34.0, W - 84.0, W - 134.0);
        for (hit, x, icon) in [(Hit::Prev, prev, icon::PREV), (Hit::Next, next, icon::NEXT)] {
            if view.hover == Some(hit) {
                self.painter.rr(&mut c.img, self.circle(x, CY, 20.0), self.pal["on_surface"], 26);
            }
            self.icon(&mut c.img, x, CY, icon, 17, self.pal["on_surface_variant"]);
            c.hit(hit, x - 20.0, CY - 20.0, x + 20.0, CY + 20.0);
        }
        self.mini_play(&mut c, view, play);
        self.mini_texts(&mut c, view, prev - 24.0);
        (c.img, c.hits)
    }

    fn mini_cover(&mut self, c: &mut Canvas, view: &View) {
        let at = 12.0;
        let (middle, frame) = (at + ART / 2.0, self.rect(at, at, at + ART, at + ART, 16.0));
        if let Some(art) = &self.art {
            let corner = py_round(self.x(at)) as i32;
            c.img.composite(art, corner, corner);
        } else {
            self.painter.rr(&mut c.img, frame, self.pal["surface_highest"], 255);
            self.icon(&mut c.img, middle, middle, icon::MUSIC, 22, self.pal["on_surface_variant"]);
        }
        if let Some(v) = view.volume {
            self.painter.rr(&mut c.img, frame, BLACK, 150);
            let (x, y) = (self.x(middle), self.x(middle - 3.0));
            self.fonts.button.draw(&mut c.img, x, y, &fmt_percent(v, self.look.lang), opaque(WHITE), Anchor::MM);
            self.volume_bar(&mut c.img, v, at + 8.0, ART - 16.0, at + ART - 9.0);
        } else if view.hover == Some(Hit::Art) {
            self.painter.rr(&mut c.img, frame, BLACK, 110);
            let live = matches!(view.track, Track::Live(_));
            self.icon(&mut c.img, middle, middle, if live { icon::INFO } else { icon::OPEN }, 18, WHITE);
        }
        c.hit(Hit::Art, at, at, at + ART, at + ART);
    }

    fn mini_play(&mut self, c: &mut Canvas, view: &View, x: f64) {
        let (x0, y0, x1, y1) = (x - 26.0, CY - 22.0, x + 26.0, CY + 22.0);
        let shape = self.rect(x0, y0, x1, y1, (view.play_r * 0.8).min(22.0));
        let hover = view.hover == Some(Hit::Play);
        let icon = if view.playing { icon::PAUSE } else { icon::PLAY };
        let on = if self.look.ui == Ui::Neu {
            let on = self.pal["on_surface"];
            let color = mix(self.pal["secondary_container"], on, if hover { 0.06 } else { 0.0 });
            self.painter.neu_btn(&mut c.img, shape, color, false);
            on
        } else {
            let on = self.pal["on_primary"];
            let color = mix(self.pal["primary"], on, if hover { 0.10 } else { 0.0 });
            self.painter.rr(&mut c.img, shape, color, 255);
            on
        };
        self.icon(&mut c.img, x, CY, icon, 19, on);
        c.hit(Hit::Play, x0, y0, x1, y1);
    }

    /// Title and artist, up to x = `end`.
    fn mini_texts(&mut self, c: &mut Canvas, view: &View, end: f64) {
        let t = |key: &str| t_in(self.look.lang, key, &[]);
        let left = 12.0 + ART + 12.0;
        let width = self.x(end - left);
        let (mut title, mut sub) = match view.track {
            Track::Live(s) | Track::Offline(s) => (s.title.to_string(), s.artist.to_string()),
            Track::None => (t("waiting_title"), t("mini_waiting_sub")),
        };
        if title.is_empty() {
            title = t("unknown");
        }
        let mut color = self.pal["on_surface_variant"];
        let offline = t("mini_offline");
        if matches!(view.track, Track::Offline(_)) {
            (sub, color) = (offline, self.pal["primary"]);
            c.hit(Hit::Open, left, CY + 2.0, left + width / self.look.scale, CY + 20.0);
        } else if let Some(min) = view.sleep_min {
            let moon = match min {
                0 => "☾ · ".into(),
                _ => t_in(self.look.lang, "sleep_sub", &[("m", &min.to_string())]),
            };
            sub = moon + &sub;
        }

        let (x, y) = (self.x(left), self.x(CY - 9.0));
        let length = self.fonts.mini_title.length(&title);
        let ink = opaque(self.pal["on_surface"]);
        if length > width {
            self.marquee = Some(self.make_marquee(&title, x, y, width, length, ink));
        } else {
            self.marquee = None;
            self.fonts.mini_title.draw(&mut c.img, x, y, &title, ink, Anchor::LM);
        }
        let sub = fit_text(&sub, &mut self.fonts.album, width);
        self.fonts.album.draw(&mut c.img, x, self.x(CY + 11.0), &sub, opaque(color), Anchor::LM);
    }

    fn make_marquee(&mut self, title: &str, x: f64, y: f64, width: f64, length: f64, ink: [u8; 4]) -> Marquee {
        let whole = |v: f64| py_round(v) as i32;
        let (h, w) = (whole(self.x(26.0)), whole(width));
        let span = whole(length) + whole(self.x(GAP));
        let mut layer = Rgba::new((span * 2 + 2) as usize, h as usize, [0; 4]);
        for start in [0, span] {
            let middle = h as f64 / 2.0;
            self.fonts.mini_title.draw(&mut layer, start as f64, middle, title, ink, Anchor::LM);
        }
        let fade = whole(self.x(12.0)).max(1);
        let ramp = |i: i32| if i < fade { py_round(255.0 * i as f64 / fade as f64) as u8 } else { 255 };
        let mask = |left: bool| {
            let row: Vec<u8> = (0..w).map(|i| ramp(w - 1 - i).min(if left { ramp(i) } else { 255 })).collect();
            Image { w: w as usize, h: h as usize, data: row.repeat(h as usize) }
        };
        let masks = [mask(false), mask(true)];
        Marquee { layer, x: whole(x), y: whole(y - h as f64 / 2.0), span, masks }
    }

    /// How far the title has moved this many seconds after it appeared; None if it fits.
    pub fn marquee_offset(&self, seconds: f64) -> Option<i32> {
        let m = self.marquee.as_ref()?;
        let speed = SPEED * self.look.scale;
        let t = seconds.rem_euclid(PAUSE + m.span as f64 / speed);
        Some(if t < PAUSE { 0 } else { py_round((t - PAUSE) * speed) as i32 % m.span })
    }

    /// Seconds until the title is a pixel further.
    pub fn marquee_wait(&self, seconds: f64) -> Option<f64> {
        let m = self.marquee.as_ref()?;
        let speed = SPEED * self.look.scale;
        let t = seconds.rem_euclid(PAUSE + m.span as f64 / speed);
        let moved = py_round((t - PAUSE).max(0.0) * speed);
        Some(PAUSE + (moved + 0.5) / speed - t)
    }

    /// The title moved by `offset`, on the background of the base, and its place in the picture.
    pub fn marquee(&self, base: &Rgba, offset: i32) -> Option<(Rgba, i32, i32)> {
        let m = self.marquee.as_ref()?;
        let mask = &m.masks[(offset != 0) as usize];
        let (w, h) = (mask.w as i32, mask.h as i32);
        let mut text = m.layer.crop(offset, 0, offset + w, h);
        let mut alpha = Mask::new(mask.w, mask.h, [0]);
        alpha.paste_masked(&text.alpha(), mask, 0, 0);
        text.set_alpha(&alpha);
        let mut part = base.crop(m.x, m.y, m.x + w, m.y + h);
        part.composite(&text, 0, 0);
        Some((part, m.x, m.y))
    }

    /// The thin progress line.
    pub(super) fn mini_line(&mut self, img: &mut Rgba, top: i32, frac: f64) {
        let cy = self.x(BAR_Y) - top as f64;
        let (x0, x1, half) = (self.x(44.0), self.x(W - 44.0), self.x(1.5));
        let mut line = |to: f64, color| {
            self.painter.rr(img, Shape::rect(x0, cy - half, to, cy + half, half), color, 255);
        };
        line(x1, self.pal["surface_highest"]);
        if frac > 0.0 {
            line(x0 + (x1 - x0) * frac, self.pal["primary"]);
        }
    }
}
