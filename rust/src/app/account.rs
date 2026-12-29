//! What the user does with the Spotify account: log in, like songs, choose a device; and the song
//! of this day a year ago.

use super::{App, Desktop, is_on, text};
use crate::summary::last_year_today;
use crate::web::Login;
use crate::widget::{Message, icon as sign};
use chrono::Local;
use std::sync::{Arc, Mutex};

const PERSON: char = '\u{E77B}';

pub(super) struct Account {
    /// The page to log in, as soon as the login's thread is ready for it.
    page: Arc<Mutex<Option<String>>>,
    /// How far the user was told about the login.
    told: Option<Login>,
    /// When to look for a song of last year next.
    memory_due: f64,
}

impl Account {
    pub fn new(now: f64) -> Account {
        Account { page: Arc::default(), told: None, memory_due: now + 8.0 }
    }
}

impl<D: Desktop> App<D> {
    // ---- logging in

    /// Say something about the account.
    fn tell_account(&mut self, text: String, seconds: f64, now: f64) {
        let fullscreen = self.d.fullscreen();
        self.say(Message { icon: PERSON, text, ..Message::default() }, seconds, fullscreen, now);
    }

    /// Ask for the user's yes in the browser.
    pub(super) fn connect(&mut self, now: f64) {
        let client_id = text(&self.cfg, "client_id");
        if client_id.trim().len() < 16 {
            return self.tell_account(self.t("dlg_invalid"), 5.0, now);
        }
        self.tell_account(self.t("auth_wait"), 6.0, now);
        self.account.told = Some(Login::Waiting);
        let page = self.account.page.clone();
        self.lists.web.start_login(&client_id, self.login, move |url| {
            *page.lock().unwrap_or_else(|e| e.into_inner()) = Some(url.into());
        });
    }

    /// Each tick: open the login's page, and tell how it ended.
    pub(super) fn follow_login(&mut self, now: f64) {
        let page = self.account.page.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(url) = page {
            self.d.open_url(&url);
        }
        let state = self.lists.web.login_state();
        if state == self.account.told {
            return;
        }
        self.account.told = state.clone();
        let text = match state {
            Some(Login::Done) => self.t("dlg_ok"),
            Some(Login::PortTaken) => self.t("auth_port"),
            Some(Login::Denied) => self.t("auth_denied"),
            Some(Login::TokenFailed(why)) => crate::lang::t_in(self.look().lang, "auth_token", &[("e", &why)]),
            Some(Login::Waiting) | None => return,
        };
        self.tell_account(text, 5.0, now);
    }

    // ---- likes and devices

    /// Is the song on the widget a liked one?
    pub fn liked(&self) -> bool {
        self.lists.web.liked(&self.player.st.title)
    }

    /// Like the song, or no longer. False: Spotify hasn't told yet which one it is.
    pub(super) fn like(&mut self, now: f64) -> bool {
        if !self.lists.web.can_like() {
            self.connect(now);
            return true;
        }
        self.lists.web.toggle_like(&self.player.st.title)
    }

    /// The shortcut works without seeing the widget, also in games: a message shows what it did.
    pub(super) fn like_shortcut(&mut self, now: f64) {
        if !self.player.st.ok {
            return;
        }
        let ready = self.lists.web.can_like();
        let known = self.like(now);
        if !ready {
            return;
        }
        let fullscreen = self.d.fullscreen();
        if !known {
            self.lists.web.refresh_now();
            let text = self.t("like_wait");
            return self.say(Message { icon: sign::HEART, text, ..Message::default() }, 1.4, fullscreen, now);
        }
        self.render(now);
        if !self.inside {
            let (icon, key) = if self.liked() { (sign::HEART_FULL, "osd_liked") } else { (sign::HEART, "osd_unliked") };
            let title = &self.player.st.title;
            let text = if title.is_empty() { self.t(key) } else { format!("{} · {title}", self.t(key)) };
            self.say(Message { icon, text, ..Message::default() }, 1.3, fullscreen, now);
        }
    }

    pub(super) fn transfer(&mut self, device: &str, now: f64) {
        if self.lists.web.can_control() {
            self.lists.web.transfer(device);
        } else {
            self.connect(now);
        }
    }

    // ---- on this day

    /// Once a day, when music plays: the most heard song of this day a year ago. It waits for a
    /// good moment: not over a game, and not while the mouse is on the widget.
    pub(super) fn remember_last_year(&mut self, now: f64, playing: bool) {
        if !playing || !is_on(&self.cfg, "memory") || self.player.skipping() || now < self.account.memory_due {
            return;
        }
        let day = Local::now().date_naive();
        let today = day.to_string();
        if text(&self.cfg, "memory_day") == today {
            return;
        }
        self.account.memory_due = now + 30.0; // asking about games isn't free
        let song = last_year_today(&self.stats.file.days, &self.lists.imported, day);
        if song.is_some() && (self.inside || self.d.fullscreen().is_some()) {
            return;
        }
        self.cfg.set("memory_day", today.into());
        let Some((title, artist, _)) = song else { return };
        self.cfg.save();
        let text = self.t("lastyear").to_uppercase();
        let sub = Some(format!("{title} · {artist}"));
        self.say(Message { icon: sign::CALENDAR, text, sub, value: None }, 6.0, None, now);
        self.toast.search = Some(format!("{title} {artist}"));
    }
}
