//! Search for songs and artists in the user's whole listening history.

use super::sheet::{PAD, ROOM, Sheet, SheetEvent, Stop};
use super::{Area, ButtonKind, Deed, Dialog, Field, Kit, Outcome, inside};
use crate::draw::image::Rgba;
use crate::draw::painter::Shape;
use crate::draw::text::{Anchor, fit_text};
use crate::fmt::{fmt_dur, fmt_int};
use crate::index::{Found, Index, Totals};
use crate::lang::{Lang, t_in};
use crate::num::py_round;
use crate::palette::{Palette, Rgb as Color};
use crate::widget::Look;
use crate::win::window::{Event, Key};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Open,
    Close,
}

const FIELD: f64 = 740.0;
/// Its rows stand this much further in than its heading.
const INDENT: f64 = 14.0;
/// Rows in view, and the fewest on a low screen.
const ROWS: usize = 14;
const FEWEST: usize = 3;
/// The first column takes what the window has left.
const COLUMNS: [f64; 6] = [330.0, 90.0, 64.0, 50.0, 112.0, 112.0];
const BAR: f64 = 14.0;
const CHART: (f64, f64) = (200.0, 58.0);
/// Seconds after the last letter until the search.
const PAUSE: f64 = 0.22;
/// After this many seconds the index is made anew: the listening goes on.
const FRESH: f64 = 300.0;

struct Row {
    is_artist: bool,
    /// The columns.
    cells: [String; 6],
    /// Over its numbers.
    name: String,
    /// What to search for in Spotify.
    query: String,
    totals: Totals,
}

/// The found rows, and which of them are in view.
#[derive(Default)]
struct Table {
    rows: Vec<Row>,
    /// How many are in view.
    shown: usize,
    top: usize,
    chosen: Option<usize>,
    area: Area,
    row_h: i32,
    bar: Area,
    /// The bar is held, this far below its top.
    held: Option<i32>,
}

impl Table {
    fn last_top(&self) -> usize {
        self.rows.len().saturating_sub(self.shown)
    }

    fn scroll(&mut self, by: isize) {
        self.top = self.top.saturating_add_signed(by).min(self.last_top());
    }

    fn choose(&mut self, i: usize) {
        self.chosen = Some(i);
        self.top = self.top.clamp((i + 1).saturating_sub(self.shown), i);
    }

    fn step(&mut self, by: isize) {
        let now = self.chosen.unwrap_or(0).saturating_add_signed(by);
        if !self.rows.is_empty() {
            self.choose(now.min(self.rows.len() - 1));
        }
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        let row = self.top + ((y - self.area[1]) / self.row_h.max(1)) as usize;
        (inside(self.area, x, y) && row < self.rows.len()).then_some(row)
    }

    /// Top and height of the scrollbar's movable part; None: everything is in view.
    fn thumb(&self) -> Option<(i32, i32)> {
        let last = self.last_top();
        if last == 0 {
            return None;
        }
        let [_, y0, _, y1] = self.bar;
        let high = ((y1 - y0) * self.shown as i32 / self.rows.len() as i32).max(24);
        Some((y0 + (y1 - y0 - high) * self.top as i32 / last as i32, high))
    }

    fn drag(&mut self, y: i32) {
        if let (Some(grip), Some((_, high))) = (self.held, self.thumb()) {
            let way = (self.bar[3] - self.bar[1] - high).max(1) as f64;
            let part = ((y - grip - self.bar[1]) as f64 / way).clamp(0.0, 1.0);
            self.top = (part * self.last_top() as f64).round() as usize;
        }
    }
}

pub struct HistoryDialog {
    kit: Kit,
    sheet: Sheet<Spot>,
    table: Table,
    lang: Lang,
    index: Index,
    index_at: f64,
    query: String,
    status: String,
    field_at: (i32, i32),
    /// Where the chart stands.
    chart: (i32, i32),
    search_at: Option<f64>,
}

impl HistoryDialog {
    /// empty: there is no listening data at all. room: how high all of it may be.
    pub fn new(look: &Look, pal: Palette, s: f64, index: Index, empty: bool, room: i32, now: f64) -> HistoryDialog {
        let mut d = HistoryDialog {
            kit: Kit::new(look, s, pal),
            sheet: Sheet::default(),
            table: Table { shown: ROWS, ..Table::default() },
            lang: look.lang,
            index,
            index_at: now,
            query: String::new(),
            status: String::new(),
            field_at: (0, 0),
            chart: (0, 0),
            search_at: None,
        };
        if empty {
            d.status = d.t("hs_empty");
        }
        d.lay_out();
        let too_high = d.sheet.size.1 as i32 - room;
        if too_high > 0 {
            let fewer = (too_high as usize).div_ceil(d.table.row_h as usize);
            d.table.shown = ROWS.saturating_sub(fewer).max(FEWEST);
            d.lay_out();
        }
        d
    }

