//! Find a song on Spotify, and play it or add it to the queue.

use super::sheet::{PAD, ROOM, Sheet, SheetEvent};
use super::{ButtonKind, Deed, Dialog, Field, Kit, Outcome};
use crate::draw::image::{Rgb, Rgba};
use crate::fmt::fmt_time;
use crate::job::Job;
use crate::lang::{Lang, t_in};
use crate::log::log;
use crate::palette::{Palette, Rgb as Color};
use crate::web::{FoundSong, WebError};
use crate::widget::Look;
use crate::win::window::Event;
use std::rc::Rc;
use std::sync::Arc;

pub type Found = Result<Vec<(FoundSong, Option<Arc<Rgb>>)>, WebError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Play(usize),
    Queue(usize),
    Connect,
}

const WIDTH: f64 = 480.0;
/// Seconds between two looks whether an answer is here.
const LOOK: f64 = 0.12;

struct Sending {
    job: Job<Result<(), WebError>>,
    uri: String,
    to_queue: bool,
}

pub struct SearchDialog {
    kit: Kit,
    sheet: Sheet<Spot>,
    lang: Lang,
    connected: bool,
    /// Show the button that leads to the connect window.
    offer: bool,
    query: String,
    songs: Vec<(FoundSong, Option<Rc<Rgba>>)>,
    status: String,
    field_at: (i32, i32),
    // on other threads; a new one takes the place of the old one, whose answer is lost
    searching: Option<Job<Found>>,
    sending: Option<Sending>,
    look_at: f64,
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

impl SearchDialog {
    pub fn new(look: &Look, pal: Palette, s: f64, connected: bool) -> SearchDialog {
        let mut d = SearchDialog {
            kit: Kit::new(look, s, pal),
            sheet: Sheet::default(),
            lang: look.lang,
            connected,
            offer: !connected,
            query: String::new(),
            songs: Vec::new(),
            status: String::new(),
            field_at: (0, 0),
            searching: None,
            sending: None,
            look_at: 0.0,
        };
        d.tell(if connected { "" } else { "s_need" });
        d
    }

    fn t(&self, key: &str) -> String {
        t_in(self.lang, key, &[])
    }

    fn lay_out(&mut self) {
        let [title, hint, play, queue, connect] = ["s_title", "s_hint", "s_play", "s_queue", "connect_btn"].map(|k| self.t(k));
        let (play, queue) = (format!("▶ {play}"), format!("＋ {queue}"));
        let (kit, s) = (&mut self.kit, &mut self.sheet);
        let [ink, dim] = ["on_surface", "on_surface_variant"].map(|c| kit.pal[c]);
        let (filled, tonal) = ((ButtonKind::Filled, true), (ButtonKind::Tonal, true));
        let (x, mut y) = PAD;
        s.clear();
        let (w, h) = s.text(kit, (x, y), &title, (15, true), ink, None);
        y += h + 2;
        let (w2, h) = s.text(kit, (x, y), &hint, (9, false), dim, None);
        y += h + 8;
        self.field_at = (x, y);
        let (w3, h) = s.field(kit, (x, y), WIDTH);
        y += h + 10;
        let mut wide = w.max(w2).max(w3);

        // one row: cover, two lines of text, two buttons at the right edge of the widest row
        const COVER: i32 = 40 + 4; // with the room around it
        let (play_w, queue_w) = (kit.button_size(&play, filled).0, kit.button_size(&queue, tonal));
        let buttons = play_w + 6 + queue_w.0;
        let mut ends = Vec::new();
        for (song, cover) in &self.songs {
            let left = x + if cover.is_some() { COVER + 10 } else { 0 };
            let (name_h, artist_h) = (kit.line((10, true)) + 2 * ROOM, kit.line((9, false)) + 2 * ROOM);
            let high = (name_h + artist_h).max(queue_w.1).max(if cover.is_some() { COVER } else { 0 });
            y += 3;
            if let Some(img) = cover {
                s.picture((x + 2, y + (high - 40) / 2), img.clone());
            }
            let top = y + (high - name_h - artist_h) / 2;
            let w = s.text(kit, (left, top), &cut(&song.name, 48), (10, true), ink, None).0;
            let artist = format!("{}  ·  {}", cut(&song.artist, 40), fmt_time(song.secs));
            let w = w.max(s.text(kit, (left, top + name_h), &artist, (9, false), dim, None).0);
            wide = wide.max(left - x + w + buttons);
            ends.push(y + (high - queue_w.1) / 2);
            y += high + 3;
        }
        let right = x + wide;
        for (i, y) in ends.into_iter().enumerate() {
            s.buttons_from_right(kit, (right, y), 6, &[(&queue, tonal, Spot::Queue(i)), (&play, filled, Spot::Play(i))]);
        }
        y += 8;
        y += s.text(kit, (x, y), &self.status, (9, false), dim, Some(420)).1;
        if self.offer {
            y += 8;
            y += s.buttons_from_right(kit, (right, y), 0, &[(&connect, (ButtonKind::Filled, false), Spot::Connect)]).1;
        }
        s.size = ((wide + 2 * PAD.0) as usize, (y + PAD.1) as usize);
    }

