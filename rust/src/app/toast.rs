//! The little window for a new song and for short messages: sliding in, staying while the mouse is
//! on it, and leaving. Over a game it lets clicks through, except on the skip button.

use super::{App, Desktop, Pane, is_on, number, text};
use crate::media::Command;
use crate::num::py_round;
use crate::timing::{ease, next_due};
use crate::widget::{Hit, MESSAGE, Message, TOAST, TOAST_NEXT};
use crate::win::desktop::{Rect, toast_xy};
use crate::win::hotkeys::Shortcut;
use crate::win::window::Event;

mod icon {
    pub const PLAY: char = '\u{F5B0}';
    pub const PAUSE: char = '\u{E769}';
    pub const PREV: char = '\u{E892}';
    pub const NEXT: char = '\u{E893}';
    pub const VOLUME: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
}

const AWAY: (i32, i32) = (-30000, -30000);

#[derive(Default)]
pub(super) struct Toast {
    /// A song (with its skip button), not a message.
    song: bool,
    alpha: u8,
    target: u8,
    at: (i32, i32),
    /// Still to slide, in pixels down.
    offset: f64,
    /// Over a fullscreen program.
    fullscreen: bool,
    /// Seconds it stays, and until when that is.
    hold: f64,
    until: f64,
    pub due: Option<f64>,
    /// The last song a toast was for; None: none seen yet.
    seen: Option<(String, String)>,
    pub last_message: String,
    /// What a click on the message looks for in Spotify.
    pub search: Option<String>,
}

impl<D: Desktop> App<D> {
    /// The window's size: the largest toast at the largest size.
    fn toast_window(&self) -> (usize, usize) {
        let whole = |v: f64| py_round(v * self.dpi * super::SCALE_MAX) as usize;
        (whole(TOAST.0), whole(TOAST.1))
    }

    /// A song is on: does it need a toast?
    pub(super) fn toast_song(&mut self, now: f64) {
        let st = &self.player.st;
        if !st.ok || !st.art_changed || st.title.is_empty() {
            return;
        }
        let song = (st.title.clone(), st.artist.clone());
        match self.toast.seen.replace(song.clone()) {
            None => {} // the song at the start
            Some(old) if old == song => {
                // its cover came after the title
                if self.toast.song && self.toast.target > 0 {
                    self.draw_song_toast(&song);
                }
            }
            Some(_) => {
                let fullscreen = self.d.fullscreen();
                // on top of other windows, or under the mouse, the widget itself shows the song
                let hidden = text(&self.cfg, "mode") == "desktop"
                    && !matches!(self.d.pane_at_cursor(), Some(Pane::Widget | Pane::Menu));
                if is_on(&self.cfg, "notify") && (fullscreen.is_some() || hidden) {
                    self.show_song_toast(&song, fullscreen, now);
                }
            }
        }
    }

    fn draw_song_toast(&mut self, song: &(String, String)) {
        let img = self.widget.track_toast(&song.0, &song.1, self.toast_window());
        self.d.show(Pane::Toast, &img, img.h, None);
    }

    pub(super) fn show_song_toast(&mut self, song: &(String, String), fullscreen: Option<Rect>, now: f64) {
        self.draw_song_toast(song);
        let seconds = number(&self.cfg, "toast_secs", 3.5).clamp(1.0, 60.0);
        self.present(true, TOAST, fullscreen, seconds, now);
    }

    /// Say something for a moment.
    pub(super) fn say(&mut self, m: Message, seconds: f64, fullscreen: Option<Rect>, now: f64) {
        let img = self.widget.message_toast(&m, self.toast_window());
        self.d.show(Pane::Toast, &img, img.h, None);
        self.toast.last_message = m.text;
        self.present(false, MESSAGE, fullscreen, seconds, now);
    }

    fn present(&mut self, song: bool, size: (f64, f64), fullscreen: Option<Rect>, hold: f64, now: f64) {
        let s = self.scale();
        let whole = |v: f64| py_round(v * s) as i32;
        let (w, h, margin) = (whole(size.0), whole(size.1), whole(16.0));
        let corner = text(&self.cfg, "toast_pos");
        let (at, top) = match fullscreen {
            // in games at the top right, away from what they show at the bottom
            Some(r) => ((r.right - w - margin, r.top + margin + whole(8.0)), true),
            None => {
                let at = toast_xy(self.d.front_area(), w, h, &corner, margin);
                (at, corner.starts_with('t'))
            }
        };
        let t = &mut self.toast;
        t.search = None;
        (t.song, t.at, t.fullscreen, t.hold) = (song, at, fullscreen.is_some(), hold);
        t.offset = if top { -14.0 } else { 14.0 } * s; // it slides in from the near edge
        t.target = 255;
        self.d.click_through(fullscreen.is_some());
        self.step_toast(now);
    }

    fn hide_toast(&mut self, now: f64) {
        self.toast.target = 0;
        self.step_toast(now);
    }

    /// Over a fullscreen program clicks go through to it, except on the skip button while it shows
    /// the mouse. True: the mouse is on that button.
    fn let_clicks_through(&mut self) -> bool {
        if !self.toast.fullscreen {
            return false;
        }
        let (s, (x, y)) = (self.scale(), self.toast.at);
        let on_button = |(mx, my): (i32, i32)| {
            let (dx, dy) = ((mx - x) as f64 / s, (my - y) as f64 / s);
            (TOAST_NEXT..TOAST.0).contains(&dx) && (0.0..TOAST.1).contains(&dy)
        };
        let on = self.toast.song && self.d.visible_cursor().is_some_and(on_button);
        self.d.click_through(!on);
        on
    }

