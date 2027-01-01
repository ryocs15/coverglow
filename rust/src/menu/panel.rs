//! The menu's window content: drawing the rows, where it opens, scrolling and what is under the
//! mouse. Everything is in logical pixels of the display (the widget's size doesn't matter here).

use super::{Action, Page, Row, Tail};
use crate::draw::image::{Mask, Rgb, Rgba};
use crate::draw::painter::{Painter, Shape, Style, Ui};
use crate::draw::scale::gaussian_blur;
use crate::draw::text::{Anchor, FontDirs, IconFont, TextFont, Weight, fit_text};
use crate::num::py_round;
use crate::palette::{Palette, Rgb as Color, Seed, build_scheme, mix, readable};
use crate::timing::FRAME_MS;
use crate::widget::card::Card;
use crate::widget::{Background, Look};
use crate::win::desktop::Rect;
use std::collections::HashMap;

/// Width of the panel, and the room around it for its shadow.
const PW: f64 = 300.0;
const M: f64 = 14.0;

const BACK: char = '\u{E72B}';
const CHEVRON: char = '\u{E76C}';
const CHECK: char = '\u{E73E}';
const FROM_COVER: char = '\u{E790}';

/// A colour to choose; None: from the cover.
type Swatch = (Option<Seed>, Action);
/// A clickable place: row and, in rows with several, which one.
type Spot = (usize, usize);

#[derive(Clone, Debug)]
pub struct Hit {
    spot: Spot,
    /// x0, y0, x1, y1 in the page (scrolling doesn't change it).
    pub area: [f64; 4],
    pub action: Action,
}

struct Fonts {
    label: TextFont,
    value: TextFont,
    head: TextFont,
    title: TextFont,
    choice: TextFont,
    chosen: TextFont,
    tiny: TextFont,
}

/// What one drawing of the menu gives.
pub struct Picture {
    pub img: Rgba,
    /// Where the window belongs on the screen.
    pub pos: (i32, i32),
    /// A choice is still sliding: draw again with the next frame.
    pub moving: bool,
    /// Opacity of the whole window.
    pub alpha: u8,
}

/// The parts of a picture, for the next pictures of a movement.
struct Drawing {
    /// Card and shadow.
    back: Rgba,
    /// The rows that are visible.
    page: Rgba,
    pos: (i32, i32),
    alpha: u8,
}

enum Kind {
    Open,
    /// From what was shown, whose rows leave to this side (1: left, -1: right).
    Turn(Drawing, f64),
    Close,
}

struct Movement {
    kind: Kind,
    pictures: u32,
    since: f64,
}

impl Movement {
    fn new(kind: Kind) -> Movement {
        Movement { kind, pictures: 0, since: 0.0 }
    }

    /// 0 to 1. It starts with the first picture, however long that took to draw.
    fn progress(&mut self, now: f64, frame_ms: f64) -> f64 {
        if self.pictures < 2 {
            self.since = now - self.pictures as f64 * frame_ms / 1000.0;
        }
        self.pictures += 1;
        let seconds = match self.kind {
            Kind::Open => 0.22,
            Kind::Turn(..) => 0.26,
            Kind::Close => 0.13,
        };
        ((now - self.since) / seconds).min(1.0)
    }
}

/// Card and shadow in another height: the bottom edge moves, the middle is the same everywhere.
fn with_height(back: &Rgba, h: usize, edge: usize) -> Rgba {
    let (w, edge) = (back.w as i32, edge.min(h) as i32);
    let mut out = back.crop(0, 0, w, h as i32);
    out.paste(&back.crop(0, back.h as i32 - edge, w, back.h as i32), 0, h as i32 - edge);
    out
}

/// What stays the same between two openings of the menu and takes long to make again.
pub struct Tools {
    s: f64,
    drawn_for: Option<(Ui, f64)>,
    fonts: Fonts,
    icons: HashMap<u32, IconFont>,
    painter: Painter,
    shadows: HashMap<u64, Rgba>,
}

/// The first place of the panel decides which edge stays when pages of other heights follow.
#[derive(Clone, Copy)]
struct Place {
    pos: (i32, i32),
    /// It opened upward from here.
    up: Option<i32>,
}

