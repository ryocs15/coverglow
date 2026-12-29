//! The lyrics in the list card.

use super::list::{BODY, BUTTON, SMALL, TINY, TITLE};
use super::normal::Canvas;
use super::*;
use crate::draw::text::{Anchor, fit_text};
use crate::lang::t_in;
use crate::lyrics::Line;
use std::sync::Arc;

const LINE_H: f64 = 27.0;
const NOW: Pick = |f| &mut f.mini_title;

pub struct LyricsView {
    /// Shown instead of the lines.
    pub message: Option<String>,
    /// When a line begins (s) and its text.
    pub lines: Arc<Vec<Line>>,
    /// The lines have times.
    pub synced: bool,
    /// The line being sung.
    pub current: Option<usize>,
    /// Seconds the lines come later.
    pub offset: f64,
}

impl Widget {
    pub(super) fn lyrics(&mut self, c: &mut Canvas, l: &LyricsView, (top, height): (f64, f64), hover: Option<Hit>) {
        let lang = self.look.lang;
        let t = |key: &str| t_in(lang, key, &[]);
        let outline = self.pal["outline"];
        if l.message.is_some() || l.lines.is_empty() {
            let text = l.message.clone().unwrap_or_else(|| t("ly_none"));
            let at = (W / 2.0, top + height / 2.0 - 6.0);
            return self.text(&mut c.img, BODY, at, &text, self.pal["on_surface_variant"], Anchor::MM);
        }
        let timing = if l.synced { 22.0 } else { 0.0 }; // the row with the buttons
        let shown = (((height - 8.0 - timing) / LINE_H) as usize).max(3);
        let first = l.current.map_or(0, |i| i.saturating_sub(1).min(l.lines.len().saturating_sub(shown)));
        for (row, (i, (time, text))) in l.lines.iter().enumerate().skip(first).take(shown).enumerate() {
            let y = top + 4.0 + row as f64 * LINE_H + LINE_H / 2.0;
            let hit = Hit::Line(i);
            if time.is_some() && hover == Some(hit) {
                let frame = self.rect(10.0, y - LINE_H / 2.0 + 1.0, W - 10.0, y + LINE_H / 2.0 - 1.0, 10.0);
                self.painter.rr(&mut c.img, frame, self.pal["on_surface"], 18);
            }
            let (font, color) = match l.current {
                Some(now) if i == now => (NOW, "primary"),
                Some(now) if i < now => (TITLE, "outline"),
                _ if l.synced => (TITLE, "on_surface_variant"),
                _ => (TITLE, "on_surface"),
            };
            let text = if text.is_empty() { "♪" } else { text };
            let width = self.x(W - 44.0);
            let text = fit_text(text, font(&mut self.fonts), width);
            self.text(&mut c.img, font, (22.0, y), &text, self.pal[color], Anchor::LM);
            if time.is_some() {
                c.hit(hit, 10.0, y - LINE_H / 2.0, W - 10.0, y + LINE_H / 2.0);
            }
        }
        if !l.synced {
            let text = t("ly_plain");
            return self.text(&mut c.img, TINY, (W - 22.0, top + height - 10.0), &text, outline, Anchor::RM);
        }
        self.timing(c, l.offset, top + height - 14.0, hover);
    }

    /// Buttons that move the lines earlier or later.
    fn timing(&mut self, c: &mut Canvas, offset: f64, y: f64, hover: Option<Hit>) {
        let lang = self.look.lang;
        let mut value = if offset == 0.0 { "0".into() } else { format!("{offset:+}") };
        if lang == Lang::Tr {
            value = value.replace('.', ",");
        }
        let value = format!("{value} {}", t_in(lang, "sec", &[]));
        for (hit, x, half, text, font) in [
            (Hit::Earlier, W - 112.0, 14.0, "−", BUTTON),
            (Hit::InTime, W - 70.0, 26.0, &value, SMALL),
            (Hit::Later, W - 28.0, 14.0, "+", BUTTON),
        ] {
            if hover == Some(hit) {
                let frame = self.rect(x - half, y - 11.0, x + half, y + 11.0, 11.0);
                self.painter.rr(&mut c.img, frame, self.pal["on_surface"], 22);
            }
            self.text(&mut c.img, font, (x, y), text, self.pal["on_surface_variant"], Anchor::MM);
            c.hit(hit, x - half, y - 12.0, x + half, y + 12.0);
        }
        let text = t_in(lang, "ly_time", &[]);
        self.text(&mut c.img, TINY, (W - 134.0, y), &text, self.pal["outline"], Anchor::RM);
    }
}