    pub(super) fn wake_toast(&mut self, now: f64) {
        if self.toast.due.is_some_and(|t| t <= now) {
            if self.toast.target > 0 && self.toast.alpha == self.toast.target {
                self.hold_toast(now);
            } else {
                self.step_toast(now);
            }
        }
    }

    /// One step of fading and sliding.
    fn step_toast(&mut self, now: f64) {
        self.let_clicks_through();
        let ms = self.frame_ms();
        let t = &mut self.toast;
        let (from, to) = (t.alpha as f64, t.target as f64);
        let next = from + (to - from) * ease(if to > from { 0.3 } else { 0.2 }, ms);
        t.alpha = if (to - next).abs() < 3.0 { t.target } else { py_round(next) as u8 };
        if t.target > 0 {
            t.offset *= 1.0 - ease(0.3, ms);
            self.d.place_toast((t.at.0, t.at.1 + t.offset as i32));
        }
        self.d.set_alpha(Pane::Toast, t.alpha);
        let due = t.due.take().unwrap_or(now).min(now); // it may be the next look at the mouse
        if t.alpha != t.target {
            t.due = Some(next_due(due, now, ms));
        } else if t.target > 0 {
            t.until = now + t.hold;
            t.due = Some(now + 0.25);
        } else {
            self.d.place_toast(AWAY);
        }
    }

    /// It is there: stay, or go.
    fn hold_toast(&mut self, now: f64) {
        let hovered = !self.toast.fullscreen && self.d.pane_at_cursor() == Some(Pane::Toast);
        if self.let_clicks_through() || hovered {
            self.toast.until = self.toast.until.max(now + 1.2); // and a moment after
        }
        if now >= self.toast.until {
            return self.hide_toast(now);
        }
        // games bring themselves to the front again and again
        self.d.place_toast(self.toast.at);
        self.toast.due = Some(now + if self.toast.fullscreen { 0.1 } else { 0.25 });
    }

    pub(super) fn toast_event(&mut self, e: Event, now: f64) {
        // a fast second click counts as another one
        let (Event::Press { x, .. } | Event::DoubleClick { x, .. }) = e else { return };
        if self.toast.target == 0 {
            return;
        }
        if self.toast.song && x as f64 / self.scale() >= TOAST_NEXT {
            self.d.send(Command::Next);
            self.toast.until = now + 0.6;
            return;
        }
        let (search, open) = (self.toast.search.take(), self.toast.song && is_on(&self.cfg, "toast_open"));
        self.hide_toast(now);
        if let Some(query) = search {
            self.search(&query);
        } else if open {
            self.d.open_spotify(None, None);
        }
    }

    // ---- shortcuts

    pub(super) fn shortcut(&mut self, s: Shortcut, now: f64) {
        match s {
            Shortcut::Play => self.act(Hit::Play, now),
            Shortcut::Next => self.act(Hit::Next, now),
            Shortcut::Prev => self.act(Hit::Prev, now),
            Shortcut::Louder => self.change_volume(0.05, now),
            Shortcut::Softer => self.change_volume(-0.05, now),
            Shortcut::Like => return self.like_shortcut(now),
            Shortcut::Search => return self.open_search(),
        }
        self.render(now);
        self.tell_shortcut(s, now);
    }

    /// Show what a shortcut did, if the widget can't be seen.
    fn tell_shortcut(&mut self, s: Shortcut, now: f64) {
        if !is_on(&self.cfg, "osd") || self.inside {
            return;
        }
        let fullscreen = self.d.fullscreen();
        let on_top = text(&self.cfg, "mode") != "desktop";
        if fullscreen.is_none() && (on_top || self.d.desktop_in_front()) {
            return;
        }
        let say = |key| self.t(key);
        let (m, seconds) = match s {
            Shortcut::Louder | Shortcut::Softer => {
                let Some(v) = self.d.volume(now) else { return };
                let icon = if v <= 0.0 { icon::MUTE } else { icon::VOLUME };
                (Message { icon, text: self.t("osd_vol"), value: Some(v), sub: None }, 1.0)
            }
            Shortcut::Play => {
                // Spotify hasn't answered yet: it will be the opposite
                let playing = !self.player.st.playing;
                let mut text = say(if playing { "osd_play" } else { "osd_pause" });
                if !self.player.st.title.is_empty() {
                    text += &format!(" · {}", self.player.st.title);
                }
                let icon = if playing { icon::PAUSE } else { icon::PLAY };
                (Message { icon, text, ..Message::default() }, 1.4)
            }
            _ if is_on(&self.cfg, "notify") => return, // the new song's toast says it
            Shortcut::Next => (Message { icon: icon::NEXT, text: say("hk_next"), ..Message::default() }, 0.9),
            Shortcut::Like | Shortcut::Search => return, // they show it themselves
            Shortcut::Prev => (Message { icon: icon::PREV, text: say("hk_prev"), ..Message::default() }, 0.9),
        };
        self.say(m, seconds, fullscreen, now);
    }
}
