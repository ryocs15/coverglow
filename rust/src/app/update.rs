//! Newer versions: looking for one and showing it in the menu.

use super::{App, Desktop};
use crate::job::Job;
use crate::log::log;
use crate::net::{Http, NetError};
use crate::update::{Update, latest_release};
use std::sync::Arc;

/// A widget runs for days.
const LOOK_EVERY: f64 = 6.0 * 3600.0;

pub(super) struct Updates {
    http: Arc<dyn Http>,
    look_due: f64,
    looking: Option<Job<Result<Option<Update>, NetError>>>,
    /// The newer version.
    pub found: Option<Update>,
}

impl Updates {
    pub fn new(http: Arc<dyn Http>) -> Updates {
        Updates { http, look_due: f64::NEG_INFINITY, looking: None, found: None }
    }
}

impl<D: Desktop> App<D> {
    /// Each tick: is there a newer version? Only the installed app can be updated.
    pub(super) fn follow_update(&mut self, now: f64) {
        let u = &mut self.updates;
        if now >= u.look_due && self.d.installed().is_some() {
            u.look_due = now + LOOK_EVERY;
            let http = u.http.clone();
            u.looking = Some(Job::start(move || latest_release(&*http)));
        }
        let Some(result) = u.looking.as_ref().and_then(Job::take) else { return };
        u.looking = None;
        match result {
            Some(Ok(found)) if found != u.found => {
                u.found = found;
                self.draw_menu(now); // an open one gets the row
            }
            Some(Err(e)) => log(&format!("update check: {e}")), // offline or asked too often
            _ => {}
        }
    }
}
