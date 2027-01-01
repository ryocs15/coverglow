//! Newer versions: looking for one, showing it in the menu, and installing it over this one.

use super::{App, Desktop, Installed};
use crate::job::Job;
use crate::log::log;
use crate::menu::icon;
use crate::net::{Http, NetError};
use crate::update::{Update, download_update, installer_args, latest_release};
use crate::widget::Message;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A widget runs for days.
const LOOK_EVERY: f64 = 6.0 * 3600.0;
/// After a failed look: it may have started before the Wi-Fi.
const LOOK_AGAIN: f64 = 600.0;

pub(super) struct Updates {
    http: Arc<dyn Http>,
    look_due: f64,
    looking: Option<Job<Result<Option<Update>, NetError>>>,
    /// The newer version.
    pub found: Option<Update>,
    downloading: Option<Job<std::io::Result<PathBuf>>>,
    /// The installer was started and ends this app soon; if it is still here then, it didn't.
    installing_until: f64,
}

impl Updates {
    pub fn new(http: Arc<dyn Http>) -> Updates {
        let never = f64::NEG_INFINITY;
        Updates { http, look_due: never, looking: None, found: None, downloading: None, installing_until: never }
    }
}

impl<D: Desktop> App<D> {
    /// Each tick: is there a newer version, and is it downloaded? Only the installed app can be updated.
    pub(super) fn follow_update(&mut self, now: f64) {
        if let Some(result) = self.updates.downloading.as_ref().and_then(Job::take) {
            self.updates.downloading = None;
            match (result, self.d.installed()) {
                (Some(Ok(installer)), Some(place)) => self.run_installer(&installer, &place, now),
                (failed, _) => self.update_failed("download", failed.and_then(Result::err), now),
            }
        }
        let u = &mut self.updates;
        if now >= u.look_due {
            u.look_due = now + LOOK_EVERY;
            let http = u.http.clone();
            u.looking = self.d.installed().map(|_| Job::start(move || latest_release(&*http)));
        }
        let Some(result) = u.looking.as_ref().and_then(Job::take) else { return };
        u.looking = None;
        match result {
            Some(Ok(found)) if found != u.found => {
                u.found = found;
                self.draw_menu(now); // an open one gets the row
            }
            Some(Err(e)) => {
                log(&format!("update check: {e}")); // offline or asked too often
                u.look_due = now + LOOK_AGAIN;
            }
            _ => {}
        }
    }

    /// Download it; follow_update does the rest.
    pub(super) fn install_update(&mut self, now: f64) {
        let u = &mut self.updates;
        let Some(update) = u.found.clone() else { return };
        if u.downloading.is_some() || now < u.installing_until {
            return;
        }
        let (http, folder) = (u.http.clone(), self.update_folder.clone());
        u.downloading = Some(Job::start(move || download_update(&*http, &update, &folder)));
        self.tell_update(icon::IMPORT, "upd_dl", 60.0, now);
    }

    fn run_installer(&mut self, installer: &Path, place: &Installed, now: f64) {
        self.tell_update(icon::IMPORT, "upd_inst", 60.0, now);
        // the installer ends this app by force: nothing is saved after
        self.stats.save(true);
        self.cfg.save();
        let args = installer_args(&installer.to_string_lossy(), &place.folder.to_string_lossy(), place.per_user);
        match self.d.run_installer(&args) {
            Ok(()) => self.updates.installing_until = now + 120.0,
            Err(e) => self.update_failed("start", Some(e), now),
        }
    }

    fn update_failed(&mut self, what: &str, why: Option<std::io::Error>, now: f64) {
        log(&format!("update {what}: {}", why.map_or("?".into(), |e| e.to_string())));
        self.tell_update(icon::CLOSE, "upd_fail", 3.0, now);
    }

    fn tell_update(&mut self, icon: char, text: &str, seconds: f64, now: f64) {
        let text = self.t(text);
        self.say(Message { icon, text, ..Message::default() }, seconds, None, now);
    }
}
