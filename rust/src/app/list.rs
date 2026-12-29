//! The card below the widget at work: which list is shown, where its rows come from, and what a
//! click on them does.

use super::{App, Desktop, is_on, number, text};
use crate::config::Config;
use crate::draw::image::{Rgb, Rgba};
use crate::draw::painter::Ui;
use crate::fmt::{fmt_time, time_ago};
use crate::history::{History, Played};
use crate::import::load_imported_history;
use crate::lang::{Lang, t_in};
use crate::lyrics::{Lyrics, LyricsState, line_at, shift};
use crate::media::Command;
use crate::menu::icon;
use crate::net::Http;
use crate::paths::AppPaths;
use crate::picture::decode;
use crate::summary::{Days, Period, last_year_today, since, summary};
use crate::web::{ListError, Web};
use crate::widget::{Body, Hit, LIST_TOP, ListRow, ListView, LyricsView, Message, Song, StatsView, Tab, Thumb, Top, Track, Widget};
use crate::win::spotify::search_links;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{Local, NaiveDate};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// Seconds of the cross-fade to another tab, period, …
const FADE: f64 = 0.2;

/// What the numbers of Stats were counted for: they are counted again each minute.
type Counted = (Period, Top, Lang, NaiveDate, i64);

pub(super) struct Lists {
    pub web: Arc<Web>,
    lyrics: Lyrics,
    history: History,
    pub imported: Days,
    /// Grows with each import and deletion.
    import_no: u32,
    /// First row shown of Recent and Playlists.
    first: usize,
    thumbs: Thumbs,
    stats: Option<(Counted, Rc<StatsView>)>,
    /// Ask for the queue again then: the skips to a picked song are done.
    pub refresh_due: Option<f64>,
}

/// Covers as shown in the rows, by address or song.
#[derive(Default)]
struct Thumbs {
    made: HashMap<String, Rc<Rgba>>,
    /// They were made for this design and size.
    look: Option<(Ui, f64)>,
}

impl Thumbs {
    fn get(&mut self, key: &str, widget: &mut Widget, look: (Ui, f64), cover: impl FnOnce() -> Option<Arc<Rgb>>) -> Thumb {
        if self.look != Some(look) || self.made.len() > 80 {
            self.made.clear();
            self.look = Some(look);
        }
        if let Some(thumb) = self.made.get(key) {
            return Thumb::Cover(thumb.clone());
        }
        let Some(cover) = cover() else { return Thumb::Empty };
        let thumb = Rc::new(widget.thumb(&cover));
        self.made.insert(key.into(), thumb.clone());
        Thumb::Cover(thumb)
    }
}

/// What the list was drawn from, besides the version of `Web`.
#[derive(PartialEq)]
pub(super) struct ListKey {
    tab: Tab,
    collapsed: bool,
    rows: usize,
    first: usize,
    history: u64,
    lyrics: Option<(u64, Option<usize>, f64)>,
    stats: (Period, Top),
    /// Which import they come from.
    imported: u32,
    /// Times like "5 min ago" and the numbers move on.
    minute: Option<i64>,
}

impl Lists {
    pub fn new(paths: &AppPaths, cfg: &Arc<Config>, http: Arc<dyn Http>) -> Lists {
        Lists {
            web: Web::start(cfg.clone(), http.clone(), paths.cache.clone()),
            lyrics: Lyrics::new(http, paths.cache.clone()),
            history: History::load(&paths.history),
            imported: load_imported_history(&paths.stats_import),
            import_no: 0,
            first: 0,
            thumbs: Thumbs::default(),
            stats: None,
            refresh_due: None,
        }
    }

    pub fn set_imported(&mut self, days: Days) {
        self.imported = days;
        self.import_no += 1;
        self.stats = None;
    }
}

/// The user's choice of rows.
fn rows(cfg: &Config) -> usize {
    number(cfg, "queue_rows", 3.0).clamp(1.0, 5.0) as usize
}

