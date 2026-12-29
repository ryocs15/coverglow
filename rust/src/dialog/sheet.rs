//! The things on a dialog window: texts, buttons, links, pictures and places for the keyboard. It
//! knows where they are and which one the mouse or the keyboard is on.

use super::{Area, Button, ButtonState, Kit, Type, inside};
use crate::draw::image::Rgba;
use crate::draw::text::{Anchor, wrap_text};
use crate::palette::Rgb as Color;
use crate::win::window::{Event, Key};
use std::rc::Rc;

/// Distance of the content from the window's edges, in pixels of the screen.
pub const PAD: (i32, i32) = (24, 20);
/// Room above, below and beside a text.
pub const ROOM: i32 = 3;

/// Where Tab stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop<A> {
    Field,
    /// Something that moves with the arrow keys.
    Table,
    Act(A),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetEvent<A> {
    Nothing,
    Redraw,
    Chosen(A),
    /// Enter in the text field.
    Submit,
    Close,
}

enum What<A> {
    Text { lines: Vec<String>, font: Type, ink: Color },
    /// In the accent colour while the mouse is on it.
    Link { to: A, lines: Vec<String>, font: Type, ink: Color },
    Button { to: A, text: String, kind: Button },
    Picture(Rc<Rgba>),
    /// From one edge to the other.
    Line,
}

pub struct Sheet<A> {
    items: Vec<(Area, What<A>)>,
    stops: Vec<Stop<A>>,
    /// Top left corner and logical width of the box around the text field.
    field: Option<((i32, i32), f64)>,
    pub size: (usize, usize),
    hover: Option<A>,
    pressed: Option<A>,
    pub focus: Option<Stop<A>>,
    /// The window itself has the keyboard, so the field shows that it has it.
    field_lit: bool,
}

impl<A: Copy + PartialEq> Default for Sheet<A> {
    fn default() -> Self {
        Sheet {
            items: Vec::new(),
            stops: Vec::new(),
            field: None,
            size: (0, 0),
            hover: None,
            pressed: None,
            focus: None,
            field_lit: false,
        }
    }
}

/// Cut into lines at line breaks, and where it is wider than wrap.
fn lines(kit: &mut Kit, text: &str, font: Type, wrap: Option<i32>) -> Vec<String> {
    match wrap {
        None => text.split('\n').map(String::from).collect(),
        Some(w) => text.split('\n').flat_map(|l| wrap_text(l, kit.font(font), w as f64, usize::MAX)).collect(),
    }
}

impl<A: Copy + PartialEq> Sheet<A> {
    /// Take everything off, to lay it out anew; the mouse and the keyboard stay where they are.
    pub fn clear(&mut self) {
        self.items.clear();
        self.stops.clear();
        self.field = None;
    }

    fn put_lines(&mut self, kit: &mut Kit, (x, y): (i32, i32), n: Vec<String>, font: Type, what: impl FnOnce(Vec<String>) -> What<A>) -> (i32, i32) {
        let widest = n.iter().map(|l| kit.font(font).length(l)).fold(0.0, f64::max);
        let (w, h) = (widest.round() as i32 + 2 * ROOM, kit.line(font) * n.len() as i32 + 2 * ROOM);
        self.items.push(([x, y, x + w, y + h], what(n)));
        (w, h)
    }

    /// Its size, with the room around it. wrap: the widest line.
    pub fn text(&mut self, kit: &mut Kit, at: (i32, i32), text: &str, font: Type, ink: Color, wrap: Option<i32>) -> (i32, i32) {
        let n = lines(kit, text, font, wrap);
        self.put_lines(kit, at, n, font, |lines| What::Text { lines, font, ink })
    }

    pub fn link(&mut self, kit: &mut Kit, at: (i32, i32), text: &str, (font, ink): (Type, Color), wrap: i32, to: A) -> (i32, i32) {
        let n = lines(kit, text, font, Some(wrap));
        self.put_lines(kit, at, n, font, |lines| What::Link { to, lines, font, ink })
    }

    pub fn button(&mut self, kit: &mut Kit, (x, y): (i32, i32), text: &str, kind: Button, to: A) -> (i32, i32) {
        let (w, h) = kit.button_size(text, kind);
        self.items.push(([x, y, x + w, y + h], What::Button { to, text: text.into(), kind }));
        self.stops.push(Stop::Act(to));
        (w, h)
    }