    /// Show this text of ours; "": none.
    fn tell(&mut self, key: &str) {
        self.status = if key.is_empty() { String::new() } else { self.t(key) };
        self.lay_out();
    }

    fn tell_error(&mut self, e: Option<&WebError>) {
        let code = e.and_then(WebError::code).map_or("?".into(), |c| c.to_string());
        self.status = t_in(self.lang, "err_http", &[("code", &code)]);
        self.lay_out();
    }

    pub fn search_with(&mut self, job: Job<Found>, now: f64) {
        (self.searching, self.look_at) = (Some(job), now + LOOK);
        self.tell("loading");
    }

    pub fn send_with(&mut self, job: Job<Result<(), WebError>>, uri: String, to_queue: bool, now: f64) {
        (self.sending, self.look_at) = (Some(Sending { job, uri, to_queue }), now + LOOK);
    }

    /// The account lacks the permission to play.
    pub fn need_permission(&mut self) {
        self.offer = true;
        self.tell("need_scope");
    }

    fn show(&mut self, found: Option<Found>) {
        match found {
            Some(Ok(songs)) => {
                let mut round = |img: Arc<Rgb>| Rc::new(self.kit.painter.rounded_image(&img, 40, 8.0));
                self.songs = songs.into_iter().map(|(song, img)| (song, img.map(&mut round))).collect();
                self.tell(if self.songs.is_empty() { "s_none" } else { "" });
            }
            Some(Err(e)) => {
                log(&format!("search: {e}"));
                self.tell_error(Some(&e));
            }
            None => self.tell_error(None),
        }
    }

    fn sent(&mut self, done: Option<Result<(), WebError>>, uri: String, to_queue: bool) -> Outcome {
        match done {
            Some(Ok(())) if to_queue => self.tell("s_queued"),
            Some(Ok(())) => {
                self.status = "▶".into();
                self.lay_out();
            }
            // no Premium, or no device that plays
            Some(Err(e)) if matches!(e.code(), Some(403 | 404)) => {
                self.tell("s_premium");
                return Outcome::Do(Deed::Show { uri, web: None });
            }
            failed => self.tell_error(failed.and_then(Result::err).as_ref()),
        }
        Outcome::Redraw
    }
}

impl Dialog for SearchDialog {
    fn title(&self) -> String {
        self.t("s_title")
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
        Some(self.kit.field(self.field_at, WIDTH, false))
    }

    fn in_field(&self) -> bool {
        self.sheet.in_field()
    }

    fn set_text(&mut self, text: String) {
        self.query = text;
    }

    fn event(&mut self, e: Event, _now: f64) -> Outcome {
        let uri = |i: usize| self.songs.get(i).map_or(String::new(), |(s, _)| s.uri.clone());
        match self.sheet.event(e) {
            SheetEvent::Nothing => Outcome::Nothing,
            SheetEvent::Redraw => Outcome::Redraw,
            SheetEvent::Close => Outcome::Close,
            SheetEvent::Submit => {
                let query = self.query.trim();
                if query.is_empty() || !self.connected { Outcome::Nothing } else { Outcome::Do(Deed::Search(query.into())) }
            }
            SheetEvent::Chosen(Spot::Play(i)) => Outcome::Do(Deed::PlaySong(uri(i))),
            SheetEvent::Chosen(Spot::Queue(i)) => Outcome::Do(Deed::QueueSong(uri(i))),
            SheetEvent::Chosen(Spot::Connect) => Outcome::Do(Deed::Reconnect),
        }
    }

    fn due(&self) -> Option<f64> {
        (self.searching.is_some() || self.sending.is_some()).then_some(self.look_at)
    }

    fn wake(&mut self, now: f64) -> Outcome {
        self.look_at = now + LOOK;
        let mut out = Outcome::Nothing;
        if let Some(found) = self.searching.as_ref().and_then(Job::take) {
            self.searching = None;
            self.show(found);
            out = Outcome::Redraw;
        }
        if let Some(done) = self.sending.as_ref().and_then(|s| s.job.take())
            && let Some(Sending { uri, to_queue, .. }) = self.sending.take()
        {
            out = self.sent(done, uri, to_queue);
        }
        out
    }

    fn texts(&self) -> Vec<&str> {
        self.sheet.texts()
    }

    fn place_of(&self, text: &str) -> Option<(i32, i32)> {
        self.sheet.place_of_text(text)
    }
}
