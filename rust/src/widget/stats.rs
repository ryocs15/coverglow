//! The Stats tab in the list card.

use super::list::{BODY, SMALL, TINY, TITLE};
use super::normal::Canvas;
use super::*;
use crate::draw::text::{Anchor, fit_text};
use crate::fmt::fmt_dur;
use crate::lang::t_in;
use crate::palette::{mix, readable};
use crate::summary::{Period, Summary};

pub(super) const HEIGHT: f64 = 286.0;
/// Numbers in the boxes.
const NUMBER: Pick = |f| &mut f.mini_title;
const STATUS: Pick = |f| &mut f.status;

const SEARCH: char = '\u{E721}';

/// The list at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Top {
    Artists,
    Tracks,
    Hours,
}

impl Top {
    pub const ALL: [Top; 3] = [Top::Artists, Top::Tracks, Top::Hours];

    /// As in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Top::Artists => "artists",
            Top::Tracks => "tracks",
            Top::Hours => "hours",
        }
    }

    pub fn from_config(name: &str) -> Top {
        Top::ALL.into_iter().find(|t| t.name() == name).unwrap_or(Top::Hours)
    }
}

pub struct StatsView {
    pub sum: Summary,
    pub period: Period,
    pub top: Top,
    /// The most played song on this day last year; shown with the last 7 days.
    pub last_year: Option<String>,
    /// When each of the top artists was first heard.
    pub since: Vec<String>,
}

impl Widget {
    pub(super) fn stats(&mut self, c: &mut Canvas, st: &StatsView, top: f64, hover: Option<Hit>) {
        self.periods(c, st, top + 12.0, hover);
        self.tiles(c, st, top + 34.0, hover);
        self.chart(c, st, (top + 100.0, top + 146.0), hover);
        self.top_list(c, st, top + 182.0, hover);
    }

    /// The accent colour, readable as small text on the card.
    fn accent_text(&self) -> Color {
        readable(self.pal["primary"], self.pal["surface"], self.pal["on_surface"], 4.5)
    }

    /// Text on a pill that is filled if chosen; returns the colour of its text.
    fn choice(&mut self, img: &mut Rgba, pill: Shape, chosen: bool, hover: bool) -> Color {
        if chosen {
            self.painter.rr(img, pill, self.pal["secondary_container"], 255);
            return self.pal["on_secondary_container"];
        }
        if hover {
            self.painter.rr(img, pill, self.pal["on_surface"], 22);
        }
        self.pal["on_surface_variant"]
    }

    fn periods(&mut self, c: &mut Canvas, st: &StatsView, y: f64, hover: Option<Hit>) {
        let mut x = 16.0;
        for p in [Period::Week, Period::Month, Period::TwelveMonths, Period::All] {
            let label = t_in(self.look.lang, &format!("sp_{}", p.to_config()), &[]);
            let w = self.fonts.album.length(&label) / self.look.scale + 20.0;
            let (hit, pill) = (Hit::Period(p), self.rect(x, y - 13.0, x + w, y + 13.0, 13.0));
            let color = self.choice(&mut c.img, pill, p == st.period, hover == Some(hit));
            self.text(&mut c.img, SMALL, (x + w / 2.0, y), &label, color, Anchor::MM);
            c.hit(hit, x, y - 14.0, x + w, y + 14.0);
            x += w + 4.0;
        }
        let Some(title) = &st.sum.title else {
            if hover == Some(Hit::SearchHistory) {
                self.painter.rr(&mut c.img, self.circle(W - 30.0, y, 14.0), self.pal["on_surface"], 22);
            }
            c.hit(Hit::SearchHistory, W - 45.0, y - 15.0, W - 15.0, y + 15.0);
            return self.icon(&mut c.img, W - 30.0, y, SEARCH, 13, self.pal["on_surface_variant"]);
        };
        // an opened year or month: a click goes one level up
        let label = format!("← {title}");
        let w = self.fonts.album.length(&label) / self.look.scale + 22.0;
        let x = (x + 4.0).max(W - 16.0 - w);
        let on = self.pal["on_primary"];
        let color = mix(self.pal["primary"], on, if hover == Some(Hit::PeriodUp) { 0.12 } else { 0.0 });
        self.painter.rr(&mut c.img, self.rect(x, y - 13.0, x + w, y + 13.0, 13.0), color, 255);
        self.text(&mut c.img, SMALL, (x + w / 2.0, y), &label, on, Anchor::MM);
        c.hit(Hit::PeriodUp, x, y - 14.0, x + w, y + 14.0);
    }

