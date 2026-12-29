//! The card below the widget: tabs, and the rows, text or picture of the chosen one.

use super::normal::Canvas;
use super::*;
use crate::draw::text::{Anchor, fit_text};
use crate::lang::t_in;
use crate::palette::mix;

/// Between the two cards.
pub(super) const GAP: f64 = 8.0;
/// Height of the tabs, of a row, and below the last row.
pub(super) const HEAD: f64 = 52.0;
pub(super) const ROW: f64 = 56.0;
pub(super) const PAD: f64 = 10.0;

pub(super) const TITLE: Pick = |f| &mut f.artist;
pub(super) const SMALL: Pick = |f| &mut f.album;
pub(super) const BODY: Pick = |f| &mut f.body;
pub(super) const TINY: Pick = |f| &mut f.tiny;
pub(super) const BUTTON: Pick = |f| &mut f.button;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Queue,
    Recent,
    Lists,
    Lyrics,
    Stats,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Queue, Tab::Recent, Tab::Lists, Tab::Lyrics, Tab::Stats];

    /// As in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Tab::Queue => "queue",
            Tab::Recent => "recent",
            Tab::Lists => "lists",
            Tab::Lyrics => "lyrics",
            Tab::Stats => "stats",
        }
    }

    pub fn from_config(name: &str) -> Tab {
        Tab::ALL.into_iter().find(|t| t.name() == name).unwrap_or(Tab::Queue)
    }
}

pub struct ListView<'a> {
    pub tab: Tab,
    /// Only the tabs are shown.
    pub collapsed: bool,
    /// Rows to show at most (setting).
    pub rows: usize,
    pub body: Body<'a>,
}

pub enum Body<'a> {
    Rows {
        rows: Vec<ListRow<'a>>,
        /// These are the saved ones: say so.
        offline: bool,
        /// The first row shown and how many there are.
        scroll: Option<(usize, usize)>,
    },
    Text(String),
    /// Two lines and the button that logs in.
    Connect([String; 2]),
    Lyrics(LyricsView<'a>),
    Stats(&'a StatsView),
}

pub struct ListRow<'a> {
    pub title: &'a str,
    pub sub: &'a str,
    pub right: String,
    pub thumb: Thumb<'a>,
}

#[derive(Clone, Copy)]
pub enum Thumb<'a> {
    /// No cover (yet): a note.
    Empty,
    /// From Widget::thumb.
    Cover(&'a Rgba),
    /// On this day last year.
    Calendar,
}

impl ListView<'_> {
    fn body_height(&self) -> f64 {
        match &self.body {
            _ if self.collapsed => 0.0,
            Body::Rows { rows, offline, .. } => rows.len() as f64 * ROW + PAD + if *offline { 16.0 } else { 0.0 },
            Body::Text(_) => 64.0,
            Body::Connect(_) => 86.0,
            Body::Stats(_) => stats::HEIGHT,
            Body::Lyrics(_) => self.rows.max(3) as f64 * ROW + PAD,
        }
    }

    /// Lower edge of the card.
    pub(super) fn bottom(&self) -> f64 {
        MAIN_H + GAP + HEAD + self.body_height()
    }
}

impl Widget {
    pub(super) fn list(&mut self, c: &mut Canvas, list: &ListView, hover: Option<Hit>) {
        let card = self.rect(0.0, MAIN_H + GAP, W, list.bottom(), CARD_R);
        self.card(&mut c.img, card);
        self.tabs(c, list, hover);
        if list.collapsed {
            return;
        }
        let top = MAIN_H + GAP + HEAD;
        let soft = self.pal["on_surface_variant"];
        match &list.body {
            Body::Rows { rows, offline, scroll } => {
                for (i, row) in rows.iter().enumerate() {
                    self.row(c, row, i, top + i as f64 * ROW, hover);
                }
                let height = rows.len() as f64 * ROW;
                if *offline {
                    let text = t_in(self.look.lang, "offline", &[]);
                    self.text(&mut c.img, TINY, (W / 2.0, top + height + 8.0), &text, soft, Anchor::MM);
                }
                if let Some((first, all)) = scroll.filter(|(_, all)| *all > list.rows) {
                    self.scroll_bar(&mut c.img, (top + 4.0, top + height - 4.0), first, all, list.rows);
                }
            }
            Body::Text(text) => {
                let width = self.x(W - 44.0);
                let text = fit_text(text, &mut self.fonts.body, width);
                self.text(&mut c.img, BODY, (22.0, top + 22.0), &text, soft, Anchor::LM);
            }
            Body::Connect(lines) => self.connect(c, lines, top, hover == Some(Hit::Connect)),
            Body::Stats(stats) => self.stats(c, stats, top, hover),
            Body::Lyrics(lyrics) => self.lyrics(c, lyrics, (top, list.body_height()), hover),
        }
    }