pub struct Panel {
    /// Time between two pictures.
    pub frame_ms: f64,
    dirs: FontDirs,
    /// Physical pixels per logical one.
    s: f64,
    at: (i32, i32),
    work: Rect,
    max_h: f64,
    pages: Vec<Page>,
    scroll: f64,
    hover: Option<Spot>,
    hits: Vec<Hit>,
    /// Visible height of the page.
    vh: f64,
    place: Option<Place>,
    drawn_for: Option<(Ui, f64)>,
    fonts: Fonts,
    icons: HashMap<u32, IconFont>,
    painter: Painter,
    /// Sliding choices: from, to, since.
    slides: HashMap<(Page, usize), (f64, f64, f64)>,
    /// The blurred shadows, by the height of the page.
    shadows: HashMap<u64, Rgba>,
    /// The last drawing: the whole picture and its parts.
    still: Rgba,
    last: Option<Drawing>,
    /// What a movement showed last, where the next one goes on.
    shown: Option<Drawing>,
    movement: Option<Movement>,
}

fn opaque([r, g, b]: Color) -> [u8; 4] {
    [r, g, b, 255]
}

fn height(row: &Row) -> f64 {
    match row {
        Row::Quick(_) => 66.0,
        Row::Title(_) => 46.0,
        Row::Header(_) => 26.0,
        Row::Line => 9.0,
        Row::Info { .. } => 22.0,
        Row::Item { tail: Tail::Switch(_), .. } => 36.0,
        Row::Item { .. } => 34.0,
        Row::Choice { .. } | Row::Swatches { .. } => 64.0,
    }
}

fn fonts(dirs: &FontDirs, ui: Ui, s: f64) -> Fonts {
    let font = |weight, px| TextFont::new(dirs, ui, weight, px, s);
    Fonts {
        label: font(Weight::Regular, 13.0),
        value: font(Weight::Regular, 12.0),
        head: font(Weight::Semibold, 11.0),
        title: font(Weight::Semibold, 15.0),
        choice: font(Weight::Regular, 12.0),
        chosen: font(Weight::Semibold, 12.0),
        tiny: font(Weight::Regular, 10.0),
    }
}

/// Everything one drawing needs besides the panel itself.
struct Canvas<'a> {
    img: Rgba,
    pal: &'a Palette,
    light: bool,
    glass: bool,
    on: Color,
    var: Color,
    accent: Color,
    moving: bool,
}

impl Panel {
    /// Opened by a click at `at`, on a monitor with this work area.
    pub fn new(dirs: FontDirs, dpi: f64, at: (i32, i32), work: Rect) -> Panel {
        Panel {
            frame_ms: FRAME_MS,
            s: dpi,
            at,
            work,
            max_h: (work.bottom - work.top) as f64 / dpi - 2.0 * M - 8.0,
            pages: vec![Page::Main],
            scroll: 0.0,
            hover: None,
            hits: Vec::new(),
            vh: 0.0,
            place: None,
            drawn_for: None,
            fonts: fonts(&dirs, Ui::Material, dpi),
            icons: HashMap::new(),
            painter: Painter::new(Style::new(Ui::Material, dpi)),
            slides: HashMap::new(),
            shadows: HashMap::new(),
            still: Rgba::new(0, 0, [0; 4]),
            last: None,
            shown: None,
            movement: None,
            dirs,
        }
    }

    /// The menu is closed: keep these for the next one.
    pub fn into_tools(self) -> Tools {
        let Panel { s, drawn_for, fonts, icons, painter, shadows, .. } = self;
        Tools { s, drawn_for, fonts, icons, painter, shadows }
    }

    /// Go on with what an earlier menu made.
    pub fn reuse(&mut self, old: Tools) {
        if old.s == self.s {
            (self.drawn_for, self.fonts, self.icons) = (old.drawn_for, old.fonts, old.icons);
            (self.painter, self.shadows) = (old.painter, old.shadows);
        }
    }

    fn x(&self, v: f64) -> f64 {
        v * self.s
    }

    /// The window's size: as wide as the panel with its shadow, as high as the screen allows.
    pub fn window_size(&self) -> (usize, usize) {
        let (w, h) = (self.x(PW + 2.0 * M), self.x(self.max_h + 2.0 * M));
        (py_round(w) as usize, py_round(h) as usize + 2)
    }

    // ---- pages

    pub fn page(&self) -> Page {
        self.pages.last().copied().unwrap_or(Page::Main)
    }

    /// Go to a page; its way back leads to the main page.
    pub fn show_page(&mut self, page: Page) {
        self.pages = if page == Page::Main { vec![page] } else { vec![Page::Main, page] };
        (self.scroll, self.hover) = (0.0, None);
    }

    /// One page back; false on the main page.
    pub fn back(&mut self) -> bool {
        let deeper = self.pages.len() > 1;
        if deeper {
            self.show_page(Page::Main);
        }
        deeper
    }

