//! Connecting the Spotify account: what the user has to set up, and the Client ID.

use super::sheet::{PAD, Sheet, SheetEvent};
use super::{ButtonKind, Deed, Dialog, Field, Kit, Outcome};
use crate::draw::image::Rgba;
use crate::lang::{Lang, t_in};
use crate::palette::{Palette, Rgb as Color};
use crate::web::REDIRECT_URI;
use crate::widget::Look;
use crate::win::window::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Dashboard,
    Copy,
    Connect,
    Close,
}

const WIDTH: f64 = 470.0;

pub struct ConnectDialog {
    kit: Kit,
    sheet: Sheet<Spot>,
    lang: Lang,
    /// There is an account, but it needs a new permission.
    again: bool,
    client_id: String,
    status: String,
    field_at: (i32, i32),
    /// It worked: close then.
    close_at: Option<f64>,
}

impl ConnectDialog {
    pub fn new(look: &Look, pal: Palette, s: f64, again: bool) -> ConnectDialog {
        let mut d = ConnectDialog {
            kit: Kit::new(look, s, pal),
            sheet: Sheet::default(),
            lang: look.lang,
            again,
            client_id: String::new(),
            status: String::new(),
            field_at: (0, 0),
            close_at: None,
        };
        d.lay_out();
        d
    }

    fn t(&self, key: &str) -> String {
        t_in(self.lang, key, &[])
    }

    fn lay_out(&mut self) {
        let (head, reauth, label) = (self.t("dlg_head"), self.t("dlg_reauth"), "Client ID");
        let steps = t_in(self.lang, "dlg_steps", &[("uri", REDIRECT_URI)]);
        let [dev, copy, connect, close] = ["dlg_dev", "dlg_copy", "dlg_connect", "dlg_close"].map(|k| self.t(k));
        let (kit, s) = (&mut self.kit, &mut self.sheet);
        let [ink, dim, accent] = ["on_surface", "on_surface_variant", "primary"].map(|c| kit.pal[c]);
        let tonal = (ButtonKind::Tonal, false);
        let (x, mut y) = PAD;
        s.clear();
        let mut wide = 0;
        let mut add = |(w, h): (i32, i32), y: &mut i32| {
            wide = wide.max(w);
            *y += h;
        };
        add(s.text(kit, (x, y), &head, (16, true), ink, None), &mut y);
        if self.again {
            y += 6;
            let wrap = Some(kit.px(WIDTH));
            add(s.text(kit, (x, y), &reauth, (10, true), accent, wrap), &mut y);
        }
        y += 8;
        add(s.text(kit, (x, y), &steps, (10, false), dim, None), &mut y);
        y += 14;
        let first = s.button(kit, (x, y), &dev, tonal, Spot::Dashboard);
        let second = s.button(kit, (x + first.0 + 8, y), &copy, tonal, Spot::Copy);
        add((first.0 + 8 + second.0, first.1), &mut y);
        y += 16;
        add(s.text(kit, (x, y), label, (9, false), dim, None), &mut y);
        y += 4;
        self.field_at = (x, y);
        add(s.field(kit, (x, y), WIDTH), &mut y);
        y += 16;
        let buttons = [(&connect[..], (ButtonKind::Filled, false), Spot::Connect), (&close, (ButtonKind::Text, false), Spot::Close)];
        let wrap = Some(kit.px(280.0));
        s.footer(kit, y, wide, (&self.status, wrap), 4, &buttons);
    }

    /// How the login goes.
    pub fn tell(&mut self, status: String) {
        self.status = status;
        self.lay_out();
    }

    pub fn close_at(&mut self, when: f64) {
        self.close_at = Some(when);
    }

    fn connect(&mut self) -> Outcome {
        let id = self.client_id.trim();
        if id.chars().count() < 16 {
            self.tell(self.t("dlg_invalid"));
            return Outcome::Redraw;
        }
        Outcome::Do(Deed::Connect(id.into()))
    }
}

impl Dialog for ConnectDialog {
    fn title(&self) -> String {
        self.t("dlg_title")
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

    fn field(&self) -> Option<Field> {
        Some(self.kit.field(self.field_at, WIDTH, true))
    }

    fn in_field(&self) -> bool {
        self.sheet.in_field()
    }

    fn set_text(&mut self, text: String) {
        self.client_id = text;
    }

    fn event(&mut self, e: Event, _now: f64) -> Outcome {
        match self.sheet.event(e) {
            SheetEvent::Nothing => Outcome::Nothing,
            SheetEvent::Redraw => Outcome::Redraw,
            SheetEvent::Close | SheetEvent::Chosen(Spot::Close) => Outcome::Close,
            SheetEvent::Submit | SheetEvent::Chosen(Spot::Connect) => self.connect(),
            SheetEvent::Chosen(Spot::Copy) => Outcome::Do(Deed::CopyRedirect),
            SheetEvent::Chosen(Spot::Dashboard) => Outcome::Do(Deed::Dashboard),
        }
    }

    fn due(&self) -> Option<f64> {
        self.close_at
    }

    fn wake(&mut self, _now: f64) -> Outcome {
        Outcome::Close
    }

    fn texts(&self) -> Vec<&str> {
        self.sheet.texts()
    }

    fn place_of(&self, text: &str) -> Option<(i32, i32)> {
        self.sheet.place_of_text(text)
    }
}
