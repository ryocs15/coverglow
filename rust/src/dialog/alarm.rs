//! The alarm's time: two numbers with arrows, a switch and Save.

use super::{Area, Button, ButtonKind, ButtonState, Deed, Dialog, Kit, Outcome, Type, inside};
use crate::draw::image::Rgba;
use crate::draw::text::Anchor;
use crate::lang::{Lang, t_in};
use crate::menu::panel::switch;
use crate::palette::{Palette, Rgb as Color};
use crate::widget::Look;
use crate::win::window::{Event, Key};

/// Distance of the content from the window's edges, in pixels of the screen.
const PAD: (i32, i32) = (24, 20);
/// Room above, below and beside a text.
const ROOM: i32 = 3;
const HOURS_MINUTES: [u32; 2] = [24, 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Hour (0) or minute (1), and by how much.
    Step(usize, i32),
    Switch,
    Close,
    Save,
}

const TITLE: Type = (15, true);
const TEXT: Type = (9, false);
const DIGITS: Type = (28, true);
const LABEL: Type = (10, false);

pub struct AlarmDialog {
    kit: Kit,
    lang: Lang,
    pub size: (usize, usize),
    /// Everything clickable; those before `Switch` and after it are buttons.
    spots: Vec<(Spot, Area)>,
    /// Hour and minute with their arrows (the wheel works there) and the box of the digits.
    pickers: [(Area, Area); 2],
    lines: Vec<(String, i32)>,
    time: [u32; 2],
    on: bool,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    /// Reached with Tab: an index into BUTTONS.
    focus: Option<usize>,
}

/// In the order of Tab.
const BUTTONS: [Spot; 6] =
    [Spot::Step(0, 1), Spot::Step(0, -1), Spot::Step(1, 1), Spot::Step(1, -1), Spot::Save, Spot::Close];

fn parse(time: &str) -> [u32; 2] {
    let read = || {
        let (h, m) = time.split_once(':')?;
        Some([h.trim().parse::<u32>().ok()? % 24, m.trim().parse::<u32>().ok()? % 60])
    };
    read().unwrap_or([8, 0])
}

fn kind(spot: Spot) -> Button {
    match spot {
        Spot::Save => (ButtonKind::Filled, false),
        spot => (ButtonKind::Text, matches!(spot, Spot::Step(..))),
    }
}

impl AlarmDialog {
    /// s: physical pixels per logical one; time: "08:00".
    pub fn new(look: &Look, pal: Palette, s: f64, time: &str) -> AlarmDialog {
        let lang = look.lang;
        let mut d = AlarmDialog {
            kit: Kit::new(look, s, pal),
            lang,
            size: (0, 0),
            spots: Vec::new(),
            pickers: Default::default(),
            lines: t_in(lang, "al_text", &[]).split('\n').map(|l| (l.to_string(), 0)).collect(),
            time: parse(time),
            on: true,
            hover: None,
            pressed: None,
            focus: None,
        };
        d.lay_out();
        d
    }

    fn name(&self, spot: Spot) -> String {
        match spot {
            Spot::Step(_, by) => if by > 0 { "▲" } else { "▼" }.into(),
            Spot::Switch => t_in(self.lang, "al_on", &[]),
            Spot::Close => t_in(self.lang, "dlg_close", &[]),
            Spot::Save => t_in(self.lang, "al_save", &[]),
        }
    }