    // ---- movements: they start with the next picture

    pub fn open(&mut self) {
        self.movement = Some(Movement::new(Kind::Open));
    }

    /// Like show_page, or back (None).
    pub fn turn(&mut self, page: Option<Page>) {
        let old = self.shown.take().or(self.last.take());
        match page {
            Some(page) => self.show_page(page),
            None => _ = self.back(),
        }
        let side = if page.is_some() { 1.0 } else { -1.0 };
        self.movement = old.map(|old| Movement::new(Kind::Turn(old, side)));
    }

    pub fn close(&mut self) {
        self.last = self.shown.take().or(self.last.take());
        self.movement = Some(Movement::new(Kind::Close));
    }

    pub fn moves(&self) -> bool {
        self.movement.is_some()
    }

    /// Is the page just changing?
    pub fn turns(&self) -> bool {
        matches!(self.movement, Some(Movement { kind: Kind::Turn(..), .. }))
    }

    /// The picture for this moment, without drawing the rows again; None once it is closed.
    pub fn frame(&mut self, now: f64) -> Option<Picture> {
        let last = self.last.as_ref()?;
        let t = self.movement.as_mut().map_or(1.0, |m| m.progress(now, self.frame_ms));
        let Some(m) = self.movement.as_ref().filter(|_| t < 1.0) else {
            self.shown = None;
            let closed = matches!(self.movement.take(), Some(Movement { kind: Kind::Close, .. }));
            return (!closed).then(|| Picture { img: self.still.clone(), pos: last.pos, moving: false, alpha: 255 });
        };
        let e = 1.0 - (1.0 - t).powi(3);
        let full = last.back.h as f64;
        let bottom = last.pos.1 as f64 + full;
        let up = self.place.is_some_and(|p| p.up.is_some());
        let solid = |from: f64| from + (255.0 - from) * (t * 2.0).min(1.0);
        // height, bottom edge if it opened upward, opacity
        let (h, bottom, alpha) = match &m.kind {
            Kind::Open => (full * (0.6 + 0.4 * e), bottom, solid(0.0)),
            Kind::Turn(old, _) => {
                let (from, was) = (old.back.h as f64, old.pos.1 as f64 + old.back.h as f64);
                (from + (full - from) * e, was + (bottom - was) * e, solid(old.alpha as f64))
            }
            Kind::Close => (full * (1.0 - 0.12 * e), bottom, last.alpha as f64 * (1.0 - t)),
        };
        let h = py_round(h) as usize;
        let top = match &m.kind {
            _ if up => py_round(bottom) as i32 - h as i32,
            Kind::Turn(old, _) => py_round(old.pos.1 as f64 + (last.pos.1 - old.pos.1) as f64 * e) as i32,
            _ => last.pos.1,
        };

        let edge = py_round((2.0 * M + 18.0) * self.s) as usize;
        let margin = py_round(M * self.s) as i32;
        let high = (h as i32 - 2 * margin).max(0) as usize;
        let mut rows = Rgba::new(last.page.w, high, [0; 4]);
        let mut put = |page: &Rgba, x: f64, strength: f64| {
            let mut page = page.clone();
            page.set_alpha(&page.alpha().fade(py_round(strength.clamp(0.0, 1.0) * 255.0) as u8));
            rows.composite(&page, py_round(x * self.s) as i32, 0);
        };
        let back = match &m.kind {
            Kind::Turn(old, side) => {
                put(&old.page, -side * 28.0 * e, 1.0 - t * 3.3);
                put(&last.page, side * 28.0 * (1.0 - e), (t - 0.2) * 1.8);
                if old.back.h > last.back.h { &old.back } else { &last.back }
            }
            _ => {
                put(&last.page, 0.0, 1.0);
                &last.back
            }
        };
        let back = with_height(back, h, edge);
        let mut img = back.clone();
        img.composite(&rows, margin, margin);
        let (pos, alpha) = ((last.pos.0, top), py_round(alpha) as u8);
        self.shown = Some(Drawing { back, page: rows, pos, alpha });
        Some(Picture { img, pos, moving: false, alpha })
    }

    // ---- mouse

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// Window pixels to a place in the page; None beside the panel.
    fn inside(&self, x: i32, y: i32) -> Option<(f64, f64)> {
        let (x, y) = (x as f64 / self.s - M, y as f64 / self.s - M);
        ((0.0..=PW).contains(&x) && (0.0..=self.vh).contains(&y)).then_some((x, y + self.scroll))
    }

