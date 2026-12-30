//! The open windows with a title bar, and what they ask for.

use super::{App, Desktop, Pane, text};
use crate::dialog::alarm::AlarmDialog;
use crate::dialog::connect::ConnectDialog;
use crate::dialog::history::HistoryDialog;
use crate::dialog::recap::RecapDialog;
use crate::dialog::search::SearchDialog;
use crate::dialog::song::{Known, SongDialog};
use crate::dialog::{Deed, Dialog, Kind, Outcome};
use crate::index::{Index, song_totals};
use crate::job::Job;
use crate::palette::Palette;
use crate::picture::write_png;
use crate::summary::{Period, year_data};
use crate::web::REDIRECT_URI;
use crate::widget::{Look, Track, scheme};
use crate::win::ask::{Answer, Ask};
use crate::win::window::Event;

pub enum Open {
    Alarm(AlarmDialog),
    Connect(ConnectDialog),
    Recap(RecapDialog),
    Search(Box<SearchDialog>),
    Song(Box<SongDialog>),
    History(Box<HistoryDialog>),
}

/// What a question to the user was about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    SaveRecap,
    Import,
    DeleteImport,
    /// It was only told something.
    Nothing,
}

impl Open {
    pub fn kind(&self) -> Kind {
        match self {
            Open::Alarm(_) => Kind::Alarm,
            Open::Connect(_) => Kind::Connect,
            Open::Recap(_) => Kind::Recap,
            Open::Search(_) => Kind::Search,
            Open::Song(_) => Kind::Song,
            Open::History(_) => Kind::History,
        }
    }

    pub fn any(&mut self) -> &mut dyn Dialog {
        match self {
            Open::Search(d) => &mut **d,
            Open::Song(d) => &mut **d,
            Open::History(d) => &mut **d,
            Open::Alarm(d) => d,
            Open::Connect(d) => d,
            Open::Recap(d) => d,
        }
    }

