//! The little window for a new song and for short messages: sliding in, staying while the mouse is
//! on it, and leaving. Over a game it lets clicks through, except on the skip button.

use super::{App, Desktop, Pane, is_on, number, text};
use crate::media::Command;
use crate::num::py_round;
use crate::timing::{ease, next_due};
use crate::index::exact_totals;
use crate::widget::{Hit, MESSAGE, Message, SongToast, TOAST, TOAST_NEXT, ToastButtons, ToastLabel, toast_buttons};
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

#[derive(Clone, Copy, Default, PartialEq)]
enum Shows {
    #[default]
    Message,
    Song,
    /// The song after this one.
    Next,
}

/// What a song's toast was drawn from, besides the song.
#[derive(PartialEq)]
struct Face {
    label: ToastLabel,
    cover: bool,
    buttons: Option<ToastButtons>,
}

#[derive(Default)]
pub(super) struct Toast {
    shows: Shows,
    /// Title and artist on a song's toast.
    song: (String, String),
    /// How often it was heard before.
    plays: Option<u64>,
    /// The next song's cover.
    next_cover: Option<String>,
    /// It is decided whether the song after this one is shown.
    next_told: bool,
    face: Option<Face>,
    /// The mouse is on it, and on which button; never over a fullscreen program.
    inside: bool,
    hover: Option<Hit>,
    /// A message that comes only once: a new song doesn't take its place.
    once: bool,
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
        self.refresh_toast(now);
        let st = &self.player.st;
        if !st.ok || !st.art_changed || st.title.is_empty() {
            return;
        }
        let song = (st.title.clone(), st.artist.clone());
        match self.toast.seen.replace(song.clone()) {
            None => {} // the song at the start
            Some(old) if old == song => {
                // its cover came after the title
                if self.toast.shows == Shows::Song && self.toast.target > 0 {
                    self.draw_song_toast(now);
                }
            }
            Some(_) => {
                self.toast.next_told = false;
                if let Some(fullscreen) = self.song_toast_place() {
                    self.show_song_toast(song, fullscreen, now);
                } else if self.toast.shows != Shows::Message && self.toast.target > 0 {
                    self.hide_toast(now); // its song is no longer the right one
                }
            }
        }
    }

    /// May a song's toast come now? The fullscreen program it would be over, if there is one.
    fn song_toast_place(&self) -> Option<Option<Rect>> {
        if !is_on(&self.cfg, "notify") || self.toast.once && self.toast.target > 0 {
            return None;
        }
        let fullscreen = self.d.fullscreen();
        // on top of other windows, on the free desktop or under the mouse, the widget itself shows the song
        let hidden = || {
            text(&self.cfg, "mode") == "desktop"
                && !self.d.desktop_in_front()
                && !matches!(self.d.pane_at_cursor(), Some(Pane::Widget | Pane::Menu))
        };
        let may = if fullscreen.is_some() { is_on(&self.cfg, "toast_games") } else { hidden() };
        may.then_some(fullscreen)
    }

    /// Shortly before a song ends: the next one, if the user wants that.
    pub(super) fn toast_next_song(&mut self, now: f64, playing: bool, pos: f64, end: f64) {
        let (st, left) = (&self.player.st, end - pos);
        if self.toast.next_told || !playing || !st.ok || end < 30.0 || left <= 3.0 || left > 10.0 {
            return;
        }
        if st.repeat == 1 || self.player.skipping() || !is_on(&self.cfg, "toast_next") {
            return;
        }
        self.toast.next_told = true; // decided once: this runs with every frame
        let (web, lists) = (self.lists.web.clone(), self.lists.web.lists());
        if self.toast.inside && self.toast.target > 0 {
            return; // the user is about to click something else
        }
        // the queue may still be that of the song before
        if lists.offline() || web.current().is_none_or(|c| c.name != st.title) {
            return;
        }
        let Some(next) = lists.queue.and_then(|q| q.into_iter().next()) else { return };
        let Some(fullscreen) = self.song_toast_place() else { return };
        if let Some(url) = &next.url {
            web.want_covers(&[url]);
        }
        let t = &mut self.toast;
        (t.song, t.next_cover, t.plays) = ((next.name, next.sub), next.url, None);
        self.begin_toast(Shows::Next, TOAST, fullscreen);
        self.draw_song_toast(now);
        self.present(5.0, now);
    }

    fn toast_face(&mut self, now: f64) -> Face {
        let playing = !self.player.st.ok || self.player.playing(now); // a sample without Spotify "plays"
        let (t, web) = (&self.toast, &self.lists.web);
        if t.shows == Shows::Next {
            let cover = t.next_cover.as_ref().is_some_and(|url| web.cover(url).is_some());
            return Face { label: ToastLabel::Next, cover, buttons: None };
        }
        let buttons = t.inside.then(|| {
            let like = (self.player.st.ok && web.can_like()).then(|| self.liked());
            ToastButtons { like, hover: t.hover }
        });
        Face { label: if playing { ToastLabel::Playing } else { ToastLabel::Paused }, cover: true, buttons }
    }

    fn draw_song_toast(&mut self, now: f64) {
        let (face, size) = (self.toast_face(now), self.toast_window());
        let t = &self.toast;
        let cover = t.next_cover.as_ref().filter(|_| face.cover).and_then(|url| self.lists.web.cover(url));
        let song = SongToast {
            title: &t.song.0,
            artist: &t.song.1,
            label: face.label,
            plays: t.plays,
            next_cover: cover.as_deref(),
            buttons: face.buttons,
        };
        let img = self.widget.track_toast(&song, size);
        self.d.show(Pane::Toast, &img, img.h, None);
        self.toast.face = Some(face);
    }

    /// Draw a song's toast again if something on it changed.
    fn refresh_toast(&mut self, now: f64) {
        if self.toast.shows == Shows::Message || self.toast.target == 0 {
            return;
        }
        let face = Some(self.toast_face(now));
        if self.toast.face != face {
            self.draw_song_toast(now);
        }
    }

    /// Before a toast is drawn: its place, by its size.
    fn begin_toast(&mut self, shows: Shows, size: (f64, f64), fullscreen: Option<Rect>) {
        let s = self.scale();
        let whole = |v: f64| py_round(v * s) as i32;
        let (w, h, margin) = (whole(size.0), whole(size.1), whole(16.0));
        let corner = text(&self.cfg, "toast_pos");
        let (at, top) = match fullscreen {
            // in games at the top right, away from what they show at the bottom
            Some(r) => ((r.right - w - margin, r.top + margin + whole(8.0)), true),
            None => (toast_xy(self.d.front_area(), w, h, &corner, margin), corner.starts_with('t')),
        };
        let t = &mut self.toast;
        (t.shows, t.fullscreen, t.search, t.once) = (shows, fullscreen.is_some(), None, false);
        if t.fullscreen {
            (t.inside, t.hover) = (false, None);
        }
        if t.alpha > 0 && at != t.at {
            // Windows would show the new picture at the old place for a moment: it comes in anew
            t.alpha = 0;
            self.d.set_alpha(Pane::Toast, 0);
        }
        t.at = at;
        if t.alpha == 0 {
            t.offset = if top { -14.0 } else { 14.0 } * s; // it slides in from the near edge
        }
    }

    pub(super) fn show_song_toast(&mut self, song: (String, String), fullscreen: Option<Rect>, now: f64) {
        self.toast.plays = exact_totals(&self.stats.file.days, &self.lists.imported, &song.0, &song.1).map(|t| t.plays);
        (self.toast.song, self.toast.next_cover) = (song, None);
        self.begin_toast(Shows::Song, TOAST, fullscreen);
        self.draw_song_toast(now);
        let seconds = number(&self.cfg, "toast_secs", 3.5).clamp(1.0, 60.0);
        self.present(seconds, now);
    }

    /// Say something for a moment.
    pub(super) fn say(&mut self, m: Message, seconds: f64, fullscreen: Option<Rect>, now: f64) {
        self.begin_toast(Shows::Message, MESSAGE, fullscreen);
        let img = self.widget.message_toast(&m, self.toast_window());
        self.d.show(Pane::Toast, &img, img.h, None);
        self.toast.last_message = m.text;
        self.present(seconds, now);
        self.toast.once = m.sub.is_some();
    }

    fn present(&mut self, hold: f64, now: f64) {
        let t = &mut self.toast;
        (t.hold, t.target) = (hold, 255);
        let (at, unseen) = ((t.at.0, t.at.1 + t.offset as i32), t.alpha == 0);
        self.d.click_through(self.toast.fullscreen);
        if unseen {
            self.d.place_toast(at); // seen only with the next picture, when it surely is there
            self.toast.due = Some(now + self.frame_ms() / 1000.0);
        } else {
            self.step_toast(now);
        }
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
        let on = self.toast.shows != Shows::Message && self.d.visible_cursor().is_some_and(on_button);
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
        let rounded = py_round(next) as u8;
        // on a fast screen a step can be too small to change it
        t.alpha = if (to - next).abs() < 3.0 || rounded == t.alpha { t.target } else { rounded };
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
            (t.inside, t.hover) = (false, None);
            self.d.place_toast(AWAY);
        }
    }

    /// It is there: stay, or go.
    fn hold_toast(&mut self, now: f64) {
        self.toast.fullscreen |= self.d.fullscreen().is_some(); // a game started under it
        let hovered = !self.toast.fullscreen && self.d.pane_at_cursor() == Some(Pane::Toast);
        if hovered != self.toast.inside {
            // it came under a resting mouse, or Leave got lost
            self.toast.inside = hovered;
            self.toast.hover = self.toast.hover.filter(|_| hovered);
            self.refresh_toast(now);
        }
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

    /// The button of a song's toast at a place in its window.
    fn toast_button(&self, (x, y): (i32, i32)) -> Option<Hit> {
        let (t, s) = (&self.toast, self.scale());
        let (x, y) = (x as f64 / s, y as f64 / s);
        let shown = t.shows == Shows::Song && t.inside;
        let mut boxes = toast_buttons(self.player.st.ok && self.lists.web.can_like()).into_iter();
        let on = |b: &crate::widget::HitBox| (b.x0..b.x1).contains(&x) && (b.y0..b.y1).contains(&y);
        boxes.find(|b| t.shows != Shows::Message && (shown || b.hit == Hit::Next) && on(b)).map(|b| b.hit)
    }

    /// The mouse is at this place of the toast; None: it left.
    fn toast_mouse(&mut self, at: Option<(i32, i32)>, now: f64) {
        self.toast.inside = at.is_some() && !self.toast.fullscreen;
        self.toast.hover = at.and_then(|at| self.toast_button(at));
        self.d.set_cursor(Pane::Toast, self.toast.hover.is_some());
        self.refresh_toast(now);
    }

    pub(super) fn toast_event(&mut self, e: Event, now: f64) {
        let at = match e {
            Event::Move { x, y, .. } => return self.toast_mouse(Some((x, y)), now),
            Event::Leave => return self.toast_mouse(None, now),
            // a fast second click counts as another one
            Event::Press { x, y, .. } | Event::DoubleClick { x, y, .. } => (x, y),
            Event::RightClick { .. } if self.toast.target > 0 => return self.hide_toast(now),
            _ => return,
        };
        if self.toast.target == 0 {
            return;
        }
        if let Some(hit) = self.toast_button(at) {
            match hit {
                Hit::Next => {
                    self.d.send(Command::Next);
                    self.toast.until = now + 0.6;
                }
                Hit::Like if !self.like() => self.lists.web.refresh_now(), // not known yet which song it is
                Hit::Like => {}
                _ => self.act(hit, now),
            }
            return self.refresh_toast(now);
        }
        if self.toast.fullscreen {
            return; // meant for the game: clicks go through again a moment after leaving the button
        }
        let (search, open) = (self.toast.search.take(), self.toast.shows != Shows::Message && is_on(&self.cfg, "toast_open"));
        self.hide_toast(now);
        if let Some(query) = search {
            self.search(&query);
        } else if open {
            self.d.open_spotify(None, None);
        }
    }

    /// The play count of the last song toast (tests).
    pub fn toast_plays(&self) -> Option<u64> {
        self.toast.plays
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
            // it may only start the same song again
            Shortcut::Prev => (Message { icon: icon::PREV, text: say("hk_prev"), ..Message::default() }, 0.9),
            _ if is_on(&self.cfg, "notify") => return, // the new song's toast says it
            Shortcut::Next => (Message { icon: icon::NEXT, text: say("hk_next"), ..Message::default() }, 0.9),
            Shortcut::Like | Shortcut::Search => return, // they show it themselves
        };
        self.say(m, seconds, fullscreen, now);
    }
}