    /// A newer one: search in it.
    pub fn set_index(&mut self, index: Index, now: f64) {
        (self.index, self.index_at) = (index, now);
        self.search();
    }

    fn t(&self, key: &str) -> String {
        t_in(self.lang, key, &[])
    }

    fn lay_out(&mut self) {
        let [title, hint, open, close] = ["hs_title", "hs_hint", "hs_open", "dlg_close"].map(|k| self.t(k));
        let chosen = self.table.chosen.and_then(|i| self.table.rows.get(i));
        let (kit, s) = (&mut self.kit, &mut self.sheet);
        let [ink, dim] = ["on_surface", "on_surface_variant"].map(|c| kit.pal[c]);
        let (x, mut y) = PAD;
        s.clear();
        let wide = kit.px(FIELD).max(COLUMNS.iter().map(|w| kit.px(*w)).sum::<i32>() + kit.px(BAR));
        y += s.text(kit, (x, y), &title, (15, true), ink, None).1 + 2;
        y += s.text(kit, (x, y), &hint, (9, false), dim, None).1 + 8;
        self.field_at = (x, y);
        y += s.field(kit, (x, y), FIELD).1 + 10;

        s.stop(Stop::Table);
        let row_h = kit.px(26.0).max(kit.line((10, true)) + 2);
        let bar = kit.px(BAR);
        let area = [x, y + heading(kit), x + wide - bar, y + heading(kit) + row_h * self.table.shown as i32];
        y = area[3] + 10;

        let chart = (kit.px(CHART.0), kit.px(CHART.1));
        let detail = chosen.map_or(String::new(), |r| {
            let name = fit_text(&r.name, kit.font((10, false)), (wide - chart.0 - 10 - 2 * ROOM) as f64);
            r.totals.describe(&name, self.lang)
        });
        let high = (3 * kit.line((10, false)) + 2 * ROOM).max(chart.1); // always the same, so the window stays as it is
        s.text(kit, (x, y), &detail, (10, false), ink, None);
        self.chart = (x + wide - chart.0, y + (high - chart.1) / 2);
        y += high + 6;
        y += s.text(kit, (x, y), &self.status, (9, false), dim, None).1 + 6;
        let buttons = [(&open[..], (ButtonKind::Filled, false), Spot::Open), (&close, (ButtonKind::Tonal, false), Spot::Close)];
        y += s.buttons_from_right(kit, (x + wide, y), 8, &buttons).1;
        s.size = ((wide + 2 * PAD.0) as usize, (y + PAD.1) as usize);
        let bar = [area[2], area[1], area[2] + bar, area[3]];
        self.table = Table { area, row_h, bar, ..std::mem::take(&mut self.table) };
    }

    /// Search now, in an index that is fresh.
    fn run(&mut self, now: f64) -> Outcome {
        self.search_at = None;
        if now - self.index_at > FRESH && !self.query.trim().is_empty() {
            return Outcome::Do(Deed::RenewIndex);
        }
        self.search();
        Outcome::Redraw
    }

    fn search(&mut self) {
        let lang = self.lang;
        let row = |(found, t): (Found, &Totals)| {
            let (label, name, query) = match found {
                Found::Artist(a) => (format!("♪  {a}"), a.to_string(), a.to_string()),
                Found::Song { title, artist } => (format!("{title}  ·  {artist}"), format!("{title} · {artist}"), format!("{title} {artist}")),
            };
            let cells = [label, fmt_dur(t.sec, lang), fmt_int(t.plays as i64, lang), t.days.to_string(), t.first.clone(), t.last.clone()];
            Row { is_artist: matches!(found, Found::Artist(_)), cells, name, query, totals: t.clone() }
        };
        self.table.rows = self.index.search(&self.query).into_iter().map(row).collect();
        let n = self.table.rows.len();
        (self.table.top, self.table.chosen) = (0, (n > 0).then_some(0));
        self.status = match n {
            _ if self.query.trim().is_empty() => String::new(),
            0 => self.t("hs_none"),
            n => t_in(lang, "hs_count", &[("n", &n.to_string())]),
        };
        self.lay_out();
    }

    /// Rows in view.
    pub fn in_view(&self) -> Range<usize> {
        self.table.top..self.table.rows.len().min(self.table.top + self.table.shown)
    }

