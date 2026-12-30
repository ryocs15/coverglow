//! Pictures of the little window for a new song and for short messages, in the widget's fonts and size.

use super::card::Card;
use super::normal::opaque;
use super::*;
use crate::draw::text::{Anchor, fit_text};
use crate::fmt::fmt_percent;
use crate::lang::t_in;
use crate::palette::readable;

/// Track toast.
pub const TOAST: (f64, f64) = (340.0, 88.0);
/// From here to its right end it is a skip button.
pub const TOAST_NEXT: f64 = TOAST.0 - 56.0;
pub const MESSAGE: (f64, f64) = (300.0, 60.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastLabel {
    Playing,
    Paused,
    /// The song that comes after this one.
    Next,
}

/// The buttons that show while the mouse is on a song's toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToastButtons {
    /// Is the song a liked one? None: no heart.
    pub like: Option<bool>,
    pub hover: Option<Hit>,
}

pub struct SongToast<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub label: ToastLabel,
    pub plays: Option<u64>,
    /// The cover for `ToastLabel::Next`; the others show the widget's.
    pub next_cover: Option<&'a Rgb>,
    pub buttons: Option<ToastButtons>,
}

/// Where the buttons of a song's toast are, in logical pixels.
pub fn toast_buttons(like: bool) -> Vec<HitBox> {
    let hits = [Hit::Like, Hit::Prev, Hit::Play];
    let shown = &hits[usize::from(!like)..];
    let small = shown.iter().zip([100.0, 136.0, 172.0]).map(|(hit, x)| HitBox { hit: *hit, x0: x - 14.0, y0: 50.0, x1: x + 14.0, y1: 78.0 });
    small.chain([HitBox { hit: Hit::Next, x0: TOAST_NEXT, y0: 0.0, x1: TOAST.0, y1: TOAST.1 }]).collect()
}

/// A short message: volume, shortcuts, "copied", the alarm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub icon: char,
    pub text: String,
    /// 0..1: a bar below the text.
    pub value: Option<f64>,
    /// A second, larger line.
    pub sub: Option<String>,
}

impl Widget {
    /// Draw with the colours the widget is changing to.
    fn in_final_colors(&mut self, size: (usize, usize), draw: impl FnOnce(&mut Self, &mut Rgba)) -> Rgba {
        let target = scheme(&self.look, self.seed);
        let current = std::mem::replace(&mut self.pal, target);
        Card { look: &self.look, pal: &self.pal, behind: self.glass.as_ref() }.prepare(&mut self.painter);
        let mut img = Rgba::new(size.0, size.1, [0; 4]);
        draw(self, &mut img);
        self.pal = current;
        img
    }

    /// Card of w x h with a thin edge.
    fn small_card(&mut self, img: &mut Rgba, (w, h): (f64, f64), r: f64) {
        let outer = self.rect(0.0, 0.0, w, h, r);
        self.painter.rr(img, outer, self.pal["surface_highest"], 255);
        let inner = self.rect(1.0, 1.0, w - 1.0, h - 1.0, r - 1.0);
        self.painter.rr(img, inner, self.pal["surface_high"], 255);
    }