    fn lay_out(&mut self) {
        let (left, top) = PAD;
        let mut y = top + self.kit.line(TITLE) + 2 * ROOM + 4 + ROOM;
        let mut wide = 0.0f64;
        let line_h = self.kit.line(TEXT);
        for (line, at) in &mut self.lines {
            *at = y;
            y += line_h;
            wide = wide.max(self.kit.font(TEXT).length(line));
        }
        y += ROOM + 12;

        let digits_w = (3.0 * self.kit.font(DIGITS).length("0")).round() as i32 + 2 * ROOM;
        let digits_h = self.kit.line(DIGITS) + 12;
        let colon = self.kit.font(DIGITS).length(":").round() as i32 + 2 * ROOM + 16;
        let (w, h) = self.kit.button_size("▲", kind(Spot::Step(0, 1)));
        for i in 0..2 {
            let x = left + i as i32 * (digits_w + colon);
            let arrow = x + (digits_w - w) / 2;
            let digits = [x, y + h + 2, x + digits_w, y + h + 2 + digits_h];
            let down = digits[3] + 2;
            self.spots.push((Spot::Step(i, 1), [arrow, y, arrow + w, y + h]));
            self.spots.push((Spot::Step(i, -1), [arrow, down, arrow + w, down + h]));
            self.pickers[i] = ([x, y, x + digits_w, down + h], digits);
        }
        y = self.pickers[0].0[3] + 14;

        let name = self.name(Spot::Switch);
        let label = self.kit.font(LABEL).length(&name).round() as i32 + 2 * ROOM;
        let h = self.kit.px(28.0).max(self.kit.line(LABEL) + 2 * ROOM);
        self.spots.push((Spot::Switch, [left, y, left + self.kit.px(46.0) + 8 + label, y + h]));
        y += h + 16;

        let (save, close) = (self.name(Spot::Save), self.name(Spot::Close));
        let (sw, sh) = self.kit.button_size(&save, kind(Spot::Save));
        let (cw, ch) = self.kit.button_size(&close, kind(Spot::Close));
        let right = left + (wide.round() as i32 + 2 * ROOM).max(sw + cw + 8);
        self.spots.push((Spot::Save, [right - sw, y, right, y + sh]));
        let (x, down) = (right - sw - 4 - cw, y + (sh - ch) / 2);
        self.spots.push((Spot::Close, [x, down, x + cw, down + ch]));
        self.size = ((right + left) as usize, (y + sh + top) as usize);
    }

    pub fn title(&self) -> String {
        t_in(self.lang, "al_title", &[])
    }

    /// Of the window and of the text on it.
    pub fn colors(&self) -> (Color, Color) {
        (self.kit.back, self.kit.pal["on_surface"])
    }

    pub fn draw(&mut self) -> Rgba {
        let ink = |[r, g, b]: Color| [r, g, b, 255];
        let mut img = Rgba::new(self.size.0, self.size.1, ink(self.kit.back));
        let (on, dim) = (ink(self.kit.pal["on_surface"]), ink(self.kit.pal["on_surface_variant"]));
        let x = (PAD.0 + ROOM) as f64;
        let y = (PAD.1 + ROOM) as f64 + self.kit.line(TITLE) as f64 / 2.0;
        let title = self.title();
        self.kit.font(TITLE).draw(&mut img, x, y, &title, on, Anchor::LM);
        let half = self.kit.line(TEXT) as f64 / 2.0;
        for (line, top) in &self.lines {
            let y = *top as f64 + half;
            self.kit.font(TEXT).draw(&mut img, x, y, line, dim, Anchor::LM);
        }

        let center = |[x0, y0, x1, y1]: Area| ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
        let (behind, digit) = (self.kit.pal["secondary_container"], self.kit.pal["on_secondary_container"]);
        for (i, (_, area)) in self.pickers.into_iter().enumerate() {
            let [x0, y0, x1, y1] = area;
            img.paste(&Rgba::new((x1 - x0) as usize, (y1 - y0) as usize, ink(behind)), x0, y0);
            let (x, y) = center(area);
            self.kit.font(DIGITS).draw(&mut img, x, y, &format!("{:02}", self.time[i]), ink(digit), Anchor::MM);
        }
        let ([_, y0, x0, y1], [x1, ..]) = (self.pickers[0].1, self.pickers[1].1);
        let (x, y) = center([x0, y0, x1, y1]);
        self.kit.font(DIGITS).draw(&mut img, x, y, ":", on, Anchor::MM);

        for (spot, area) in self.spots.clone() {
            let name = self.name(spot);
            if spot == Spot::Switch {
                let (s, y) = (self.kit.s, center(area).1);
                let at = (area[0] as f64 / s + 3.0, y / s);
                switch(&mut self.kit.painter, &mut img, &self.kit.pal, s, at, self.on, false);
                let x = area[0] + self.kit.px(46.0) + 8 + ROOM;
                self.kit.font(LABEL).draw(&mut img, x as f64, y, &name, on, Anchor::LM);
                continue;
            }
            let hot = self.hover == Some(spot) || self.focus.is_some_and(|i| BUTTONS[i] == spot);
            let state = match self.pressed {
                Some(p) if p == spot => ButtonState::Pressed,
                _ if hot => ButtonState::Hot,
                _ => ButtonState::Normal,
            };
            self.kit.draw_button(&mut img, area, &name, kind(spot), state);
        }
        img
    }

