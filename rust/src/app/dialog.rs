//! The open dialog.

use super::{App, Desktop, Pane};
use crate::dialog::alarm::{AlarmDialog, Outcome};
use crate::widget::scheme;
use crate::win::window::Event;

impl<D: Desktop> App<D> {
    /// Open it, or bring the open one to the front.
    pub(super) fn open_alarm(&mut self) {
        if self.dialog.is_some() {
            return self.d.raise_dialog();
        }
        let look = self.look();
        let pal = scheme(&look, self.widget.seed());
        let alarm = self.cfg.get("alarm").unwrap_or_default();
        let time = alarm["time"].as_str().unwrap_or("");
        let mut dialog = AlarmDialog::new(&look, pal, self.dpi, time);
        self.d.open_dialog(&dialog.title(), dialog.size, dialog.colors());
        self.d.show(Pane::Dialog, &dialog.draw(), dialog.size.1, None);
        self.dialog = Some(dialog);
    }

    pub(super) fn close_dialog(&mut self) {
        if self.dialog.take().is_some() {
            self.d.close_dialog();
        }
    }

    pub(super) fn dialog_event(&mut self, e: Event) {
        let Some(dialog) = &mut self.dialog else { return };
        if let Event::Move { x, y, .. } = e {
            self.d.set_cursor(Pane::Dialog, dialog.at(x, y).is_some());
        }
        match dialog.event(e) {
            Outcome::Nothing => {}
            Outcome::Redraw => {
                let img = dialog.draw();
                self.d.show(Pane::Dialog, &img, img.h, None);
            }
            Outcome::Close => self.close_dialog(),
            Outcome::Save { on, time } => {
                self.cfg.set("alarm", serde_json::json!({ "on": on, "time": time }));
                self.cfg.save();
                self.sound.reset_alarm();
                self.close_dialog();
            }
        }
    }

    /// (tests)
    pub fn dialog(&self) -> Option<&AlarmDialog> {
        self.dialog.as_ref()
    }
}