/// The key and the seconds of the lyrics' timing for each song.
fn timings(cfg: &Config) -> Map<String, Value> {
    cfg.get("lyrics_off").and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

impl<D: Desktop> App<D> {
    fn tab(&self) -> Tab {
        Tab::from_config(&text(&self.cfg, "list_tab"))
    }

    fn period(&self) -> Period {
        Period::from_config(&text(&self.cfg, "stats_period"))
    }

    /// The tab whose list is on the screen.
    fn open_tab(&self) -> Option<Tab> {
        let on = |key| is_on(&self.cfg, key);
        (on("show_queue") && !on("mini") && !on("queue_collapsed")).then(|| self.tab())
    }

    /// Each tick: tell the lists what is playing and which of them is on the screen.
    pub(super) fn feed_lists(&mut self, now: f64, playing: bool) {
        let tab = self.open_tab();
        self.lists.web.watch(tab == Some(Tab::Queue));
        if tab == Some(Tab::Lists) {
            self.lists.web.load_playlists();
        }
        if let Some(uri) = self.lists.web.take_refused() {
            self.d.open_spotify(Some(&uri), None);
        }
        if self.lists.web.take_device_failed() {
            let text = self.t("dev_switch_err");
            self.say(Message { icon: icon::DEVICE, text, ..Message::default() }, 1.4, None, now);
        }
        let st = &self.player.st;
        if !st.ok || self.player.skipping() {
            return; // nothing for the songs in between
        }
        if tab == Some(Tab::Lyrics) {
            self.lists.lyrics.request(&st.title, &st.artist, &st.album, st.end, now);
        }
        self.lists.web.follow((&st.title, &st.artist), playing);
        if st.art_changed && !st.title.is_empty() {
            let song = Song { title: &st.title, artist: &st.artist, album: &st.album };
            self.lists.history.add(song, self.widget.cover(), self.d.utc());
        }
    }

    pub(super) fn wake_lists(&mut self, now: f64) {
        if self.lists.refresh_due.take_if(|t| *t <= now).is_some() {
            self.lists.web.refresh_now();
        }
    }

    // ---- what is shown

    /// Lyrics, their timing and the line being sung now.
    fn line_now(&mut self, now: f64) -> (f64, Option<usize>) {
        let (key, found) = self.lists.lyrics.now();
        let offset = key.and_then(|k| timings(&self.cfg).get(&k)?.as_f64()).unwrap_or(0.0);
        let (pos, _) = self.player.position(now, self.d.utc());
        (offset, found.and_then(|f| line_at(&f.lines, pos, offset)))
    }

    fn minute(&self) -> i64 {
        (self.d.utc() / 60.0) as i64
    }

    pub(super) fn list_key(&mut self, now: f64) -> Option<ListKey> {
        if !is_on(&self.cfg, "show_queue") || is_on(&self.cfg, "mini") {
            return None;
        }
        let tab = self.tab();
        let lyrics = (tab == Tab::Lyrics).then(|| {
            let (offset, line) = self.line_now(now);
            (self.lists.lyrics.version(), line, offset)
        });
        Some(ListKey {
            tab,
            collapsed: is_on(&self.cfg, "queue_collapsed"),
            rows: rows(&self.cfg),
            first: self.lists.first,
            history: self.lists.history.version(),
            lyrics,
            stats: (self.period(), Top::from_config(&text(&self.cfg, "stats_list"))),
            imported: self.lists.import_no,
            minute: matches!(tab, Tab::Recent | Tab::Stats).then(|| self.minute()),
        })
    }

    pub(super) fn list_view(&mut self, now: f64) -> Option<ListView> {
        let ListKey { tab, collapsed, rows, .. } = self.list_key(now)?;
        let body = match tab {
            _ if collapsed => Body::Text(String::new()), // not seen
            Tab::Queue => self.queue_body(rows),
            Tab::Recent => self.recent_body(rows),
            Tab::Lists => self.playlists_body(rows),
            Tab::Lyrics => self.lyrics_body(now),
            Tab::Stats => Body::Stats(self.stats_view()),
        };
        Some(ListView { tab, collapsed, rows, body })
    }

    fn thumb(&mut self, url: Option<&str>) -> Thumb {
        let (look, web) = (self.look(), &self.lists.web);
        url.map_or(Thumb::Empty, |url| {
            self.lists.thumbs.get(url, &mut self.widget, (look.ui, look.scale), || web.cover(url))
        })
    }

    fn queue_body(&mut self, rows: usize) -> Body {
        let lists = self.lists.web.lists();
        if !lists.connected {
            return Body::Connect([self.t("connect_line1"), self.t("connect_line2")]);
        }
        let offline = lists.offline();
        let queue = lists.queue.as_deref().unwrap_or_default();
        if queue.is_empty() {
            return Body::Text(match lists.error {
                Some(ListError::Denied) => self.t("err_denied"),
                Some(ListError::Http(code)) => t_in(self.look().lang, "err_http", &[("code", &code.to_string())]),
                None if lists.net_down => self.t("offline"),
                None => self.t(if lists.queue.is_none() { "loading" } else { "queue_empty" }),
            });
        }
        let row = |song: &crate::web::QueueItem| ListRow {
            title: song.name.clone(),
            sub: song.sub.clone(),
            right: if song.dur > 0.0 { fmt_time(song.dur) } else { String::new() },
            thumb: self.thumb(song.url.as_deref()),
        };
        Body::Rows { rows: queue.iter().take(rows).map(row).collect(), offline, scroll: None }
    }

    /// The songs played before the one on the screen.
    fn recent(&self) -> Vec<&Played> {
        let shown = match self.player.track() {
            Track::Live(s) | Track::Offline(s) => Some((s.title, s.artist)),
            Track::None => None,
        };
        self.lists.history.others(shown)
    }

    /// The first of `rows` rows shown out of `all`.
    fn first_row(&self, all: usize, rows: usize) -> usize {
        self.lists.first.min(all.saturating_sub(rows))
    }

    fn recent_body(&mut self, rows: usize) -> Body {
        let songs = self.recent();
        let all = songs.len();
        if all == 0 {
            return Body::Text(self.t("recent_empty"));
        }
        let first = self.first_row(all, rows);
        let songs: Vec<Played> = songs.into_iter().skip(first).take(rows).cloned().collect();
        let look = self.look();
        let now = self.d.utc();
        let row = |song: Played| {
            let thumb = song.art.as_ref().map_or(Thumb::Empty, |art| {
                let key = format!("{}\t{}\t{}", song.title, song.artist, song.t);
                let cover = || decode(&STANDARD.decode(art).ok()?).map(Arc::new);
                self.lists.thumbs.get(&key, &mut self.widget, (look.ui, look.scale), cover)
            });
            ListRow { right: time_ago(song.t, now, look.lang), title: song.title, sub: song.artist, thumb }
        };
        Body::Rows { rows: songs.into_iter().map(row).collect(), offline: false, scroll: Some((first, all)) }
    }

    fn playlists_body(&mut self, rows: usize) -> Body {
        let lists = self.lists.web.lists();
        if !lists.connected || !self.lists.web.has_playlists() {
            let how = if lists.connected { "pl_re2" } else { "connect_line2" };
            return Body::Connect([self.t("pl_need1"), self.t(how)]);
        }
        let offline = lists.offline();
        let all = lists.playlists.as_deref().unwrap_or_default();
        if all.is_empty() {
            return Body::Text(self.t(match lists.playlists {
                _ if lists.playlists_failed => "pl_err",
                None => "loading",
                Some(_) => "pl_empty",
            }));
        }
        let first = self.first_row(all.len(), rows);
        let shown = &all[first..(first + rows).min(all.len())];
        let urls: Vec<_> = shown.iter().filter_map(|p| p.url.as_deref()).collect();
        self.lists.web.want_covers(&urls);
        let lang = self.look().lang;
        let row = |p: &crate::web::Playlist| ListRow {
            title: p.name.clone(),
            sub: p.sub.clone(),
            right: p.n.map_or(String::new(), |n| t_in(lang, "pl_n", &[("n", &n.to_string())])),
            thumb: self.thumb(p.url.as_deref()),
        };
        Body::Rows { rows: shown.iter().map(row).collect(), offline, scroll: Some((first, all.len())) }
    }

    fn lyrics_body(&mut self, now: f64) -> Body {
        let (offset, current) = self.line_now(now);
        let (_, found) = self.lists.lyrics.now();
        let message = match found.as_ref().map(|f| f.state) {
            _ if self.player.track() == Track::None => Some("waiting_title"),
            Some(LyricsState::Loading) => Some("ly_loading"),
            Some(LyricsState::None) => Some("ly_none"),
            Some(LyricsState::Instrumental) => Some("ly_instr"),
            Some(LyricsState::Failed) => Some("ly_err"),
            Some(LyricsState::Offline) => Some("offline"),
            Some(LyricsState::Ok) | None => None,
        };
        Body::Lyrics(LyricsView {
            message: message.map(|key| self.t(key)),
            synced: found.as_ref().is_some_and(|f| f.synced),
            lines: found.map(|f| f.lines).unwrap_or_default(),
            current,
            offset,
        })
    }

    pub(super) fn stats_view(&mut self) -> Rc<StatsView> {
        let (lang, today) = (self.look().lang, Local::now().date_naive());
        let (period, top) = (self.period(), Top::from_config(&text(&self.cfg, "stats_list")));
        let key = (period, top, lang, today, self.minute());
        if let Some((_, view)) = self.lists.stats.as_ref().filter(|(k, _)| *k == key) {
            return view.clone();
        }
        let (live, imported) = (&self.stats.file.days, &self.lists.imported);
        let sum = summary(live, imported, period, today, lang);
        let view = Rc::new(StatsView {
            since: sum.top_artists.iter().map(|(a, _)| since(live, imported, a, lang)).collect(),
            sum,
            period,
            top,
            last_year: last_year_today(live, imported, today).map(|(title, ..)| title),
        });
        self.lists.stats = Some((key, view.clone()));
        view
    }

    // ---- clicks and the wheel

    /// Does the card change with this click, so that it needs a cross-fade?
    pub(super) fn is_animated(&self, hit: Hit) -> bool {
        match hit {
            Hit::Tab(_) | Hit::Collapse | Hit::Period(_) | Hit::PeriodUp | Hit::Bar(_) | Hit::Top(_) => true,
            Hit::Row(_) => self.tab() == Tab::Queue, // a picked song
            _ => false,
        }
    }

    pub(super) fn act_animated(&mut self, hit: Hit, now: f64) {
        self.change_view(now, FADE, |app| app.act(hit, now));
    }

    fn choose(&self, key: &str, value: Value) {
        self.cfg.set(key, value);
        self.cfg.save();
    }

    pub(super) fn act_list(&mut self, hit: Hit, now: f64) {
        match hit {
            Hit::Tab(tab) => {
                if tab != self.tab() {
                    self.lists.first = 0;
                }
                self.cfg.set("list_tab", tab.name().into());
                self.choose("queue_collapsed", false.into());
            }
            Hit::Collapse => self.choose("queue_collapsed", (!is_on(&self.cfg, "queue_collapsed")).into()),
            Hit::Row(i) => match self.tab() {
                Tab::Recent => {
                    let first = self.first_row(self.recent().len(), rows(&self.cfg));
                    let query = self.recent().get(first + i).map(|s| format!("{} {}", s.title, s.artist));
                    self.search(&query.unwrap_or_default());
                }
                Tab::Lists => self.play_list(i),
                _ => self.pick(i, now),
            },
            Hit::Line(i) => {
                let (offset, _) = self.line_now(now);
                let (_, found) = self.lists.lyrics.now();
                if let Some((Some(time), _)) = found.as_ref().and_then(|f| f.lines.get(i)) {
                    self.seek((time + offset).max(0.0), now);
                }
            }
            Hit::Earlier => self.shift_lyrics(-0.25),
            Hit::InTime => self.shift_lyrics(0.0),
            Hit::Later => self.shift_lyrics(0.25),
            Hit::Period(p) => self.choose("stats_period", p.to_config().into()),
            Hit::PeriodUp => {
                let up = self.stats_view().sum.up;
                self.open_period(up);
            }
            Hit::Bar(i) => {
                let opens = self.stats_view().sum.bars.get(i).and_then(|b| b.opens);
                self.open_period(opens);
            }
            Hit::Top(top) => self.choose("stats_list", top.name().into()),
            Hit::TopRow(i) => {
                let st = self.stats_view();
                let query = if st.top == Top::Artists {
                    st.sum.top_artists.get(i).map(|(a, _)| a.clone())
                } else {
                    st.sum.top_tracks.get(i).map(|(t, a, _)| format!("{t} {a}"))
                };
                self.search(&query.unwrap_or_default());
            }
            Hit::Recap => self.open_recap(),
            Hit::SearchHistory => self.open_history(now),
            Hit::LastYear => {
                let (live, imported) = (&self.stats.file.days, &self.lists.imported);
                let song = last_year_today(live, imported, Local::now().date_naive());
                self.search(&song.map_or(String::new(), |(title, artist, _)| format!("{title} {artist}")));
            }
            _ => {}
        }
    }

    fn open_period(&self, period: Option<Period>) {
        if let Some(period) = period {
            self.choose("stats_period", period.to_config().into());
        }
    }

    /// Search inside Spotify.
    pub(super) fn search(&mut self, query: &str) {
        if !query.trim().is_empty() {
            let (uri, web) = search_links(query.trim());
            self.d.open_spotify(Some(&uri), Some(&web));
        }
    }

    fn shift_lyrics(&mut self, step: f64) {
        let Some(key) = self.lists.lyrics.now().0 else { return };
        let mut all = timings(&self.cfg);
        let offset = shift(all.shift_remove(&key).and_then(|v| v.as_f64()).unwrap_or(0.0), step);
        if offset != 0.0 {
            all.insert(key, json!(offset));
        }
        self.choose("lyrics_off", all.into());
    }

    fn play_list(&mut self, row: usize) {
        let all = self.lists.web.lists().playlists.unwrap_or_default();
        let first = self.first_row(all.len(), rows(&self.cfg));
        let Some(list) = all.get(first + row) else { return };
        if self.lists.web.can_control() {
            self.lists.web.play(&list.uri);
        } else {
            self.d.open_spotify(Some(&list.uri), None); // no permission: Spotify itself can
        }
    }

    /// Skip to a song of the queue. It shows at once, before Spotify is there.
    fn pick(&mut self, row: usize, now: f64) {
        let lists = self.lists.web.lists();
        if lists.stale {
            return self.lists.web.refresh_now(); // the saved list isn't Spotify's real queue
        }
        let Some(song) = lists.queue.as_ref().and_then(|q| q.get(row)) else { return };
        let n = row + 1;
        self.player.pick(&song.name, &song.sub, n, now);
        if let Some(cover) = song.url.as_ref().and_then(|url| self.lists.web.cover(url)) {
            self.set_cover(Some((*cover).clone()));
        }
        self.player.hold_seek(0.0, now);
        self.lists.web.pop_queue(n);
        self.d.send(Command::Skip(n));
        // not earlier: the old list would come back for a moment
        self.lists.refresh_due = Some(now + 0.3 * n as f64);
    }

    /// The wheel over Recent or Playlists; false if it isn't.
    pub(super) fn scroll_list(&mut self, y: f64, up: bool, now: f64) -> bool {
        let all = match self.open_tab() {
            _ if y <= LIST_TOP => return false,
            Some(Tab::Recent) => self.recent().len(),
            Some(Tab::Lists) => self.lists.web.lists().playlists.map_or(0, |p| p.len()),
            _ => return false,
        };
        let rows = rows(&self.cfg);
        let first = self.first_row(all, rows);
        let to = if up { first.saturating_sub(1) } else { (first + 1).min(all.saturating_sub(rows)) };
        if to != first {
            self.lists.first = to;
            self.set_hover(None, now);
            self.render(now);
        }
        true
    }
}
