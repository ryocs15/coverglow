//! The yearly recap: its picture, and what can be done with it.

use super::sheet::{PAD, Sheet, SheetEvent};
use super::{ButtonKind, Deed, Dialog, Kit, Outcome};
use crate::draw::image::{Rgb, Rgba};
use crate::draw::scale::{Filter, resize};
use crate::lang::{Lang, t_in};
use crate::num::py_round;
use crate::palette::{Palette, Rgb as Color};
use crate::widget::Look;
use crate::win::window::Event;
use std::rc::Rc;

/// The picture is shown at most this high, so that it fits on the screen.
const MAX_H: usize = 720;
/// Around the picture.
const RIM: i32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Spot {
    Copy,
    Save,
}

pub struct RecapDialog {
    kit: Kit,
    sheet: Sheet<Spot>,
    lang: Lang,
    pub year: i32,
    /// In full size.
    pub picture: Rgb,
    shown: Rc<Rgba>,
    status: String,
}

/// At most this high.
pub fn shrink(img: &Rgb, most: usize) -> Rgb {
    if img.h <= most {
        return img.clone();
    }
    let w = py_round(img.w as f64 * (most as f64 / img.h as f64)) as usize;
    resize(img, w, most, Filter::Lanczos)
}

impl RecapDialog {
    /// room: how high all of it may be.
    pub fn new(look: &Look, pal: Palette, s: f64, year: i32, picture: Rgb, room: i32) -> RecapDialog {
        let shown = Rc::new(shrink(&picture, MAX_H).to_rgba());
        let (kit, sheet) = (Kit::new(look, s, pal), Sheet::default());
        let mut d = RecapDialog { kit, sheet, lang: look.lang, year, picture, shown, status: String::new() };
        d.lay_out();
        let too_high = d.sheet.size.1 as i32 - room;
        if too_high > 0 {
            let most = (d.shown.h as i32 - too_high).max(100) as usize;
            d.shown = Rc::new(shrink(&d.picture, most).to_rgba());
            d.lay_out();
        }
        d
    }

    fn lay_out(&mut self) {
        let [copy, save] = ["wr_copy", "wr_save"].map(|k| t_in(self.lang, k, &[]));
        self.sheet.clear();
        self.sheet.picture((PAD.0 + RIM, PAD.1 + RIM), self.shown.clone());
        let buttons = [(&copy[..], (ButtonKind::Filled, false), Spot::Copy), (&save, (ButtonKind::Tonal, false), Spot::Save)];
        let y = PAD.1 + self.shown.h as i32 + 2 * RIM + 12;
        self.sheet.footer(&mut self.kit, y, self.shown.w as i32 + 2 * RIM, (&self.status, None), 8, &buttons);
    }

    pub fn tell(&mut self, status: String) {
        self.status = status;
        self.lay_out();
    }
}

impl Dialog for RecapDialog {
    fn title(&self) -> String {
        t_in(self.lang, "wr_title", &[("y", &self.year.to_string())])
    }

    fn colors(&self) -> (Color, Color) {
        (self.kit.back, self.kit.pal["on_surface"])
    }

    fn draw(&mut self) -> Rgba {
        self.sheet.draw(&mut self.kit)
    }

    fn hand(&self, x: i32, y: i32) -> bool {
        self.sheet.at(x, y).is_some()
    }

    fn event(&mut self, e: Event, _now: f64) -> Outcome {
        match self.sheet.event(e) {
            SheetEvent::Redraw => Outcome::Redraw,
            SheetEvent::Close => Outcome::Close,
            SheetEvent::Chosen(Spot::Copy) => Outcome::Do(Deed::CopyRecap),
            SheetEvent::Chosen(Spot::Save) => Outcome::Do(Deed::SaveRecap),
            _ => Outcome::Nothing,
        }
    }

    fn texts(&self) -> Vec<&str> {
        self.sheet.texts()
    }

    fn place_of(&self, text: &str) -> Option<(i32, i32)> {
        self.sheet.place_of_text(text)
    }
}