    fn tiles(&mut self, c: &mut Canvas, st: &StatsView, y: f64, hover: Option<Hit>) {
        let gap = 8.0;
        let w = (W - 32.0 - 2.0 * gap) / 3.0;
        for (i, (value, label)) in st.sum.tiles.iter().enumerate() {
            let x = 16.0 + i as f64 * (w + gap);
            let box_ = self.rect(x, y, x + w, y + 52.0, 16.0);
            // the third one: on this day last year, or the summary of an opened year
            let special = match (i, st.period, &st.last_year) {
                (2, Period::Week, Some(title)) => Some((title.clone(), t_in(self.look.lang, "ly_short", &[]))),
                (2, Period::Year(year), _) => {
                    let title = t_in(self.look.lang, "wr_title", &[("y", &year.to_string())]);
                    Some((t_in(self.look.lang, "wrap_btn", &[]), title))
                }
                _ => None,
            };
            if let Some((value, label)) = special {
                let on = self.pal["on_primary_container"];
                let hit = if st.period == Period::Week { Hit::LastYear } else { Hit::Recap };
                let color = mix(self.pal["primary_container"], on, if hover == Some(hit) { 0.12 } else { 0.0 });
                self.painter.rr(&mut c.img, box_, color, 255);
                self.tile_text(&mut c.img, (x, y, w), (&value, on), (&label, on));
                c.hit(hit, x, y, x + w, y + 52.0);
                continue;
            }
            if self.look.background == Background::Solid {
                self.painter.rr(&mut c.img, box_, self.pal["surface_high"], 255);
            } else {
                self.painter.rr(&mut c.img, box_, self.pal["on_surface"], 22);
            }
            let color = if i == 0 { self.accent_text() } else { self.pal["on_surface"] };
            let soft = self.pal["on_surface_variant"];
            self.tile_text(&mut c.img, (x, y, w), (value, color), (label, soft));
        }
    }

    fn tile_text(&mut self, img: &mut Rgba, (x, y, w): (f64, f64, f64), value: (&str, Color), label: (&str, Color)) {
        let width = self.x(w - 20.0);
        for (font, dy, (text, color)) in [(NUMBER, 19.0, value), (SMALL, 37.0, label)] {
            let text = fit_text(text, font(&mut self.fonts), width);
            self.text(img, font, (x + 12.0, y + dy), &text, color, Anchor::LM);
        }
    }

    fn chart(&mut self, c: &mut Canvas, st: &StatsView, (y0, y1): (f64, f64), hover: Option<Hit>) {
        let bars = &st.sum.bars;
        let place = (W - 32.0) / bars.len().max(1) as f64;
        let w = (place * 0.62).min(22.0);
        let r = (w / 2.0).min(8.0);
        let most = bars.iter().fold(1.0, |m: f64, b| m.max(b.seconds));
        for (i, bar) in bars.iter().enumerate() {
            let x = 16.0 + place * (i as f64 + 0.5);
            let hit = Hit::Bar(i);
            let over = bar.opens.is_some() && hover == Some(hit);
            let on = self.pal["on_surface"];
            if over {
                let frame = self.rect(x - place / 2.0 + 1.0, y0 - 6.0, x + place / 2.0 - 1.0, y1 + 22.0, 10.0);
                self.painter.rr(&mut c.img, frame, on, 20);
            }
            self.painter.rr(&mut c.img, self.rect(x - w / 2.0, y0, x + w / 2.0, y1, r), on, 16);
            if bar.seconds > 0.0 {
                let high = w.max((y1 - y0) * bar.seconds / most);
                let alpha = if bar.now || over { 255 } else { 130 };
                let shape = self.rect(x - w / 2.0, y1 - high, x + w / 2.0, y1, r);
                self.painter.rr(&mut c.img, shape, self.pal["primary"], alpha);
            }
            let color = if bar.now || over { self.accent_text() } else { self.pal["on_surface_variant"] };
            self.text(&mut c.img, SMALL, (x, y1 + 13.0), &bar.label, color, Anchor::MM);
            if bar.opens.is_some() {
                c.hit(hit, x - place / 2.0, y0 - 6.0, x + place / 2.0, y1 + 22.0);
            }
        }
    }

