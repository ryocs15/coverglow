//! Normal windows with a title bar. Their content is one picture, drawn in the widget's design.

pub mod alarm;
pub mod connect;
pub mod history;
pub mod recap;
pub mod search;
pub mod sheet;
pub mod song;

use crate::draw::image::Rgba;
use crate::draw::painter::{Painter, Shape, Style, Ui};
use crate::draw::text::{Anchor, FontDirs, TextFont, Weight};
use crate::num::py_round;
use crate::palette::{Palette, Rgb as Color, mix};
use crate::win::dialog::line_height;
use crate::win::window::Event;
use std::collections::HashMap;
use crate::widget::card::Card;
use crate::widget::{Background, Hit, Look};

/// x0, y0, x1, y1 in the window, physical pixels.
pub type Area = [i32; 4];

fn inside([x0, y0, x1, y1]: Area, x: i32, y: i32) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

/// One window of each kind can be open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Alarm,
    Connect,
    Recap,
    Search,
    Song,
    History,
}

/// What only the app can do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// "07:30"
    SaveAlarm { on: bool, time: String },
    /// With this Client ID.
    Connect(String),
    CopyRedirect,
    /// Open Spotify's page for developers.
    Dashboard,
    CopyRecap,
    SaveRecap,
    Search(String),
    /// Play this song, or add it to the queue.
    PlaySong(String),
    QueueSong(String),
    /// Show it in Spotify, or this page if there is no Spotify.
    Show { uri: String, web: Option<String> },
    /// The playing song's artist or album.
    OpenPage(Hit),
    CopyLink(String),
    SearchSpotify(String),
    /// The history's index is old by now.
    RenewIndex,
    /// Go on in the connect window.
    Reconnect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Redraw,
    Close,
    Do(Deed),
}

/// Where Windows' own text field goes, and how it looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub area: Area,
    pub font: FieldFont,
    /// Physical pixels.
    pub font_size: i32,
    pub ink: Color,
    pub back: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldFont {
    Text(Ui),
    Mono,
}

/// The size of its picture is the size of the window.
pub trait Dialog {
    fn title(&self) -> String;
    /// Of the window and of the text on it.
    fn colors(&self) -> (Color, Color);
    fn draw(&mut self) -> Rgba;
    /// Is there something clickable?
    fn hand(&self, x: i32, y: i32) -> bool;
    fn event(&mut self, e: Event, now: f64) -> Outcome;
    fn field(&self) -> Option<Field> {
        None
    }
    /// The text field has the keyboard.
    fn in_field(&self) -> bool {
        false
    }
    /// What is in the text field.
    fn set_text(&mut self, _text: String) {}
    /// When wake() wants to be called next.
    fn due(&self) -> Option<f64> {
        None
    }
    fn wake(&mut self, _now: f64) -> Outcome {
        Outcome::Nothing
    }
    /// Every text on it, line by line (tests).
    fn texts(&self) -> Vec<&str> {
        Vec::new()
    }
    /// The middle of a button or link with this text (tests).
    fn place_of(&self, _text: &str) -> Option<(i32, i32)> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one that is meant to be clicked.
    Filled,
    Tonal,
    Text,
}

/// Its kind, and whether it is a small one.
pub type Button = (ButtonKind, bool);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonState {
    Normal,
    /// Under the mouse, or reached with Tab.
    Hot,
    Pressed,
}

/// Size in points (96 / 72 pixels), and whether it is semibold.
pub type Type = (u32, bool);

/// What every dialog draws with.
pub struct Kit {
    pub ui: Ui,
    /// Physical pixels per logical one.
    pub s: f64,
    pub pal: Palette,
    /// The window's colour, and that of a line on it.
    pub back: Color,
    line_ink: Color,
    painter: Painter,
    button: TextFont,
    small: TextFont,
    dirs: FontDirs,
    fonts: HashMap<Type, TextFont>,
    lines: HashMap<u32, i32>,
}

impl Kit {
    pub fn new(look: &Look, s: f64, pal: Palette) -> Kit {
        let (ui, dirs) = (look.ui, FontDirs::system());
        let mut painter = Painter::new(Style::new(ui, s));
        // the window is solid whatever the widget's background is
        let solid = Look { background: Background::Solid, ..*look };
        Card { look: &solid, pal: &pal, behind: None }.prepare(&mut painter);
        let font = |px| TextFont::new(&dirs, ui, Weight::Semibold, px, s);
        let back = pal[if ui == Ui::Shadcn { "surface" } else { "surface_high" }];
        let line_ink = pal[if ui == Ui::Shadcn { "border" } else { "surface_highest" }];
        let (button, small) = (font(13.0), font(12.0));
        Kit { ui, s, pal, back, line_ink, painter, button, small, dirs, fonts: HashMap::new(), lines: HashMap::new() }
    }

    pub fn font(&mut self, font: Type) -> &mut TextFont {
        let (points, bold) = font;
        let weight = if bold { Weight::Semibold } else { Weight::Regular };
        let new = || TextFont::new(&self.dirs, self.ui, weight, points as f64 * 96.0 / 72.0, self.s);
        self.fonts.entry(font).or_insert_with(new)
    }