    pub fn chosen(&self) -> Option<usize> {
        self.table.chosen
    }

    /// The table's rows, and its scrollbar with the movable part's top and height (tests).
    pub fn areas(&self) -> (Area, Area, Option<(i32, i32)>) {
        (self.table.area, self.table.bar, self.table.thumb())
    }

    fn open(&self) -> Outcome {
        let row = self.table.chosen.and_then(|i| self.table.rows.get(i));
        row.map_or(Outcome::Nothing, |r| Outcome::Do(Deed::SearchSpotify(r.query.clone())))
    }

    /// An event for the table; None: it is for something else.
    fn table_event(&mut self, e: &Event) -> Option<Outcome> {
        let t = &mut self.table;
        let page = t.shown as isize;
        let before = (t.top, t.chosen);
        match *e {
            Event::Press { x, y, .. } | Event::DoubleClick { x, y, .. } if inside(t.bar, x, y) => {
                match t.thumb() {
                    Some((top, high)) if (top..top + high).contains(&y) => t.held = Some(y - top),
                    Some((top, _)) => t.scroll(if y < top { -page } else { page }),
                    None => {}
                }
            }
            Event::Press { x, y, .. } | Event::DoubleClick { x, y, .. } if inside(t.area, x, y) => {
                self.sheet.focus = Some(Stop::Table);
                let row = t.row_at(x, y)?;
                t.choose(row);
                self.lay_out();
                return Some(if matches!(e, Event::DoubleClick { .. }) { self.open() } else { Outcome::Redraw });
            }
            Event::Move { y, .. } if t.held.is_some() => t.drag(y),
            Event::Release { .. } | Event::LostMouse if t.held.take().is_some() => {}
            Event::Wheel { x, y, up, .. } if inside(t.area, x, y) || inside(t.bar, x, y) => t.scroll(if up { -3 } else { 3 }),
            Event::Key(key) if self.sheet.focus == Some(Stop::Table) => match key {
                Key::Up => t.step(-1),
                Key::Down => t.step(1),
                Key::PageUp => t.step(-page),
                Key::PageDown => t.step(page),
                _ => return None,
            },
            _ => return None,
        }
        let after = (self.table.top, self.table.chosen);
        if after.1 != before.1 {
            self.lay_out(); // its numbers
        }
        Some(if after == before { Outcome::Nothing } else { Outcome::Redraw })
    }

    fn draw_table(&mut self, img: &mut Rgba) {
        let kit = &mut self.kit;
        let ink = |[r, g, b]: Color| [r, g, b, 255];
        let [text, dim, accent, on, chosen] =
            ["on_surface", "on_surface_variant", "primary", "on_secondary_container", "secondary_container"].map(|c| kit.pal[c]);
        let field = kit.field_back();
        let t = &self.table;
        let [x0, y0, x1, _] = t.area;
        let mut widths = COLUMNS.map(|w| kit.px(w));
        widths[0] = x1 - x0 - widths[1..].iter().sum::<i32>();
        let write = |kit: &mut Kit, img: &mut Rgba, column: usize, indent: i32, middle: f64, what: &str, font, color| {
            let left = x0 + widths[..column].iter().sum::<i32>() + indent;
            let (w, pad) = (widths[column] - indent, if column == 0 { kit.px(6.0) } else { kit.px(4.0) });
            let what = fit_text(what, kit.font(font), (w - 2 * pad) as f64);
            let (x, anchor) = match column {
                0 => ((left + pad) as f64, Anchor::LM),
                1..=3 => ((left + w - pad) as f64, Anchor::RM),
                _ => (left as f64 + w as f64 / 2.0, Anchor::MM),
            };
            kit.font(font).draw(img, x, middle, &what, ink(color), anchor);
        };

        let high = heading(kit);
        img.paste(&Rgba::new((x1 - x0) as usize, high as usize, ink(field)), x0, y0 - high);
        let names = ["hs_song", "hs_time", "hs_plays", "hs_days", "hs_first", "hs_last"].map(|k| t_in(self.lang, k, &[]));
        for (i, name) in names.iter().enumerate() {
            let name = if i == 0 { format!("{name} / {}", t_in(self.lang, "hs_artist", &[])) } else { name.clone() };
            write(kit, img, i, 0, y0 as f64 - high as f64 / 2.0, &name, (9, true), dim);
        }
        for (n, (i, row)) in t.rows.iter().enumerate().skip(t.top).take(t.shown).enumerate() {
            let y = y0 + n as i32 * t.row_h;
            let is_chosen = t.chosen == Some(i);
            if is_chosen {
                img.paste(&Rgba::new((x1 - x0) as usize, t.row_h as usize, ink(chosen)), x0, y);
            }
            let color = if is_chosen { on } else if row.is_artist { accent } else { text };
            for (column, cell) in row.cells.iter().enumerate() {
                let indent = if column == 0 { kit.px(INDENT) } else { 0 };
                write(kit, img, column, indent, y as f64 + t.row_h as f64 / 2.0, cell, (10, row.is_artist), color);
            }
        }
        if let Some((top, high)) = t.thumb() {
            let (x, r) = (t.bar[0] + kit.px(4.0), kit.px(3.0));
            let shape = Shape::rect(x as f64, top as f64, t.bar[2] as f64, (top + high) as f64, r as f64);
            kit.painter.rr(img, shape, kit.pal["outline"], if t.held.is_some() { 255 } else { 150 });
        }
        self.draw_chart(img, accent, dim);
    }

