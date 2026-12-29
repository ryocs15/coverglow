//! The open windows with a title bar, and what they ask for.

use super::{App, Desktop, Pane};
use crate::dialog::alarm::AlarmDialog;
use crate::dialog::{Deed, Dialog, Kind, Outcome};
use crate::palette::Palette;
use crate::widget::{Look, scheme};
use crate::win::window::Event;

pub enum Open {
    Alarm(AlarmDialog),
}

impl Open {
    pub fn kind(&self) -> Kind {
        match self {
            Open::Alarm(_) => Kind::Alarm,
        }
    }

    pub fn any(&mut self) -> &mut dyn Dialog {
        match self {
            Open::Alarm(d) => d,
        }
    }

    fn any_ref(&self) -> &dyn Dialog {
        match self {
            Open::Alarm(d) => d,
        }
    }
}

impl<D: Desktop> App<D> {
    /// Is one of this kind open? Then it comes to the front.
    fn raised(&mut self, kind: Kind) -> bool {
        let open = self.dialogs.iter().any(|d| d.kind() == kind);
        if open {
            self.d.raise_dialog(kind);
        }
        open
    }

    /// What a new window is drawn with.
    fn dialog_colors(&self) -> (Look, Palette) {
        let look = self.look();
        let pal = scheme(&look, self.widget.seed());
        (look, pal)
    }

    /// text: what is in its field at first.
    fn open(&mut self, mut dialog: Open, text: &str) {
        let (kind, d) = (dialog.kind(), dialog.any());
        d.set_text(text.into());
        let img = d.draw();
        if !self.d.open_dialog(kind, &d.title(), (img.w, img.h), d.colors()) {
            return;
        }
        if let Some(field) = d.field() {
            self.d.place_field(kind, &field, text);
        }
        self.d.show(Pane::Dialog(kind), &img, img.h, None);
        self.dialogs.push(dialog);
    }

    pub(super) fn open_alarm(&mut self) {
        if self.raised(Kind::Alarm) {
            return;
        }
        let (look, pal) = self.dialog_colors();
        let alarm = self.cfg.get("alarm").unwrap_or_default();
        let time = alarm["time"].as_str().unwrap_or("");
        self.open(Open::Alarm(AlarmDialog::new(&look, pal, self.dpi, time)), "");
    }

    pub(super) fn close_dialog(&mut self, kind: Kind) {
        self.dialogs.retain(|d| d.kind() != kind);
        self.d.close_dialog(kind);
    }

    /// The open windows (tests).
    pub fn windows(&self) -> &[Open] {
        &self.dialogs
    }

    fn dialog(&mut self, kind: Kind) -> Option<&mut dyn Dialog> {
        self.dialogs.iter_mut().find(|d| d.kind() == kind).map(Open::any)
    }

    pub(super) fn dialogs_due(&self) -> Option<f64> {
        self.dialogs.iter().filter_map(|d| d.any_ref().due()).reduce(f64::min)
    }

    pub(super) fn wake_dialogs(&mut self, now: f64) {
        let due = self.dialogs.iter().filter(|d| d.any_ref().due().is_some_and(|t| t <= now));
        let due: Vec<Kind> = due.map(Open::kind).collect();
        for kind in due {
            if let Some(outcome) = self.dialog(kind).map(|d| d.wake(now)) {
                self.after_dialog(kind, outcome, now);
            }
        }
    }

    pub(super) fn dialog_event(&mut self, kind: Kind, e: Event, now: f64) {
        let typed = (e == Event::Typed).then(|| self.d.field_text(kind));
        let Some(d) = self.dialog(kind) else { return };
        let hand = if let Event::Move { x, y, .. } = e { Some(d.hand(x, y)) } else { None };
        if let Some(text) = typed {
            d.set_text(text);
        }
        let before = d.in_field();
        let outcome = d.event(e, now);
        let after = d.in_field();
        if let Some(hand) = hand {
            self.d.set_cursor(Pane::Dialog(kind), hand);
        }
        if before != after {
            self.d.focus_field(kind, after);
        }
        self.after_dialog(kind, outcome, now);
    }

    fn redraw_dialog(&mut self, kind: Kind) {
        if let Some(img) = self.dialog(kind).map(|d| d.draw()) {
            self.d.show(Pane::Dialog(kind), &img, img.h, None);
        }
    }

    fn after_dialog(&mut self, kind: Kind, outcome: Outcome, now: f64) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Redraw => self.redraw_dialog(kind),
            Outcome::Close => self.close_dialog(kind),
            Outcome::Do(deed) => self.do_deed(deed, now),
        }
    }

    fn do_deed(&mut self, deed: Deed, _now: f64) {
        match deed {
            Deed::SaveAlarm { on, time } => {
                self.cfg.set("alarm", serde_json::json!({ "on": on, "time": time }));
                self.cfg.save();
                self.sound.reset_alarm();
                self.close_dialog(Kind::Alarm);
            }
        }
    }
}