    /// Buttons from the right edge to the left, `gap` between them, in the middle of the highest;
    /// returns their size together.
    pub fn buttons_from_right(&mut self, kit: &mut Kit, (right, y): (i32, i32), gap: i32, all: &[(&str, Button, A)]) -> (i32, i32) {
        let high = all.iter().map(|(text, kind, _)| kit.button_size(text, *kind).1).max().unwrap_or(0);
        let mut x = right;
        for (i, (text, kind, to)) in all.iter().enumerate() {
            let (w, h) = kit.button_size(text, *kind);
            x -= w + if i > 0 { gap } else { 0 };
            self.button(kit, (x, y + (high - h) / 2), text, *kind, *to);
        }
        (right - x, high)
    }

    /// The last row, from y on: a text at the left (and its widest line), buttons at the right. `wide` is
    /// the width of everything above; the window gets its size.
    pub fn footer(&mut self, kit: &mut Kit, y: i32, wide: i32, (status, wrap): (&str, Option<i32>), gap: i32, buttons: &[(&str, Button, A)]) {
        let n = self.items.len();
        let (status_w, status_h) = self.text(kit, (PAD.0, y), status, (9, false), kit.pal["on_surface_variant"], wrap);
        let sizes: Vec<_> = buttons.iter().map(|(text, kind, _)| kit.button_size(text, *kind)).collect();
        let buttons_w = sizes.iter().map(|s| s.0 + gap).sum::<i32>();
        let buttons_h = sizes.iter().map(|s| s.1).max().unwrap_or(0);
        let (wide, high) = (wide.max(status_w + buttons_w), buttons_h.max(status_h));
        for v in [1, 3] {
            self.items[n].0[v] += (high - status_h) / 2;
        }
        self.buttons_from_right(kit, (PAD.0 + wide, y + (high - buttons_h) / 2), gap, buttons);
        self.size = ((wide + 2 * PAD.0) as usize, (y + high + PAD.1) as usize);
    }

    pub fn line(&mut self, y: i32) {
        self.items.push(([PAD.0, y, PAD.0, y + 1], What::Line));
    }

    pub fn picture(&mut self, (x, y): (i32, i32), img: Rc<Rgba>) {
        self.items.push(([x, y, x + img.w as i32, y + img.h as i32], What::Picture(img)));
    }

    /// The box of the text field; returns its size.
    pub fn field(&mut self, kit: &Kit, at: (i32, i32), width: f64) -> (i32, i32) {
        self.field = Some((at, width));
        self.stops.push(Stop::Field);
        (kit.px(width), kit.px(44.0))
    }

    pub fn stop(&mut self, stop: Stop<A>) {
        self.stops.push(stop);
    }

    pub fn draw(&self, kit: &mut Kit) -> Rgba {
        let ink = |[r, g, b]: Color| [r, g, b, 255];
        let mut img = Rgba::new(self.size.0, self.size.1, ink(kit.back));
        if let Some(((x, y), width)) = self.field {
            img.composite(&kit.field_picture(width, self.field_lit), x, y);
        }
        for (area, what) in &self.items {
            let [x, y, ..] = *area;
            let mut write = |kit: &mut Kit, lines: &[String], font: Type, color: Color| {
                let high = kit.line(font);
                for (i, line) in lines.iter().enumerate() {
                    let middle = (y + ROOM) as f64 + high as f64 * (i as f64 + 0.5);
                    kit.font(font).draw(&mut img, (x + ROOM) as f64, middle, line, ink(color), Anchor::LM);
                }
            };
            match what {
                What::Text { lines, font, ink } => write(kit, lines, *font, *ink),
                What::Link { to, lines, font, ink } => {
                    let color = if self.hover == Some(*to) { kit.pal["primary"] } else { *ink };
                    write(kit, lines, *font, color);
                }
                What::Button { to, text, kind } => {
                    let hot = self.hover == Some(*to) || self.focus == Some(Stop::Act(*to));
                    let state = match self.pressed {
                        Some(p) if p == *to => ButtonState::Pressed,
                        _ if hot => ButtonState::Hot,
                        _ => ButtonState::Normal,
                    };
                    kit.draw_button(&mut img, *area, text, *kind, state);
                }
                What::Picture(p) => img.composite(p, x, y),
                What::Line => img.paste(&Rgba::new((self.size.0 as i32 - 2 * x).max(0) as usize, 1, ink(kit.line_ink)), x, y),
            }
        }
        img
    }