    pub fn any_ref(&self) -> &dyn Dialog {
        match self {
            Open::Search(d) => &**d,
            Open::Song(d) => &**d,
            Open::History(d) => &**d,
            Open::Alarm(d) => d,
            Open::Connect(d) => d,
            Open::Recap(d) => d,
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

    pub(super) fn open_connect(&mut self) {
        if self.raised(Kind::Connect) {
            return;
        }
        let ((look, pal), again) = (self.dialog_colors(), self.lists.web.session().connected());
        let client_id = text(&self.cfg, "client_id");
        self.open(Open::Connect(ConnectDialog::new(&look, pal, self.dpi, again)), &client_id);
    }

    /// Say how the login goes, if its window is still open.
    pub(super) fn tell_connect(&mut self, status: String, close_at: Option<f64>) {
        let Some(Open::Connect(d)) = self.dialogs.iter_mut().find(|d| d.kind() == Kind::Connect) else { return };
        d.tell(status);
        close_at.into_iter().for_each(|t| d.close_at(t));
        self.redraw_dialog(Kind::Connect);
    }

    pub(super) fn open_search(&mut self) {
        if self.raised(Kind::Search) {
            return;
        }
        let ((look, pal), connected) = (self.dialog_colors(), self.lists.web.session().connected());
        self.open(Open::Search(Box::new(SearchDialog::new(&look, pal, self.dpi, connected))), "");
    }

    fn search_window(&mut self) -> Option<&mut SearchDialog> {
        self.dialogs.iter_mut().find_map(|d| if let Open::Search(d) = d { Some(&mut **d) } else { None })
    }

    /// Play a song that was found, or add it to the queue.
    fn send_song(&mut self, uri: String, to_queue: bool, now: f64) {
        let web = self.lists.web.clone();
        let allowed = web.can_control();
        if !allowed && !to_queue {
            self.d.open_spotify(Some(&uri), None);
        }
        let Some(d) = self.search_window() else { return };
        if !allowed {
            d.need_permission();
            return self.redraw_dialog(Kind::Search);
        }
        let sent = uri.clone();
        let job = Job::start(move || if to_queue { web.queue_song(&sent) } else { web.play_song(&sent) });
        d.send_with(job, uri, to_queue, now);
    }

    /// Totals of the whole listening history; not kept, it is large.
    fn index(&self) -> Index {
        Index::new(&self.stats.file.days, &self.lists.imported)
    }

    pub(super) fn open_history(&mut self, now: f64) {
        if self.raised(Kind::History) {
            return;
        }
        let ((look, pal), index) = (self.dialog_colors(), self.index());
        let empty = self.stats.file.days.is_empty() && self.lists.imported.is_empty();
        self.open(Open::History(Box::new(HistoryDialog::new(&look, pal, self.dpi, index, empty, self.room(), now))), "");
    }

    pub(super) fn open_song(&mut self, now: f64) {
        if self.raised(Kind::Song) {
            return;
        }
        let secs = self.player.position(now, self.d.utc()).1;
        let (Track::Live(song) | Track::Offline(song)) = self.player.track() else { return };
        let web = self.lists.web.clone();
        let heard = song_totals(&self.stats.file.days, &self.lists.imported, song.title, song.artist);
        let heard = heard.map(|t| t.describe("", self.look().lang));
        let known = Known {
            title: song.title.into(),
            artist: song.artist.into(),
            album: song.album.into(),
            id: self.song_id(song.title),
            secs,
            liked: web.liked_state(song.title),
            heard: heard.unwrap_or_else(|| self.t("sd_first")).trim().into(),
        };
        let id = known.id.clone().filter(|_| web.session().connected());
        let lookup = id.map(|id| Job::start(move || web.track(&id)));
        let (look, pal) = self.dialog_colors();
        let d = SongDialog::new(&look, pal, self.dpi, known, self.widget.cover(), lookup, now);
        self.open(Open::Song(Box::new(d)), "");
    }

    /// How high a window's content may be to fit on every screen, together with its title bar and edges.
    fn room(&self) -> i32 {
        let lowest = self.d.monitors().iter().map(|m| m.work.bottom - m.work.top).min().unwrap_or(i32::MAX);
        lowest - (40.0 * self.dpi) as i32
    }

    pub(super) fn open_recap(&mut self) {
        let Period::Year(year) = self.stats_view().period else { return };
        if self.raised(Kind::Recap) {
            return;
        }
        let data = year_data(&self.stats.file.days, &self.lists.imported, year);
        let ((look, pal), picture) = (self.dialog_colors(), self.widget.recap(year, &data));
        self.open(Open::Recap(RecapDialog::new(&look, pal, self.dpi, year, picture, self.room())), "");
    }

    fn recap(&mut self) -> Option<&mut RecapDialog> {
        self.dialogs.iter_mut().find_map(|d| if let Open::Recap(d) = d { Some(d) } else { None })
    }

    fn tell_recap(&mut self, status: String) {
        if let Some(d) = self.recap() {
            d.tell(status);
            self.redraw_dialog(Kind::Recap);
        }
    }

    /// Ask the user; if there is a question already, that one comes to the front.
    pub(super) fn ask(&mut self, about: Asked, question: Ask) {
        if self.asked.is_some() {
            return self.d.raise_question();
        }
        self.asked = Some(about);
        self.d.ask(question);
    }

    /// Each tick: did the user answer?
    pub(super) fn follow_question(&mut self, now: f64) {
        if self.asked.is_none() {
            return;
        }
        let Some(answer) = self.d.answer() else { return };
        match (self.asked.take(), answer) {
            (Some(Asked::SaveRecap), Answer::Files(files)) => {
                let (Some(path), Some(d)) = (files.first(), self.recap()) else { return };
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let status = write_png(path, &d.picture).map_or_else(|e| e.to_string(), |_| format!("✓ {name}"));
                self.tell_recap(status);
            }
            (Some(Asked::Import), Answer::Files(files)) => self.start_import(files),
            (Some(Asked::DeleteImport), Answer::Yes) => self.delete_import(now),
            _ => {}
        }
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
            Outcome::Do(deed) => {
                self.redraw_dialog(kind);
                self.do_deed(deed, now);
            }
        }
    }

    pub(super) fn do_deed(&mut self, deed: Deed, now: f64) {
        match deed {
            Deed::SaveAlarm { on, time } => {
                self.cfg.set("alarm", serde_json::json!({ "on": on, "time": time }));
                self.cfg.save();
                self.sound.reset_alarm();
                self.close_dialog(Kind::Alarm);
            }
            Deed::Connect(client_id) => self.start_login(&client_id, now),
            Deed::CopyRedirect => {
                if self.d.copy_text(REDIRECT_URI) {
                    self.tell_connect(self.t("dlg_copied"), None);
                }
            }
            Deed::CopyRecap => {
                let Some(img) = self.recap().map(|d| d.picture.clone()) else { return };
                if self.d.copy_picture(&img) {
                    self.tell_recap(self.t("wr_copied"));
                }
            }
            Deed::SaveRecap => {
                if let Some(year) = self.recap().map(|d| d.year) {
                    self.ask(Asked::SaveRecap, Ask::SaveFile { name: format!("spotify-{year}.png") });
                }
            }
            Deed::Search(text) => {
                let web = self.lists.web.clone();
                if !web.session().connected() {
                    return; // the window says so already
                }
                let Some(d) = self.search_window() else { return };
                d.search_with(Job::start(move || web.search(&text)), now);
                self.redraw_dialog(Kind::Search);
            }
            Deed::PlaySong(uri) => self.send_song(uri, false, now),
            Deed::QueueSong(uri) => self.send_song(uri, true, now),
            Deed::Show { uri, web } => self.d.open_spotify(Some(&uri), web.as_deref()),
            Deed::OpenPage(hit) => self.open_page(hit),
            Deed::SearchSpotify(text) => self.search(&text),
            Deed::RenewIndex => {
                if !self.dialogs.iter().any(|d| d.kind() == Kind::History) {
                    return; // the totals take a moment with a large history
                }
                let index = self.index();
                let open = self.dialogs.iter_mut().find_map(|d| if let Open::History(d) = d { Some(d) } else { None });
                if let Some(d) = open {
                    d.set_index(index, now);
                }
                self.redraw_dialog(Kind::History);
            }
            Deed::CopyLink(link) => {
                if self.d.copy_text(&link) {
                    let done = self.t("sh_link_ok");
                    self.dialogs.iter_mut().for_each(|d| if let Open::Song(d) = d { d.tell(done.clone()) });
                    self.redraw_dialog(Kind::Song);
                }
            }
            Deed::Reconnect => {
                self.close_dialog(Kind::Search);
                self.open_connect();
            }
            Deed::Dashboard => self.d.open_url("https://developer.spotify.com/dashboard"),
        }
    }
}