    fn tabs(&mut self, c: &mut Canvas, list: &ListView, hover: Option<Hit>) {
        let y = MAIN_H + GAP + HEAD / 2.0;
        let mut x = 12.0;
        for tab in Tab::ALL {
            let label = t_in(self.look.lang, &format!("tab_{}", tab.name()), &[]);
            let w = self.fonts.button.length(&label) / self.look.scale + 14.0;
            let (hit, pill) = (Hit::Tab(tab), self.rect(x, y - 16.0, x + w, y + 16.0, 16.0));
            let color = if tab == list.tab {
                self.painter.rr(&mut c.img, pill, self.pal["secondary_container"], 255);
                "on_secondary_container"
            } else {
                if hover == Some(hit) {
                    self.painter.rr(&mut c.img, pill, self.pal["on_surface"], 22);
                }
                "on_surface_variant"
            };
            self.text(&mut c.img, BUTTON, (x + w / 2.0, y), &label, self.pal[color], Anchor::MM);
            c.hit(hit, x, y - 16.0, x + w, y + 16.0);
            x += w + 1.0;
        }
        let x = W - 28.0;
        if hover == Some(Hit::Collapse) {
            self.painter.rr(&mut c.img, self.circle(x, y, 16.0), self.pal["on_surface"], 22);
        }
        let icon = if list.collapsed { icon::DOWN } else { icon::UP };
        self.icon(&mut c.img, x, y, icon, 13, self.pal["on_surface_variant"]);
        c.hit(Hit::Collapse, x - 18.0, y - 18.0, x + 18.0, y + 18.0);
    }

    fn connect(&mut self, c: &mut Canvas, lines: &[String; 2], top: f64, hover: bool) {
        for (line, y) in lines.iter().zip([4.0, 24.0]) {
            self.text(&mut c.img, BODY, (22.0, top + y), line, self.pal["on_surface_variant"], Anchor::LA);
        }
        let label = t_in(self.look.lang, "connect_btn", &[]);
        let w = self.fonts.button.length(&label) / self.look.scale + 40.0;
        let (x0, y0, x1, y1) = (W - 22.0 - w, top + 6.0, W - 22.0, top + 46.0);
        let on = self.pal["on_primary"];
        let color = if hover { mix(self.pal["primary"], on, 0.10) } else { self.pal["primary"] };
        self.painter.rr(&mut c.img, self.rect(x0, y0, x1, y1, 20.0), color, 255);
        self.text(&mut c.img, BUTTON, ((x0 + x1) / 2.0, (y0 + y1) / 2.0), &label, on, Anchor::MM);
        c.hit(Hit::Connect, x0, y0, x1, y1);
    }

    fn row(&mut self, c: &mut Canvas, row: &ListRow, i: usize, y: f64, hover: Option<Hit>) {
        let hit = Hit::Row(i);
        if hover == Some(hit) {
            let frame = self.rect(8.0, y + 2.0, W - 8.0, y + ROW - 2.0, 16.0);
            self.painter.rr(&mut c.img, frame, self.pal["on_surface"], 22);
        }
        let (tx, ty) = (20.0, y + (ROW - 40.0) / 2.0);
        let mut symbol = |icon, back, color| {
            let frame = self.rect(tx, ty, tx + 40.0, ty + 40.0, 10.0);
            self.painter.rr(&mut c.img, frame, self.pal[back], 255);
            self.icon(&mut c.img, tx + 20.0, ty + 20.0, icon, 16, self.pal[color]);
        };
        match row.thumb {
            Thumb::Empty => symbol(icon::MUSIC, "surface_highest", "on_surface_variant"),
            Thumb::Calendar => symbol(icon::CALENDAR, "primary_container", "on_primary_container"),
            Thumb::Cover(img) => c.img.composite(img, py_round(self.x(tx)) as i32, py_round(self.x(ty)) as i32),
        }
        let (middle, soft) = (y + ROW / 2.0, self.pal["on_surface_variant"]);
        let mut width = self.x(W - 72.0 - 24.0);
        if !row.right.is_empty() {
            width -= self.fonts.album.length(&row.right) + self.x(12.0);
        }
        let title = fit_text(row.title, &mut self.fonts.artist, width);
        self.text(&mut c.img, TITLE, (72.0, middle - 9.0), &title, self.pal["on_surface"], Anchor::LM);
        let sub = fit_text(row.sub, &mut self.fonts.album, width);
        self.text(&mut c.img, SMALL, (72.0, middle + 10.0), &sub, soft, Anchor::LM);
        self.text(&mut c.img, SMALL, (W - 24.0, middle), &row.right, soft, Anchor::RM);
        c.hit(hit, 8.0, y, W - 8.0, y + ROW);
    }

    /// Where the rows shown are among all of them.
    fn scroll_bar(&mut self, img: &mut Rgba, (y0, y1): (f64, f64), first: usize, all: usize, shown: usize) {
        let long = ((y1 - y0) * shown as f64 / all as f64).max(14.0);
        let y = y0 + (y1 - y0 - long) * first as f64 / (all - shown).max(1) as f64;
        self.painter.rr(img, self.rect(W - 7.0, y0, W - 4.0, y1, 1.5), self.pal["on_surface"], 18);
        self.painter.rr(img, self.rect(W - 7.0, y, W - 4.0, y + long, 1.5), self.pal["on_surface_variant"], 150);
    }
}