    fn found(&self, x: i32, y: i32) -> Option<(A, bool)> {
        self.items.iter().filter(|(area, _)| inside(*area, x, y)).find_map(|(_, what)| match what {
            What::Link { to, .. } => Some((*to, false)),
            What::Button { to, .. } => Some((*to, true)),
            _ => None,
        })
    }

    /// What is clickable here.
    pub fn at(&self, x: i32, y: i32) -> Option<A> {
        self.found(x, y).map(|(to, _)| to)
    }

    /// The middle of something clickable (tests).
    pub fn place_of(&self, to: A) -> Option<(i32, i32)> {
        self.items.iter().find_map(|(area, what)| match what {
            What::Link { to: t, .. } | What::Button { to: t, .. } if *t == to => {
                Some(((area[0] + area[2]) / 2, (area[1] + area[3]) / 2))
            }
            _ => None,
        })
    }

    /// The middle of the first button or link with this text (tests).
    pub fn place_of_text(&self, wanted: &str) -> Option<(i32, i32)> {
        self.items.iter().find_map(|(area, what)| {
            let same = match what {
                What::Link { lines, .. } => lines.join(" ") == wanted,
                What::Button { text, .. } => text == wanted,
                _ => false,
            };
            same.then_some(((area[0] + area[2]) / 2, (area[1] + area[3]) / 2))
        })
    }

    pub fn in_field(&self) -> bool {
        self.focus == Some(Stop::Field)
    }

    /// Every text, line by line (tests).
    pub fn texts(&self) -> Vec<&str> {
        let all = self.items.iter().flat_map(|(_, what)| match what {
            What::Text { lines, .. } | What::Link { lines, .. } => &lines[..],
            What::Button { text, .. } => std::slice::from_ref(text),
            What::Picture(_) | What::Line => &[],
        });
        all.map(String::as_str).collect()
    }

    /// Does anything stick out of the window or its edges? (tests)
    pub fn sticks_out(&self) -> bool {
        let (w, h) = (self.size.0 as i32 - PAD.0, self.size.1 as i32 - PAD.1);
        self.items.iter().any(|([x0, y0, x1, y1], _)| *x0 < PAD.0 || *y0 < PAD.1 || *x1 > w || *y1 > h)
    }

    fn redraw_if(changed: bool) -> SheetEvent<A> {
        if changed { SheetEvent::Redraw } else { SheetEvent::Nothing }
    }

    fn set_hover(&mut self, to: Option<A>) -> SheetEvent<A> {
        Self::redraw_if(std::mem::replace(&mut self.hover, to) != to)
    }

    pub fn event(&mut self, e: Event) -> SheetEvent<A> {
        match e {
            Event::Move { x, y, .. } => self.set_hover(self.at(x, y)),
            Event::Leave => self.set_hover(None),
            // a fast second click counts as another one
            Event::Press { x, y, .. } | Event::DoubleClick { x, y, .. } => match self.found(x, y) {
                Some((to, false)) => SheetEvent::Chosen(to),
                found => {
                    self.pressed = found.map(|(to, _)| to);
                    Self::redraw_if(found.is_some())
                }
            },
            Event::Release { x, y } => match self.pressed.take() {
                Some(to) if self.at(x, y) == Some(to) => SheetEvent::Chosen(to),
                was => Self::redraw_if(was.is_some()),
            },
            Event::LostMouse => Self::redraw_if(self.pressed.take().is_some()),
            Event::FieldFocus(on) => {
                self.field_lit = on;
                if on {
                    self.focus = Some(Stop::Field);
                }
                SheetEvent::Redraw
            }
            Event::Key(Key::Tab { back }) if !self.stops.is_empty() => {
                let n = self.stops.len();
                let now = self.focus.and_then(|f| self.stops.iter().position(|s| *s == f));
                self.focus = Some(self.stops[match now {
                    None => if back { n - 1 } else { 0 },
                    Some(i) => (i + if back { n - 1 } else { 1 }) % n,
                }]);
                SheetEvent::Redraw
            }
            Event::Key(Key::Enter) if self.focus == Some(Stop::Field) => SheetEvent::Submit,
            Event::Key(Key::Enter | Key::Space) => match self.focus {
                Some(Stop::Act(to)) => SheetEvent::Chosen(to),
                _ => SheetEvent::Nothing,
            },
            Event::Key(Key::Escape) | Event::Close => SheetEvent::Close,
            Event::Paint => SheetEvent::Redraw,
            _ => SheetEvent::Nothing,
        }
    }
}