    pub fn track_toast(&mut self, t: &SongToast, size: (usize, usize)) -> Rgba {
        self.in_final_colors(size, |w, img| {
            let (wide, high) = TOAST;
            w.small_card(img, TOAST, 24.0);
            let cover = if t.label == ToastLabel::Next { t.next_cover } else { w.cover.as_ref() };
            if let Some(cover) = cover {
                let art = w.painter.rounded_image(cover, py_round(w.x(64.0)) as usize, w.x(16.0));
                let at = py_round(w.x(12.0)) as i32;
                img.composite(&art, at, at);
            } else {
                w.painter.rr(img, w.rect(12.0, 12.0, 76.0, 76.0, 16.0), w.pal["surface_highest"], 255);
                w.icon(img, 44.0, 44.0, icon::MUSIC, 26, w.pal["on_surface_variant"]);
            }
            if t.buttons.is_some_and(|b| b.hover == Some(Hit::Next)) {
                w.painter.rr(img, w.circle(wide - 30.0, high / 2.0, 18.0), w.pal["on_surface"], 26);
            }
            w.icon(img, wide - 30.0, high / 2.0, icon::NEXT, 17, w.pal["on_surface_variant"]);
            let accent = readable(w.pal["primary"], w.pal["surface_high"], w.pal["on_surface"], 4.5);
            let (x, room) = (w.x(88.0), w.x(wide - 88.0 - 48.0));
            let (on, var) = (opaque(w.pal["on_surface"]), opaque(w.pal["on_surface_variant"]));
            let status = t_in(w.look.lang, match t.label {
                ToastLabel::Playing => "playing",
                ToastLabel::Paused => "paused",
                ToastLabel::Next => "up_next",
            }, &[]);
            w.fonts.status.draw(img, x, w.x(24.0), &status, opaque(accent), Anchor::LM);
            let unknown = t_in(w.look.lang, "unknown", &[]);
            let title = fit_text(if t.title.is_empty() { &unknown } else { t.title }, &mut w.fonts.mini_title, room);
            w.fonts.mini_title.draw(img, x, w.x(45.0), &title, on, Anchor::LM);
            if let Some(b) = t.buttons {
                return w.toast_buttons_row(img, b, t.label == ToastLabel::Playing);
            }
            // the artist is cut first, so the count can always be read
            let count = t.plays.filter(|n| *n > 1).map(|n| t_in(w.look.lang, "t_plays", &[("n", &n.to_string())]));
            let count = count.map_or(String::new(), |c| if t.artist.is_empty() { c } else { format!(" · {c}") });
            let left = room - w.fonts.album.length(&count);
            let artist = fit_text(t.artist, &mut w.fonts.album, left);
            w.fonts.album.draw(img, x, w.x(65.0), &artist, var, Anchor::LM);
            // on its own: in one text with a Hebrew artist it would be turned around
            let after = x + w.fonts.album.length(&artist);
            w.fonts.album.draw(img, after, w.x(65.0), &count, var, Anchor::LM);
        })
    }

    /// Heart, previous and play in the place of the artist.
    fn toast_buttons_row(&mut self, img: &mut Rgba, b: ToastButtons, playing: bool) {
        let [accent, dim] = ["primary", "on_surface_variant"].map(|c| self.pal[c]);
        let accent = readable(accent, self.pal["surface_high"], self.pal["on_surface"], 4.5);
        for HitBox { hit, x0, y0, x1, y1 } in toast_buttons(b.like.is_some()) {
            let (sign, color) = match hit {
                Hit::Like if b.like == Some(true) => (icon::HEART_FULL, accent),
                Hit::Like => (icon::HEART, dim),
                Hit::Prev => (icon::PREV, dim),
                Hit::Play => (if playing { icon::PAUSE } else { icon::PLAY }, dim),
                _ => continue, // skip is always there
            };
            let (x, y) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            if b.hover == Some(hit) {
                self.painter.rr(img, self.circle(x, y, 14.0), self.pal["on_surface"], 26);
            }
            self.icon(img, x, y, sign, 15, color);
        }
    }

    pub fn message_toast(&mut self, m: &Message, size: (usize, usize)) -> Rgba {
        self.in_final_colors(size, |w, img| {
            let (wide, _) = MESSAGE;
            w.small_card(img, MESSAGE, 30.0);
            w.painter.rr(img, w.circle(30.0, 30.0, 20.0), w.pal["primary"], 255);
            w.icon(img, 30.0, 30.0, m.icon, 17, w.pal["on_primary"]);
            let accent = readable(w.pal["primary"], w.pal["surface_high"], w.pal["on_surface"], 4.5);
            let (x, room, on) = (w.x(64.0), w.x(wide - 80.0), opaque(w.pal["on_surface"]));
            if let Some(sub) = &m.sub {
                let text = fit_text(&m.text, &mut w.fonts.status, room);
                w.fonts.status.draw(img, x, w.x(21.0), &text, opaque(accent), Anchor::LM);
                let sub = fit_text(sub, &mut w.fonts.mini_title, room);
                w.fonts.mini_title.draw(img, x, w.x(40.0), &sub, on, Anchor::LM);
            } else if let Some(v) = m.value {
                w.fonts.button.draw(img, x, w.x(22.0), &m.text, on, Anchor::LM);
                let percent = fmt_percent(py_round(v * 100.0), w.look.lang);
                let right = w.x(wide - 20.0);
                w.fonts.button.draw(img, right, w.x(22.0), &percent, opaque(accent), Anchor::RM);
                w.painter.rr(img, w.rect(64.0, 36.0, wide - 20.0, 41.0, 2.5), w.pal["on_surface"], 30);
                if v > 0.0 {
                    let bar = w.rect(64.0, 36.0, 64.0 + (wide - 84.0) * v, 41.0, 2.5);
                    w.painter.rr(img, bar, w.pal["primary"], 255);
                }
            } else {
                let text = fit_text(&m.text, &mut w.fonts.mini_title, room);
                w.fonts.mini_title.draw(img, x, w.x(30.0), &text, on, Anchor::LM);
            }
        })
    }
}