    /// Height of a line of text as Windows lays it out.
    pub fn line(&mut self, (points, _): Type) -> i32 {
        let (ui, size) = (self.ui, self.px(points as f64 * 96.0 / 72.0));
        *self.lines.entry(points).or_insert_with(|| line_height(FieldFont::Text(ui), size))
    }

    pub fn px(&self, v: f64) -> i32 {
        py_round(v * self.s) as i32
    }

    /// Room around a button for its shadow.
    fn shadow(&self, kind: ButtonKind) -> i32 {
        if self.ui == Ui::Neu && kind != ButtonKind::Text { self.px(5.0) } else { 0 }
    }

    pub fn button_size(&mut self, text: &str, (kind, small): Button) -> (i32, i32) {
        let (font, high, pad) = if small { (&mut self.small, 32.0, 14.0) } else { (&mut self.button, 40.0, 22.0) };
        let w = py_round(font.length(text) + 2.0 * pad * self.s) as i32;
        let room = 2 * self.shadow(kind);
        (w + room, self.px(high) + room)
    }

    pub fn button_picture(&mut self, text: &str, (kind, small): Button, state: ButtonState) -> Rgba {
        let (w, h) = self.button_size(text, (kind, small));
        let mut img = Rgba::new(w as usize, h as usize, [0; 4]);
        let raised = self.ui == Ui::Neu && kind != ButtonKind::Text;
        let bordered = self.ui == Ui::Shadcn && kind == ButtonKind::Tonal;
        let (fill, ink) = match kind {
            ButtonKind::Filled if raised => ("primary_container", "on_primary_container"),
            ButtonKind::Filled => ("primary", "on_primary"),
            ButtonKind::Tonal if bordered => ("surface", "on_surface"),
            ButtonKind::Tonal => ("secondary_container", "on_secondary_container"),
            ButtonKind::Text => ("", "primary"),
        };
        let fill = self.pal.get(fill).copied().unwrap_or(self.back);
        let ink = self.pal[ink];
        let tint: f64 = match state {
            ButtonState::Normal => 0.0,
            ButtonState::Hot => 0.08,
            ButtonState::Pressed => 0.14,
        };
        let room = self.shadow(kind) as f64;
        let (x1, y1) = (w as f64 - room, h as f64 - room);
        let r = if self.ui == Ui::Shadcn { 8.0 * self.s } else { (y1 - room) / 2.0 };
        let shape = Shape::rect(room, room, x1, y1, r);
        if raised {
            let [r, g, b] = self.back;
            img = Rgba::new(img.w, img.h, [r, g, b, 255]);
            self.painter.neu_btn(&mut img, shape, mix(fill, ink, tint.min(0.08)), state == ButtonState::Pressed);
        } else if bordered {
            self.painter.rr(&mut img, shape, self.pal["border"], 255);
            self.painter.rr(&mut img, Shape::rect(1.0, 1.0, x1 - 1.0, y1 - 1.0, r - 1.0), mix(fill, ink, tint), 255);
        } else if kind != ButtonKind::Text || tint > 0.0 {
            self.painter.rr(&mut img, shape, mix(fill, ink, tint), 255);
        }
        let font = if small { &mut self.small } else { &mut self.button };
        let [r, g, b] = ink;
        font.draw(&mut img, w as f64 / 2.0, h as f64 / 2.0, text, [r, g, b, 255], Anchor::MM);
        img
    }

    fn draw_button(&mut self, img: &mut Rgba, [x0, y0, ..]: Area, text: &str, button: Button, state: ButtonState) {
        img.composite(&self.button_picture(text, button, state), x0, y0);
    }

    /// The colour behind the text in a field.
    fn field_back(&self) -> Color {
        if self.ui == Ui::Shadcn { self.back } else { self.pal["surface_highest"] }
    }

    /// The rounded box around a text field; width: logical pixels.
    pub fn field_picture(&mut self, width: f64, focus: bool) -> Rgba {
        let (w, h) = (self.px(width), self.px(44.0));
        let mut img = Rgba::new(w as usize, h as usize, [0; 4]);
        let edge = match self.ui {
            _ if focus => self.pal["primary"],
            Ui::Shadcn => self.pal["border"],
            Ui::Neu => mix(self.back, [0; 3], 0.35),
            Ui::Material => self.pal["outline"],
        };
        let (w, h, b) = (w as f64, h as f64, if focus { 2.0 } else { 1.0 });
        let r = if self.ui == Ui::Shadcn { 8.0 * self.s } else { h / 2.0 };
        self.painter.rr(&mut img, Shape::rect(0.0, 0.0, w, h, r), edge, 255);
        self.painter.rr(&mut img, Shape::rect(b, b, w - b, h - b, r - b), self.field_back(), 255);
        img
    }

    /// The field in a box at x, y.
    pub fn field(&self, (x, y): (i32, i32), width: f64, mono: bool) -> Field {
        let pad = if self.ui == Ui::Shadcn { self.px(12.0) } else { self.px(18.0) };
        let area = [x + pad, y, x + self.px(width) - pad, y + self.px(44.0)];
        let (font, points) = if mono { (FieldFont::Mono, 11.0) } else { (FieldFont::Text(self.ui), 12.0) };
        Field { area, font, font_size: self.px(points * 96.0 / 72.0), ink: self.pal["on_surface"], back: self.field_back() }
    }
}