    /// Is this point of the screen on the panel (not on its shadow)?
    pub fn covers(&self, (x, y): (i32, i32)) -> bool {
        self.place.is_some_and(|p| self.inside(x - p.pos.0, y - p.pos.1).is_some())
    }

    /// The middle of the row, button or value with this text, in window pixels.
    pub fn place_of(&self, rows: &[Row], text: &str) -> Option<(i32, i32)> {
        let spot = rows.iter().enumerate().find_map(|(i, row)| {
            let n = match row {
                Row::Item { label, .. } => (label == text).then_some(0),
                Row::Quick(buttons) => buttons.iter().position(|b| b.label == text),
                Row::Choice { options, .. } => options.iter().position(|(name, _)| name == text),
                _ => None,
            };
            n.map(|n| (i, n))
        })?;
        let [x0, y0, x1, y1] = self.hits.iter().find(|h| h.spot == spot)?.area;
        let window = |v: f64| ((v + M) * self.s) as i32;
        Some((window((x0 + x1) / 2.0), window((y0 + y1) / 2.0 - self.scroll)))
    }

    fn hit(&self, (x, y): (f64, f64)) -> Option<&Hit> {
        let on = |h: &&Hit| {
            let [x0, y0, x1, y1] = h.area;
            (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
        };
        self.hits.iter().find(on)
    }

    /// The mouse is here (None: gone). Returns whether something clickable is under it, and whether
    /// the picture changes.
    pub fn hover(&mut self, at: Option<(i32, i32)>) -> (bool, bool) {
        let place = at.and_then(|(x, y)| self.inside(x, y));
        let spot = place.and_then(|p| self.hit(p)).map(|h| h.spot);
        let changed = spot != self.hover;
        self.hover = spot;
        (spot.is_some(), changed)
    }

    /// Like hover, with a place in the page.
    pub fn hover_at(&mut self, x: f64, y: f64) {
        self.hover = self.hit((x, y)).map(|h| h.spot);
    }

    /// None: beside the panel; Some(None): on it, but nothing to do there.
    pub fn click(&self, x: i32, y: i32) -> Option<Option<Action>> {
        let place = self.inside(x, y)?;
        Some(self.hit(place).map(|h| h.action.clone()))
    }

    pub fn wheel(&mut self, up: bool) {
        self.scroll += if up { -40.0 } else { 40.0 };
    }

    pub fn scroll_to(&mut self, y: f64) {
        self.scroll = y;
    }

    // ---- drawing

    /// behind: the blurred wallpaper behind a part of the screen.
    pub fn draw(
        &mut self,
        rows: &[Row],
        look: &Look,
        pal: &Palette,
        behind: &mut dyn FnMut(Rect) -> Option<Rgb>,
        now: f64,
    ) -> Picture {
        if self.drawn_for != Some((look.ui, look.scale)) {
            self.drawn_for = Some((look.ui, look.scale));
            self.painter = Painter::new(Style::new(look.ui, look.scale));
            self.fonts = fonts(&self.dirs, look.ui, self.s);
            self.shadows.clear();
        }
        let total = 16.0 + rows.iter().map(height).sum::<f64>();
        self.vh = total.min(self.max_h);
        self.scroll = self.scroll.min(total - self.vh).max(0.0);
        let pos = self.find_place();

        let glass = look.background == Background::Glass;
        let (w, h) = self.window_size();
        let area = Rect { left: pos.0, top: pos.1, right: pos.0 + w as i32, bottom: pos.1 + h as i32 };
        let behind = if glass { behind(area) } else { None };
        let card = Card { look, pal, behind: behind.as_ref() };
        card.prepare(&mut self.painter);

        let mut page = Canvas {
            img: Rgba::new(py_round(self.x(PW)) as usize, py_round(self.x(total)) as usize, [0; 4]),
            pal,
            light: look.light,
            glass,
            on: pal["on_surface"],
            var: pal["on_surface_variant"],
            accent: readable(pal["primary"], pal["surface_high"], pal["on_surface"], 4.5),
            moving: false,
        };
        self.hits.clear();
        let mut y = 8.0;
        for (i, row) in rows.iter().enumerate() {
            self.row(&mut page, i, row, y, now);
            y += height(row);
        }

        let back = self.background(&card);
        let mut img = back.clone();
        let (top, bottom) = (self.x(self.scroll), self.x(self.scroll + self.vh));
        let mut part = page.img.crop(0, py_round(top) as i32, page.img.w as i32, py_round(bottom) as i32);
        let whole = Shape::rect(0.0, 0.0, part.w as f64, part.h as f64, self.x(18.0));
        let mut alpha = Mask::new(part.w, part.h, [0]);
        alpha.paste_masked(&part.alpha(), &self.painter.shape_mask(part.w, part.h, whole), 0, 0);
        part.set_alpha(&alpha);
        let margin = py_round(self.x(M)) as i32;
        img.composite(&part, margin, margin);
        if total > self.vh {
            // scrollbar
            let long = self.vh * self.vh / total;
            let from = self.scroll / (total - self.vh) * (self.vh - long);
            let bar = self.rect(M + PW - 6.0, M + from + 4.0, M + PW - 3.0, M + from + long - 4.0, 1.5);
            self.painter.rr(&mut img, bar, pal["on_surface"], 70);
        }
        self.still = img;
        self.last = Some(Drawing { back, page: part, pos, alpha: 255 });
        let picture = self.frame(now).expect("a closing menu isn't drawn");
        Picture { moving: page.moving, ..picture }
    }

    /// At the mouse when it opens; after that so that pages of any height stay on the screen.
    fn find_place(&mut self) -> (i32, i32) {
        let whole = |v: f64| py_round(v) as i32;
        let (w, h) = (whole(self.x(PW + 2.0 * M)), whole(self.x(self.vh + 2.0 * M)));
        let (margin, work, at) = (whole(self.x(M)), self.work, self.at);
        let first = || {
            let mut pos = (at.0 - margin + 2, at.1 - margin + 2);
            if pos.0 + w > work.right {
                pos.0 = at.0 - w + margin - 2;
            }
            let up = pos.1 + h > work.bottom; // no room below: open upward
            if up {
                pos.1 = at.1 - h + margin - 2;
            }
            Place { pos, up: up.then_some(pos.1 + h) }
        };
        let mut place = self.place.unwrap_or_else(first);
        // opened upward: the bottom edge stays, so short pages are next to the mouse
        let y = place.up.map_or(place.pos.1, |bottom| bottom - h);
        let x = place.pos.0.min(work.right - w + margin).max(work.left - margin);
        place.pos = (x, y.min(work.bottom - h + margin).max(work.top - margin));
        self.place = Some(place);
        place.pos
    }

    /// Shadow and card.
    fn background(&mut self, card: &Card) -> Rgba {
        let (w, h) = (py_round(self.x(PW + 2.0 * M)) as usize, py_round(self.x(self.vh + 2.0 * M)) as usize);
        let panel = self.rect(M, M, M + PW, M + self.vh, 18.0);
        let (s, painter) = (self.s, &mut self.painter);
        let shadow = self.shadows.entry(self.vh.to_bits()).or_insert_with(|| {
            // the blur takes long: its straight middle, which the corners don't reach, is left out
            let whole = panel.moved(0.0, 3.0 * s);
            let [across, down] = whole.straight(28.0 * s + 6.0, (w, h));
            let (w, h) = (w - across.1, h - down.1);
            let mut shadow = Rgba::new(w, h, [0; 4]);
            painter.rr(&mut shadow, whole.shortened(across.1, down.1), [0; 3], 110);
            let mut img = Rgba::new(w, h, [0; 4]);
            img.composite(&gaussian_blur(&shadow, (7.0 * s) as f32), 0, 0);
            img.stretched(across, down)
        });
        let mut img = shadow.clone();
        if card.behind.is_some() {
            card.draw(&mut self.painter, &mut img, panel);
        } else if card.look.ui == Ui::Shadcn {
            self.painter.rr(&mut img, panel, card.pal["border"], 255);
            self.painter.rr(&mut img, Shape { r: panel.r, ..panel.inset(1.0) }, card.pal["surface"], 255);
        } else {
            self.painter.rr(&mut img, panel, card.pal["surface_high"], 255);
        }
        img
    }

    fn rect(&self, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Shape {
        Shape::rect(self.x(x0), self.x(y0), self.x(x1), self.x(y1), self.x(r))
    }

    fn circle(&self, cx: f64, cy: f64, r: f64) -> Shape {
        Shape::circle(self.x(cx - r), self.x(cy - r), self.x(cx + r), self.x(cy + r))
    }

    fn icon(&mut self, p: &mut Canvas, cx: f64, cy: f64, icon: char, px: u32, color: Color) {
        let (x, y) = (self.x(cx), self.x(cy));
        let font = self.icons.entry(px).or_insert_with(|| IconFont::new(&self.dirs, px as f64, self.s));
        font.draw(&mut p.img, x, y, icon, color);
    }

    fn add_hit(&mut self, spot: Spot, area: [f64; 4], action: Action) {
        self.hits.push(Hit { spot, area, action });
    }

    fn row(&mut self, p: &mut Canvas, i: usize, row: &Row, y: f64, now: f64) {
        let h = height(row);
        let (s, middle) = (self.s, y + h / 2.0);
        match row {
            Row::Quick(buttons) => self.quick(p, i, buttons, y),
            Row::Line => {
                self.painter.rr(&mut p.img, self.rect(16.0, y + 4.0, PW - 16.0, y + 5.0, 0.0), p.on, 24);
            }
            Row::Title(label) => {
                if self.hover == Some((i, 0)) {
                    let back = Shape { ellipse: true, ..self.rect(8.0, y + 7.0, 44.0, y + 43.0, 0.0) };
                    self.painter.rr(&mut p.img, back, p.on, 22);
                }
                self.icon(p, 26.0, y + 25.0, BACK, 15, p.on);
                self.fonts.title.draw(&mut p.img, 52.0 * s, (y + 25.0) * s, label, opaque(p.on), Anchor::LM);
                self.add_hit((i, 0), [0.0, y, PW, y + h], Action::Back);
            }
            Row::Header(label) => {
                let at = (18.0 * s, (middle + 3.0) * s);
                self.fonts.head.draw(&mut p.img, at.0, at.1, label, opaque(p.accent), Anchor::LM);
            }
            Row::Info { label, value } => {
                let room = PW - if value.is_empty() { 36.0 } else { 120.0 };
                let font = &mut self.fonts.value;
                let label = fit_text(label, font, room * s);
                font.draw(&mut p.img, 18.0 * s, middle * s, &label, opaque(p.var), Anchor::LM);
                if !value.is_empty() {
                    font.draw(&mut p.img, (PW - 18.0) * s, middle * s, value, opaque(p.on), Anchor::RM);
                }
            }
            Row::Item { icon, label, value, tail, action } => {
                self.item(p, i, (icon, label, value, *tail, action), y, h);
            }
            Row::Choice { label, options, selected, disabled } => {
                self.choice(p, i, (label, options, *selected, *disabled), y, now);
            }
            Row::Swatches { label, options, selected } => self.swatches(p, i, (label, options, *selected), y),
        }
    }

    fn quick(&mut self, p: &mut Canvas, i: usize, buttons: &[super::Quick], y: f64) {
        let wide = (PW - 16.0) / buttons.len() as f64;
        for (n, b) in buttons.iter().enumerate() {
            let cx = 8.0 + wide * (n as f64 + 0.5);
            let mut color = p.pal[if b.on { "primary_container" } else { "surface_highest" }];
            if self.hover == Some((i, n)) {
                color = mix(color, p.on, 0.10);
            }
            let shape = self.rect(cx - 20.0, y + 6.0, cx + 20.0, y + 42.0, 14.0);
            self.painter.rr(&mut p.img, shape, color, 255);
            let ink = if b.on { "on_primary_container" } else { "on_surface" };
            self.icon(p, cx, y + 24.0, b.icon, 16, p.pal[ink]);
            let at = (self.x(cx), self.x(y + 54.0));
            self.fonts.tiny.draw(&mut p.img, at.0, at.1, &b.label, opaque(p.var), Anchor::MM);
            self.add_hit((i, n), [cx - wide / 2.0, y, cx + wide / 2.0, y + 66.0], b.action.clone());
        }
    }

    #[allow(clippy::type_complexity)] // the fields of Row::Item
    fn item(
        &mut self,
        p: &mut Canvas,
        i: usize,
        (icon, label, value, tail, action): (&Option<char>, &str, &str, Tail, &Option<Action>),
        y: f64,
        h: f64,
    ) {
        let (s, middle, on) = (self.s, y + h / 2.0, action.is_some());
        if on && self.hover == Some((i, 0)) {
            self.painter.rr(&mut p.img, self.rect(6.0, y + 2.0, PW - 6.0, y + h - 2.0, 12.0), p.on, 22);
        }
        let grey = p.pal["outline"];
        let mut ink = if on { p.on } else { grey };
        let mut left = 18.0;
        if let Some(icon) = icon {
            self.icon(p, 30.0, middle, *icon, 16, if on { p.var } else { grey });
            left = 52.0;
        }
        let mut right = 0.0;
        match tail {
            Tail::Arrow => {
                self.icon(p, PW - 22.0, middle, CHEVRON, 11, p.var);
                right = 34.0;
            }
            Tail::Switch(ticked) => {
                switch(&mut self.painter, &mut p.img, p.pal, self.s, (PW - 54.0, middle), ticked, !on);
                right = 64.0;
            }
            Tail::Check(ticked) => {
                if ticked {
                    self.icon(p, PW - 24.0, middle, CHECK, 14, p.accent);
                    ink = p.accent;
                }
                right = 40.0;
            }
            Tail::Value => right = 18.0,
            Tail::None if !value.is_empty() => {
                let font = &mut self.fonts.tiny;
                font.draw(&mut p.img, (PW - 18.0) * s, middle * s, value, opaque(p.var), Anchor::RM);
                right = font.length(value) / s + 22.0;
            }
            Tail::None => {}
        }
        if tail != Tail::None && !value.is_empty() {
            let font = &mut self.fonts.value;
            font.draw(&mut p.img, (PW - right) * s, middle * s, value, opaque(p.var), Anchor::RM);
            right += font.length(value) / s + 8.0;
        }
        let label = fit_text(label, &mut self.fonts.label, (PW - left - right - 6.0) * s);
        self.fonts.label.draw(&mut p.img, left * s, middle * s, &label, opaque(ink), Anchor::LM);
        if let Some(action) = action {
            self.add_hit((i, 0), [6.0, y, PW - 6.0, y + h], action.clone());
        }
    }

    /// Where the background of the chosen value is (in values from the left), and whether it still
    /// slides: 0.42 s with a small overshoot.
    fn slide(&mut self, i: usize, to: usize, now: f64) -> (f64, bool) {
        let key = (self.page(), i);
        let to = to as f64;
        let at = |(from, to, since): (f64, f64, f64)| {
            let k = (now - since) / 0.42;
            if k >= 1.0 {
                return (to, false);
            }
            (from + (to - from) * (1.0 + 2.2 * (k - 1.0).powi(3) + 1.2 * (k - 1.0).powi(2)), true)
        };
        let known = self.slides.get(&key).copied().unwrap_or((to, to, now - 1.0));
        let slide = if known.1 == to { known } else { (at(known).0, to, now) };
        self.slides.insert(key, slide);
        at(slide)
    }

    #[allow(clippy::type_complexity)] // the fields of Row::Choice
    fn choice(
        &mut self,
        p: &mut Canvas,
        i: usize,
        (label, options, selected, disabled): (&str, &[(String, Action)], Option<usize>, bool),
        y: f64,
        now: f64,
    ) {
        let (s, grey, ui) = (self.s, p.pal["outline"], self.painter.style.ui);
        let ink = opaque(if disabled { grey } else { p.var });
        self.fonts.value.draw(&mut p.img, 18.0 * s, (y + 14.0) * s, label, ink, Anchor::LM);
        let (x0, x1, y0, y1) = (14.0, PW - 14.0, y + 26.0, y + 58.0);
        let frame = self.rect(x0, y0, x1, y1, 16.0);
        if ui == Ui::Neu {
            // RYOCS glass: 30% white
            let (color, alpha) = if p.glass && p.light { ([255; 3], 77) } else { (p.pal["surface_high"], 255) };
            self.painter.rr(&mut p.img, frame, color, alpha);
            self.painter.neu_inset(&mut p.img, frame);
        } else {
            self.painter.rr(&mut p.img, frame, grey, 110);
            let inner = self.rect(x0 + 1.0, y0 + 1.0, x1 - 1.0, y1 - 1.0, 15.0);
            self.painter.rr(&mut p.img, inner, p.pal["surface_high"], if p.glass { 150 } else { 255 });
        }
        let wide = (x1 - x0) / options.len() as f64;
        if let Some(to) = selected {
            let (at, moving) = self.slide(i, to, now);
            p.moving |= moving;
            let left = x0 + at * wide;
            let chosen = |edge: f64, r| self.rect(left + edge, y0 + edge, left + wide - edge, y1 - edge, r);
            match ui {
                Ui::Neu => {
                    let color = if p.light { mix(p.pal["surface"], [255; 3], 0.7) } else { p.pal["hi"] };
                    let shape = chosen(4.0, 12.0);
                    self.painter.neu_btn(&mut p.img, shape, color, false);
                }
                Ui::Shadcn => {
                    let shape = chosen(3.0, 13.0);
                    self.painter.rr(&mut p.img, shape, p.pal["border"], 255);
                    let inner = Shape { r: shape.r, ..shape.inset(1.0) };
                    self.painter.rr(&mut p.img, inner, p.pal["surface"], 255);
                }
                Ui::Material => {
                    let shape = chosen(3.0, 13.0);
                    self.painter.rr(&mut p.img, shape, p.pal["secondary_container"], 255);
                }
            }
        }
        for (n, (name, action)) in options.iter().enumerate() {
            let (left, is_chosen) = (x0 + n as f64 * wide, selected == Some(n));
            if !is_chosen && !disabled && self.hover == Some((i, n)) {
                let shape = self.rect(left + 3.0, y0 + 3.0, left + wide - 3.0, y1 - 3.0, 13.0);
                self.painter.rr(&mut p.img, shape, p.on, 20);
            }
            let ink = match (disabled, is_chosen, ui) {
                (true, ..) => grey,
                (_, true, _) => p.pal["on_secondary_container"],
                (.., Ui::Material) => p.on,
                _ => p.var,
            };
            let font = if is_chosen { &mut self.fonts.chosen } else { &mut self.fonts.choice };
            let name = fit_text(name, font, (wide - 8.0) * s);
            let at = ((left + wide / 2.0) * s, (y0 + y1) / 2.0 * s);
            font.draw(&mut p.img, at.0, at.1, &name, opaque(ink), Anchor::MM);
            if !disabled {
                self.add_hit((i, n), [left, y0, left + wide, y1], action.clone());
            }
        }
    }

    fn swatches(
        &mut self,
        p: &mut Canvas,
        i: usize,
        (label, options, selected): (&str, &[Swatch], Option<usize>),
        y: f64,
    ) {
        let s = self.s;
        self.fonts.value.draw(&mut p.img, 18.0 * s, (y + 14.0) * s, label, opaque(p.var), Anchor::LM);
        let wide = (PW - 28.0) / options.len() as f64;
        for (n, (seed, action)) in options.iter().enumerate() {
            let (cx, cy, is_chosen) = (14.0 + wide * (n as f64 + 0.5), y + 44.0, selected == Some(n));
            if is_chosen || self.hover == Some((i, n)) {
                let ring = p.pal[if is_chosen { "primary" } else { "outline" }];
                self.painter.rr(&mut p.img, self.circle(cx, cy, 15.0), ring, 255);
                self.painter.rr(&mut p.img, self.circle(cx, cy, 13.0), p.pal["surface_high"], 255);
            }
            let color = seed.map_or(p.pal["surface_highest"], |seed| build_scheme(seed, p.light)["primary"]);
            self.painter.rr(&mut p.img, self.circle(cx, cy, 11.0), color, 255);
            if seed.is_none() {
                self.icon(p, cx, cy, FROM_COVER, 12, p.on);
            }
            self.add_hit((i, n), [cx - wide / 2.0, y + 26.0, cx + wide / 2.0, y + 62.0], action.clone());
        }
    }
}

/// A switch with its left end at x and its middle at cy, both in logical pixels.
pub fn switch(p: &mut Painter, img: &mut Rgba, pal: &Palette, s: f64, (x, cy): (f64, f64), on: bool, disabled: bool) {
        let rect = |x0: f64, y0: f64, x1: f64, y1: f64, r: f64| Shape::rect(x0 * s, y0 * s, x1 * s, y1 * s, r * s);
        let circle = |cx: f64, r: f64| Shape::circle((cx - r) * s, (cy - r) * s, (cx + r) * s, (cy + r) * s);
        let (w, h) = (40.0, 24.0);
        let frame = rect(x, cy - h / 2.0, x + w, cy + h / 2.0, h / 2.0);
        let knob = if on { x + w - h / 2.0 } else { x + h / 2.0 };
        let grey = pal["outline"];
        if p.style.ui == Ui::Neu {
            p.rr(img, frame, pal["surface_high"], 255);
            p.neu_inset(img, frame);
            let color = if disabled { grey } else { pal[if on { "primary" } else { "on_surface_variant" }] };
            p.fill(img, circle(knob, 8.0), color, 255);
        } else if on {
            p.rr(img, frame, if disabled { grey } else { pal["primary"] }, 255);
            p.rr(img, circle(knob, 9.0), pal["on_primary"], 255);
        } else {
            p.rr(img, frame, grey, if disabled { 90 } else { 200 });
            let inner = rect(x + 2.0, cy - h / 2.0 + 2.0, x + w - 2.0, cy + h / 2.0 - 2.0, h / 2.0 - 2.0);
            p.rr(img, inner, pal["surface_highest"], 255);
            p.rr(img, circle(knob, 6.0), grey, 255);
        }
    }