    /// The chosen one's listening year by year.
    fn draw_chart(&mut self, img: &mut Rgba, accent: Color, dim: Color) {
        let Some(row) = self.table.chosen.and_then(|i| self.table.rows.get(i)) else { return };
        let all = &row.totals.years;
        let number = |y: Option<&String>| y.and_then(|y| y.parse::<i32>().ok());
        let (Some(first), Some(last)) = (number(all.keys().next()), number(all.keys().last())) else { return };
        let most = all.values().fold(0.0, |a: f64, b| a.max(*b)).max(f64::MIN_POSITIVE);
        let s = self.kit.s;
        let at = |v: f64| py_round(v * s) as i32;
        let wide = (196.0 / (last - first + 1) as f64).min(26.0);
        for (i, year) in (first..=last).enumerate() {
            let sec = all.get(&year.to_string()).copied().unwrap_or(0.0);
            let x = 2.0 + i as f64 * wide;
            let (x0, x1, y0, y1) = (at(x + 2.0), at(x + wide - 2.0), at(44.0 - 40.0 * sec / most), at(44.0));
            let bar = Rgba::new((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize, [accent[0], accent[1], accent[2], 255]);
            img.paste(&bar, self.chart.0 + x0, self.chart.1 + y0);
            let (tx, ty) = (self.chart.0 as f64 + (x + wide / 2.0) * s, self.chart.1 as f64 + 52.0 * s);
            let label = format!("'{:02}", year % 100);
            self.kit.font((7, false)).draw(img, tx, ty, &label, [dim[0], dim[1], dim[2], 255], Anchor::MM);
        }
    }
}

/// Height of the line with the columns' names.
fn heading(kit: &mut Kit) -> i32 {
    kit.line((9, true)) + 10
}

impl Dialog for HistoryDialog {
    fn title(&self) -> String {
        self.t("hs_title")
    }

    fn colors(&self) -> (Color, Color) {
        (self.kit.back, self.kit.pal["on_surface"])
    }

    fn draw(&mut self) -> Rgba {
        let mut img = self.sheet.draw(&mut self.kit);
        self.draw_table(&mut img);
        img
    }

    fn hand(&self, x: i32, y: i32) -> bool {
        self.sheet.at(x, y).is_some()
    }

    fn field(&self) -> Option<Field> {
        Some(self.kit.field(self.field_at, FIELD, false))
    }

    fn in_field(&self) -> bool {
        self.sheet.in_field()
    }

    fn set_text(&mut self, text: String) {
        self.query = text;
    }

    fn event(&mut self, e: Event, now: f64) -> Outcome {
        if e == Event::Typed {
            self.search_at = Some(now + PAUSE);
            return Outcome::Nothing;
        }
        if let Some(outcome) = self.table_event(&e) {
            return outcome;
        }
        match self.sheet.event(e) {
            SheetEvent::Nothing => Outcome::Nothing,
            SheetEvent::Redraw => Outcome::Redraw,
            SheetEvent::Close | SheetEvent::Chosen(Spot::Close) => Outcome::Close,
            SheetEvent::Submit => self.run(now),
            SheetEvent::Chosen(Spot::Open) => self.open(),
        }
    }

    fn due(&self) -> Option<f64> {
        self.search_at
    }

    fn wake(&mut self, now: f64) -> Outcome {
        self.run(now)
    }

    fn texts(&self) -> Vec<&str> {
        let rows = &self.table.rows[self.in_view()];
        let cells = rows.iter().flat_map(|r| r.cells.iter().map(String::as_str));
        self.sheet.texts().into_iter().chain(cells).collect()
    }

    fn place_of(&self, text: &str) -> Option<(i32, i32)> {
        self.sheet.place_of_text(text)
    }
}