    fn top_list(&mut self, c: &mut Canvas, st: &StatsView, y: f64, hover: Option<Hit>) {
        let lang = self.look.lang;
        let title = match st.top {
            Top::Artists => "st_top_a",
            Top::Tracks => "st_top_t",
            Top::Hours => "st_hours",
        };
        self.text(&mut c.img, STATUS, (20.0, y), &t_in(lang, title, &[]), self.accent_text(), Anchor::LM);
        let mut x = W - 16.0;
        for top in Top::ALL.into_iter().rev() {
            let label = t_in(lang, &format!("sl_{}", top.name()), &[]);
            let w = self.fonts.album.length(&label) / self.look.scale + 16.0;
            x -= w;
            let (hit, pill) = (Hit::Top(top), self.rect(x, y - 11.0, x + w, y + 11.0, 11.0));
            let color = self.choice(&mut c.img, pill, top == st.top, hover == Some(hit));
            self.text(&mut c.img, SMALL, (x + w / 2.0, y), &label, color, Anchor::MM);
            c.hit(hit, x, y - 12.0, x + w, y + 12.0);
            x -= 4.0;
        }
        let since = |i: usize| st.since.get(i).map_or("", |s| s);
        let rows: Vec<(&str, &str, f64)> = match st.top {
            Top::Hours => return self.heat_map(&mut c.img, y + 14.0, &st.sum.grid),
            Top::Artists => st.sum.top_artists.iter().enumerate().map(|(i, (a, sec))| (&**a, since(i), *sec)).collect(),
            Top::Tracks => st.sum.top_tracks.iter().map(|(t, a, sec)| (&**t, &**a, *sec)).collect(),
        };
        if rows.is_empty() {
            let (text, soft) = (t_in(lang, "st_empty", &[]), self.pal["on_surface_variant"]);
            return self.text(&mut c.img, BODY, (20.0, y + 30.0), &text, soft, Anchor::LM);
        }
        let most = if rows[0].2 == 0.0 { 1.0 } else { rows[0].2 };
        for (i, row) in rows.into_iter().enumerate() {
            let y = y + 24.0 + i as f64 * 26.0;
            if hover == Some(Hit::TopRow(i)) {
                let frame = self.rect(10.0, y - 11.0, W - 10.0, y + 19.0, 10.0);
                self.painter.rr(&mut c.img, frame, self.pal["on_surface"], 18);
            }
            self.top_row(&mut c.img, row, y, most);
            c.hit(Hit::TopRow(i), 10.0, y - 11.0, W - 10.0, y + 19.0);
        }
    }

    /// Name, something about it, the time, and a line as long as its share of the first one.
    fn top_row(&mut self, img: &mut Rgba, (name, about, sec): (&str, &str, f64), y: f64, most: f64) {
        let (on, soft) = (self.pal["on_surface"], self.pal["on_surface_variant"]);
        let time = fmt_dur(sec, self.look.lang);
        let room = self.x(W - 40.0) - self.fonts.album.length(&time) - self.x(12.0);
        let name = fit_text(name, &mut self.fonts.artist, room);
        self.text(img, TITLE, (20.0, y), &name, on, Anchor::LM);
        let rest = room - self.fonts.artist.length(&name);
        if !about.is_empty() && rest > self.x(40.0) {
            let about = fit_text(&format!(" · {about}"), &mut self.fonts.album, rest);
            let (x, y) = (self.x(20.0) + room - rest, self.x(y + 1.0));
            self.fonts.album.draw(img, x, y, &about, super::normal::opaque(soft), Anchor::LM);
        }
        self.text(img, SMALL, (W - 20.0, y), &time, soft, Anchor::RM);
        self.painter.rr(img, self.rect(20.0, y + 13.0, W - 20.0, y + 16.0, 1.5), on, 16);
        let line = self.rect(20.0, y + 13.0, 20.0 + (W - 40.0) * sec / most, y + 16.0, 1.5);
        self.painter.rr(img, line, self.pal["primary"], 200);
    }

    /// Weekdays (7 rows) by hours (24 columns).
    fn heat_map(&mut self, img: &mut Rgba, top: f64, grid: &[f64]) {
        let (soft, days) = (self.pal["on_surface_variant"], t_in(self.look.lang, "days", &[]));
        let most = match grid.iter().fold(0.0, |m: f64, v| m.max(*v)) {
            0.0 => 1.0,
            most => most,
        };
        let (left, high) = (42.0, 8.6);
        let wide = (W - 18.0 - left) / 24.0;
        for (row, (hours, day)) in grid.chunks(24).zip(days.split_whitespace()).enumerate() {
            let y = top + row as f64 * high;
            if row % 2 == 0 {
                self.text(img, TINY, (20.0, y + high / 2.0), day, soft, Anchor::LM);
            }
            for (hour, sec) in hours.iter().enumerate() {
                let x = left + hour as f64 * wide;
                let cell = self.rect(x + 0.8, y + 0.8, x + wide - 0.8, y + high - 0.8, 2.0);
                let (color, alpha) = if *sec <= 0.0 {
                    ("on_surface", 12)
                } else {
                    ("primary", 40 + py_round(215.0 * (sec / most).powf(0.65)) as u8)
                };
                self.painter.rr(img, cell, self.pal[color], alpha);
            }
        }
        for hour in [0, 6, 12, 18, 23] {
            let at = (left + (hour as f64 + 0.5) * wide, top + 7.0 * high + 8.0);
            self.text(img, TINY, at, &format!("{hour:02}"), soft, Anchor::MM);
        }
    }
}