    /// What is clickable here.
    pub fn at(&self, x: i32, y: i32) -> Option<Spot> {
        self.spots.iter().find(|(_, area)| inside(*area, x, y)).map(|(spot, _)| *spot)
    }

    /// The middle of something clickable (tests).
    pub fn place_of(&self, spot: Spot) -> Option<(i32, i32)> {
        let (_, [x0, y0, x1, y1]) = self.spots.iter().find(|(s, _)| *s == spot)?;
        Some(((x0 + x1) / 2, (y0 + y1) / 2))
    }

    fn turn(&mut self, which: usize, by: i32) -> Outcome {
        let all = HOURS_MINUTES[which] as i32;
        self.time[which] = (self.time[which] as i32 + by).rem_euclid(all) as u32;
        Outcome::Redraw
    }

    fn do_it(&mut self, spot: Spot) -> Outcome {
        match spot {
            Spot::Step(which, by) => self.turn(which, by),
            Spot::Switch => {
                self.on = !self.on;
                Outcome::Redraw
            }
            Spot::Close => Outcome::Close,
            Spot::Save => {
                let time = format!("{:02}:{:02}", self.time[0], self.time[1]);
                Outcome::Do(Deed::SaveAlarm { on: self.on, time })
            }
        }
    }

    fn hover(&mut self, spot: Option<Spot>) -> Outcome {
        if std::mem::replace(&mut self.hover, spot) == spot { Outcome::Nothing } else { Outcome::Redraw }
    }

    pub fn event(&mut self, e: Event) -> Outcome {
        match e {
            Event::Move { x, y, .. } => self.hover(self.at(x, y)),
            Event::Leave => self.hover(None),
            // a fast second click counts as another one
            Event::Press { x, y, .. } | Event::DoubleClick { x, y, .. } => match self.at(x, y) {
                Some(Spot::Switch) => self.do_it(Spot::Switch),
                spot => {
                    self.pressed = spot;
                    Outcome::Redraw
                }
            },
            Event::Release { x, y } => match self.pressed.take() {
                Some(spot) if self.at(x, y) == Some(spot) => self.do_it(spot),
                _ => Outcome::Redraw,
            },
            Event::LostMouse => {
                self.pressed = None;
                Outcome::Redraw
            }
            Event::Wheel { x, y, up, .. } => {
                match self.pickers.iter().position(|(area, _)| inside(*area, x, y)) {
                    Some(which) => self.turn(which, if up { 1 } else { -1 }),
                    None => Outcome::Nothing,
                }
            }
            Event::Key(Key::Tab { back }) => {
                let n = BUTTONS.len();
                self.focus = Some(match self.focus {
                    None => if back { n - 1 } else { 0 },
                    Some(i) => (i + if back { n - 1 } else { 1 }) % n,
                });
                Outcome::Redraw
            }
            Event::Key(Key::Enter | Key::Space) => match self.focus {
                Some(i) => self.do_it(BUTTONS[i]),
                None => Outcome::Nothing,
            },
            Event::Key(Key::Escape) | Event::Close => Outcome::Close,
            Event::Paint => Outcome::Redraw,
            _ => Outcome::Nothing,
        }
    }
}

impl Dialog for AlarmDialog {
    fn title(&self) -> String {
        self.title()
    }
    fn colors(&self) -> (Color, Color) {
        self.colors()
    }
    fn draw(&mut self) -> Rgba {
        self.draw()
    }
    fn hand(&self, x: i32, y: i32) -> bool {
        self.at(x, y).is_some()
    }
    fn event(&mut self, e: Event, _now: f64) -> Outcome {
        self.event(e)
    }
}
