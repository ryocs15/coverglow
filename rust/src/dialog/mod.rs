//! Normal windows with a title bar. Their content is one picture, drawn in the widget's design.

pub mod alarm;

use crate::draw::image::Rgba;
use crate::draw::painter::{Painter, Shape, Style, Ui};
use crate::draw::text::{Anchor, FontDirs, TextFont, Weight};
use crate::num::py_round;
use crate::palette::{Palette, Rgb as Color, mix};
use crate::widget::card::Card;
use crate::widget::{Background, Look};

/// x0, y0, x1, y1 in the window, physical pixels.
type Area = [i32; 4];

fn inside([x0, y0, x1, y1]: Area, x: i32, y: i32) -> bool {
    (x0..x1).contains(&x) && (y0..y1).contains(&y)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonKind {
    /// The one that is meant to be clicked.
    Filled,
    Text,
    /// Text, a little smaller.
    Small,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonState {
    Normal,
    /// Under the mouse, or reached with Tab.
    Hot,
    Pressed,
}

/// What every dialog draws with.
struct Kit {
    ui: Ui,
    /// Physical pixels per logical one.
    s: f64,
    pal: Palette,
    /// The window's colour.
    back: Color,
    painter: Painter,
    button: TextFont,
    small: TextFont,
}

impl Kit {
    fn new(look: &Look, s: f64, pal: Palette, dirs: &FontDirs) -> Kit {
        let ui = look.ui;
        let mut painter = Painter::new(Style::new(ui, s));
        // the window is solid whatever the widget's background is
        let solid = Look { background: Background::Solid, ..*look };
        Card { look: &solid, pal: &pal, behind: None }.prepare(&mut painter);
        let font = |px| TextFont::new(dirs, ui, Weight::Semibold, px, s);
        let back = pal[if ui == Ui::Shadcn { "surface" } else { "surface_high" }];
        Kit { ui, s, pal, back, painter, button: font(13.0), small: font(12.0) }
    }

    /// Height of a line of text as Windows lays it out; Poppins gets more room than it says.
    fn high(&self, f: &TextFont) -> i32 {
        let own = f.asc + f.desc;
        if self.ui == Ui::Neu { own * 5 / 4 } else { own }
    }

    fn px(&self, v: f64) -> i32 {
        py_round(v * self.s) as i32
    }

    /// Room around a button for its shadow.
    fn shadow(&self, kind: ButtonKind) -> i32 {
        if self.ui == Ui::Neu && kind == ButtonKind::Filled { self.px(5.0) } else { 0 }
    }

    fn button_size(&mut self, text: &str, kind: ButtonKind) -> (i32, i32) {
        let small = kind == ButtonKind::Small;
        let (font, high, pad) = if small { (&mut self.small, 32.0, 14.0) } else { (&mut self.button, 40.0, 22.0) };
        let w = py_round(font.length(text) + 2.0 * pad * self.s) as i32;
        let room = 2 * self.shadow(kind);
        (w + room, self.px(high) + room)
    }

    fn draw_button(&mut self, img: &mut Rgba, area: Area, text: &str, kind: ButtonKind, state: ButtonState) {
        let (neu, filled) = (self.ui == Ui::Neu, kind == ButtonKind::Filled);
        let (fill, ink) = match (filled, neu) {
            (true, true) => (self.pal["primary_container"], self.pal["on_primary_container"]),
            (true, false) => (self.pal["primary"], self.pal["on_primary"]),
            _ => (self.back, self.pal["primary"]),
        };
        let tint: f64 = match state {
            ButtonState::Normal => 0.0,
            ButtonState::Hot => 0.08,
            ButtonState::Pressed => 0.14,
        };
        let room = self.shadow(kind);
        let [x0, y0, x1, y1] = area;
        let [x0, y0, x1, y1] = [x0 + room, y0 + room, x1 - room, y1 - room].map(f64::from);
        let r = if self.ui == Ui::Shadcn { 8.0 * self.s } else { (y1 - y0) / 2.0 };
        let shape = Shape::rect(x0, y0, x1, y1, r);
        if filled && neu {
            self.painter.neu_btn(img, shape, mix(fill, ink, tint.min(0.08)), state == ButtonState::Pressed);
        } else if filled || tint > 0.0 {
            self.painter.rr(img, shape, mix(fill, ink, tint), 255);
        }
        let font = if kind == ButtonKind::Small { &mut self.small } else { &mut self.button };
        let [r, g, b] = ink;
        font.draw(img, (x0 + x1) / 2.0, (y0 + y1) / 2.0, text, [r, g, b, 255], Anchor::MM);
    }
}
