//! The Spotify account: queue, playlists, likes, devices. Everything slow runs on other threads;
//! `version` counts what changed.

mod covers;
mod login;
mod parse;
mod session;

pub use login::{Login, REDIRECT_URI, Settings};
pub use parse::{AlbumKind, Current, Device, FoundSong, Playlist, QueueItem, SongInfo, devices, found_songs, playlists, queue, song_info};
pub use session::{SCOPES, Session, WebError};

use crate::config::Config;
use crate::log::{log, monotonic};
use crate::draw::image::Rgb;
use crate::net::{Http, Method, Request, query, read, traffic};
use crate::picture::decode;
use crate::store::{cache_read, cache_write};
use crate::timing::poll_interval;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

const QUEUE_FILE: &str = "queue.json";
const PLAYLISTS_FILE: &str = "playlists.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    /// The account may not ask for the queue.
    Denied,
    Http(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Devices {
    Loading,
    /// Not connected.
    Need,
    Failed,
    Found(Vec<Device>),
}

/// The lists as they are now.
#[derive(Clone, Debug)]
pub struct Lists {
    pub connected: bool,
    /// No connection right now.
    pub net_down: bool,
    /// The queue is the saved one of the last run.
    pub stale: bool,
    /// None: not loaded yet.
    pub queue: Option<Vec<QueueItem>>,
    pub error: Option<ListError>,
    pub playlists: Option<Vec<Playlist>>,
    pub playlists_failed: bool,
}

impl Lists {
    /// No connection, or the list shown is the saved one.
    pub fn offline(&self) -> bool {
        self.net_down || self.stale
    }
}

#[derive(Default)]
struct Like {
    /// What the heart shows; None: not known (yet).
    shown: Option<bool>,
    /// What Spotify said last.
    known: Option<bool>,
    /// When Spotify was asked; a click makes an answer that is on its way too old.
    asked: Option<f64>,
    /// Clicks that Spotify hasn't answered.
    pending: u32,
}

#[derive(Default)]
struct State {
    queue: Option<Vec<QueueItem>>,
    stale: bool,
    error: Option<ListError>,
    net_down: bool,
    current: Option<Current>,
    /// By song id.
    likes: HashMap<String, Like>,
    playlists: Option<Vec<Playlist>>,
    playlists_failed: bool,
    /// Don't ask for the playlists before then.
    playlists_due: f64,
    devices: Option<Devices>,
    /// A playlist that Spotify didn't want to play from here.
    refused: Option<String>,
    /// The music didn't move to the chosen device.
    device_failed: bool,
    song: Option<(String, String)>,
    playing: bool,
    watching: bool,
}

/// Wakes the polling thread.
#[derive(Default)]
struct Wake(Mutex<bool>, Condvar);

impl Wake {
    fn up(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.1.notify_all();
    }

    /// Wait up to a second; was it woken?
    fn wait(&self) -> bool {
        let woken = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let wait = self.1.wait_timeout_while(woken, Duration::from_secs(1), |w| !*w);
        let (mut woken, _) = wait.unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *woken)
    }
}

pub struct Web {
    session: Session,
    http: Arc<dyn Http>,
    cache: PathBuf,
    state: Mutex<State>,
    covers: covers::Covers,
    logins: login::Logins,
    version: AtomicU64,
    wake: Arc<Wake>,
    /// Held while a like is sent, so that the last click is also the last to arrive.
    liking: Mutex<()>,
}

/// What a search found, with small covers.
pub type Found = Result<Vec<(FoundSong, Option<Arc<Rgb>>)>, WebError>;

impl Web {
    /// Without the thread that asks regularly.
    pub fn new(cfg: Arc<Config>, http: Arc<dyn Http>, cache: PathBuf) -> Arc<Web> {
        let session = Session::new(cfg, http.clone());
        // the last known lists: shown at once and while there is no connection
        let mut state = State { watching: true, ..State::default() };
        if session.connected() {
            state.queue = load(&cache, QUEUE_FILE);
            state.stale = state.queue.is_some();
            state.playlists = load(&cache, PLAYLISTS_FILE);
        }
        Arc::new(Web {
            session,
            http,
            cache,
            state: Mutex::new(state),
            covers: covers::Covers::default(),
            logins: login::Logins::default(),
            version: AtomicU64::new(0),
            wake: Arc::default(),
            liking: Mutex::new(()),
        })
    }

    pub fn start(cfg: Arc<Config>, http: Arc<dyn Http>, cache: PathBuf) -> Arc<Web> {
        let web = Web::new(cfg, http, cache);
        let (weak, wake) = (Arc::downgrade(&web), web.wake.clone());
        let mut connected = web.session.connected();
        thread::spawn(move || {
            let mut poll = Poll::default();
            loop {
                let woken = wake.wait();
                let Some(web) = weak.upgrade() else { return };
                if let Some(line) = traffic().report(monotonic()) {
                    log(&line);
                }
                web.poll(&mut poll, woken);
                // any request may find out that Spotify refuses the login
                let now = web.session.connected();
                if std::mem::replace(&mut connected, now) != now {
                    web.changed();
                }
            }
        });
        web
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Another number: something here changed.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn lists(&self) -> Lists {
        let s = self.state();
        Lists {
            connected: self.session.connected(),
            net_down: s.net_down,
            stale: s.stale,
            queue: s.queue.clone(),
            error: s.error,
            playlists: s.playlists.clone(),
            playlists_failed: s.playlists_failed,
        }
    }

    /// Forget the lists of the account.
    fn forget(&self) {
        let mut s = self.state();
        s.queue = None;
        s.stale = false;
        s.error = None;
        s.current = None;
        s.likes.clear();
        s.playlists = None;
        s.playlists_failed = false;
        s.playlists_due = 0.0;
        s.devices = None;
        drop(s);
        self.changed();
    }

    pub fn disconnect(&self) {
        self.session.disconnect();
        self.forget();
        for name in [QUEUE_FILE, PLAYLISTS_FILE] {
            let _ = fs::remove_file(self.cache.join(name)); // the account's data goes with it
        }
    }

    // ---- when to ask

    /// The song the player shows: a new one means a new queue.
    pub fn follow(&self, song: (&str, &str), playing: bool) {
        let mut s = self.state();
        s.playing = playing;
        if s.song.as_ref().is_none_or(|(title, artist)| (title.as_str(), artist.as_str()) != song) {
            s.song = Some((song.0.into(), song.1.into()));
            self.wake.up();
        }
    }

    /// Is Up next on the screen? If it just came, it is refreshed.
    pub fn watch(&self, watching: bool) {
        let mut s = self.state();
        if watching && !s.watching {
            self.wake.up();
        }
        s.watching = watching;
    }

    pub fn refresh_now(&self) {
        self.wake.up();
    }

    fn poll(self: &Arc<Self>, p: &mut Poll, woken: bool) {
        if !self.session.connected() {
            return;
        }
        let (playing, watching) = {
            let s = self.state();
            (s.playing, s.watching)
        };
        let now = monotonic();
        let again = p.again.is_some_and(|t| now >= t);
        let wait = poll_interval(playing, watching, p.fails) as f64;
        if !woken && !again && p.last.is_some_and(|t| now - t <= wait) {
            return;
        }
        if woken {
            thread::sleep(Duration::from_millis(450)); // give Spotify time to update the queue
        }
        // look once more after skips have finished
        p.again = woken.then(|| monotonic() + 2.5);
        p.last = Some(monotonic());
        match self.fetch() {
            Ok(()) => {
                p.fails = 0;
                if std::mem::take(&mut self.state().net_down) {
                    log("connection is back");
                    self.changed();
                }
            }
            Err(e) => {
                p.fails = (p.fails + 1).min(3);
                if !e.is_transient() {
                    log(&format!("could not fetch queue: {e}"));
                } else if !std::mem::replace(&mut self.state().net_down, true) {
                    log(&format!("connection problem, will retry automatically: {e}")); // once per outage
                    self.changed();
                }
            }
        }
    }

    // ---- the queue

    /// Ask for the queue and the playing song. A refusal by Spotify is shown in the list and no
    /// error here.
    pub fn fetch(self: &Arc<Self>) -> Result<(), WebError> {
        let reply = match self.session.call(Method::Get, "/me/player/queue", None) {
            Ok(reply) => reply,
            Err(e) => {
                let Some(code) = e.code() else { return Err(e) };
                if code == 401 {
                    self.session.forget_access();
                    return Ok(());
                }
                let error = if code == 403 { ListError::Denied } else { ListError::Http(code) };
                let mut s = self.state();
                if s.error != Some(error) {
                    s.error = Some(error);
                    if code == 403 {
                        s.queue = Some(Vec::new());
                    }
                    drop(s);
                    self.changed();
                }
                return Ok(());
            }
        };
        if !self.session.connected() {
            return Ok(()); // disconnected meanwhile
        }
        let (current, items) = queue(&reply);
        let id = current.id.clone();
        let urls: Vec<_> = items.iter().filter_map(|i| i.url.clone()).collect();
        let mut s = self.state();
        s.current = Some(current);
        // whole songs: local files have no id
        let news = s.queue.as_ref() != Some(&items) || s.error.is_some() || s.stale;
        if news {
            s.queue = Some(items.clone());
            (s.stale, s.error) = (false, None);
            self.changed();
        }
        drop(s);
        if news {
            self.save(QUEUE_FILE, &items);
        }
        if let Some(id) = id {
            self.check_liked(&id);
        }
        self.load_covers(urls);
        Ok(())
    }

    /// Not while holding the state: the UI would wait for the disk.
    fn save(&self, name: &str, list: &impl Serialize) {
        let path = self.cache.join(name);
        cache_write(&path, &serde_json::to_vec(list).unwrap_or_default());
        if !self.session.connected() {
            let _ = fs::remove_file(path); // disconnected meanwhile
        }
    }

    /// A song was picked from the queue: it and those before it leave the list at once.
    pub fn pop_queue(&self, n: usize) {
        if let Some(queue) = &mut self.state().queue {
            queue.drain(..n.min(queue.len()));
            self.changed();
        }
    }

    pub fn current(&self) -> Option<Current> {
        self.state().current.clone()
    }

    // ---- playlists

    pub fn has_playlists(&self) -> bool {
        self.session.has("playlist-read-private")
    }

    /// For every tick the list is open: asks every 5 minutes, after an error every 30 s.
    pub fn load_playlists(self: &Arc<Self>) {
        if !(self.session.connected() && self.has_playlists()) || self.session.waiting() {
            return;
        }
        {
            let mut s = self.state();
            if monotonic() < s.playlists_due {
                return;
            }
            s.playlists_due = monotonic() + 300.0;
        }
        let web = self.clone();
        thread::spawn(move || web.fetch_playlists());
    }

    pub fn fetch_playlists(&self) {
        let all = || {
            let mut out = Vec::new();
            for offset in (0..10_000).step_by(50) {
                let reply = self.session.call(Method::Get, &format!("/me/playlists?limit=50&offset={offset}"), None)?;
                out.extend(playlists(&reply));
                if reply["next"].is_null() {
                    break;
                }
            }
            Ok::<_, WebError>(out)
        };
        let result = all();
        if !self.session.connected() {
            return; // disconnected meanwhile
        }
        let mut s = self.state();
        let mut news = None;
        match result {
            Ok(list) => {
                if s.playlists.as_ref() != Some(&list) {
                    news = Some(list.clone());
                }
                s.playlists = Some(list);
                s.playlists_failed = false;
            }
            Err(e) => {
                if !e.is_transient() {
                    log(&format!("could not load playlists: {e}"));
                }
                s.playlists_failed = true; // the old list stays
                s.playlists_due = monotonic() + 30.0;
            }
        }
        drop(s);
        self.changed();
        if let Some(list) = news {
            self.save(PLAYLISTS_FILE, &list);
        }
    }

    /// Play a playlist; if Spotify refuses (no Premium, no device), `take_refused` gives it back.
    pub fn play(self: &Arc<Self>, uri: &str) {
        let (web, uri) = (self.clone(), uri.to_string());
        thread::spawn(move || {
            match web.session.call(Method::Put, "/me/player/play", Some(&json!({"context_uri": uri}))) {
                Ok(_) => web.refresh_now(),
                Err(e) => {
                    log(&format!("could not play playlist: {e}"));
                    if matches!(e.code(), Some(403 | 404)) {
                        web.state().refused = Some(uri);
                        web.changed();
                    }
                }
            }
        });
    }

    pub fn take_refused(&self) -> Option<String> {
        self.state().refused.take()
    }

    pub fn can_control(&self) -> bool {
        self.session.has("user-modify-playback-state")
    }

    // ---- search and details; these take a while

    pub fn search(&self, text: &str) -> Found {
        let path = format!("/search?{}", query(&[("q", text), ("type", "track"), ("limit", "8")]));
        let songs = found_songs(&self.session.call(Method::Get, &path, None)?);
        Ok(thread::scope(|s| {
            let load = |song: FoundSong| s.spawn(move || (song.cover.as_deref().and_then(|url| self.cover_now(url)), song));
            let loads: Vec<_> = songs.into_iter().map(load).collect();
            loads.into_iter().filter_map(|l| l.join().ok()).map(|(cover, song)| (song, cover)).collect()
        }))
    }

    /// What Spotify knows about the song with this id, and its largest cover.
    pub fn track(&self, id: &str) -> Result<(SongInfo, Option<Rgb>), WebError> {
        let reply = self.session.call(Method::Get, &format!("/tracks/{id}"), None)?;
        if !reply.is_object() {
            return Err(WebError::Reply);
        }
        let (info, url) = song_info(&reply);
        let cover = url.and_then(|url| {
            let request = Request { timeout: Duration::from_secs(10), ..Request::get(url) };
            decode(&read(&*self.http, &request).ok()?)
        });
        Ok((info, cover))
    }

    pub fn play_song(&self, uri: &str) -> Result<(), WebError> {
        self.session.call(Method::Put, "/me/player/play", Some(&json!({"uris": [uri]}))).map(drop)
    }

    pub fn queue_song(&self, uri: &str) -> Result<(), WebError> {
        self.session.call(Method::Post, &format!("/me/player/queue?{}", query(&[("uri", uri)])), None)?;
        self.refresh_now();
        Ok(())
    }

    // ---- likes

    pub fn can_like(&self) -> bool {
        self.session.connected() && self.session.has("user-library-modify")
    }

    /// Ask at most every 30 s: it may have changed in the Spotify app.
    fn check_liked(&self, id: &str) {
        let now = monotonic();
        {
            let mut s = self.state();
            let like = s.likes.entry(id.into()).or_default();
            if !self.can_like() || like.pending > 0 || like.asked.is_some_and(|t| now - t <= 30.0) {
                return;
            }
            like.asked = Some(now);
        }
        match self.session.call(Method::Get, &format!("/me/library/contains?uris=spotify%3Atrack%3A{id}"), None) {
            Ok(reply) => {
                let liked = Some(reply[0] == true);
                let mut s = self.state();
                let Some(like) = s.likes.get_mut(id).filter(|l| l.asked == Some(now)) else { return };
                like.known = liked;
                if std::mem::replace(&mut like.shown, liked) != liked {
                    self.changed();
                }
            }
            Err(e) if e.is_transient() => {} // the polling reports it once
            Err(e) => log(&format!("could not read like state: {e}")),
        }
    }

    /// The playing song's id, if Spotify means the same song as the player.
    fn id_of(s: &State, title: &str) -> Option<String> {
        s.current.as_ref().filter(|c| c.name == title)?.id.clone()
    }

    /// None: not known (yet).
    pub fn liked_state(&self, title: &str) -> Option<bool> {
        let s = self.state();
        s.likes.get(&Web::id_of(&s, title)?)?.shown
    }

    pub fn liked(&self, title: &str) -> bool {
        self.liked_state(title) == Some(true)
    }

    /// Like the playing song, or no longer; it shows at once. False: its id isn't known yet.
    pub fn toggle_like(self: &Arc<Self>, title: &str) -> bool {
        let mut s = self.state();
        let Some(id) = Web::id_of(&s, title) else { return false };
        let like = s.likes.entry(id.clone()).or_default();
        like.shown = Some(like.shown != Some(true));
        like.asked = None;
        like.pending += 1;
        drop(s);
        self.changed();
        let web = self.clone();
        thread::spawn(move || {
            let _one = web.liking.lock().unwrap_or_else(|e| e.into_inner());
            let Some(wanted) = web.state().likes.get(&id).and_then(|l| l.shown) else { return }; // logged out
            let method = if wanted { Method::Put } else { Method::Delete };
            let sent = web.session.call(method, &format!("/me/library?uris=spotify%3Atrack%3A{id}"), None);
            let mut s = web.state();
            let Some(like) = s.likes.get_mut(&id) else { return };
            like.pending = like.pending.saturating_sub(1);
            match sent {
                Ok(_) => (like.known, like.asked) = (Some(wanted), Some(monotonic())),
                Err(e) => {
                    log(&format!("could not change like: {e}"));
                    if like.pending == 0 {
                        like.shown = like.known;
                        web.changed();
                    }
                }
            }
        });
        true
    }

    // ---- devices

    pub fn load_devices(self: &Arc<Self>) {
        let connected = self.session.connected();
        self.state().devices = Some(if connected { Devices::Loading } else { Devices::Need });
        self.changed();
        if !connected {
            return;
        }
        let web = self.clone();
        thread::spawn(move || {
            let found = match web.session.call(Method::Get, "/me/player/devices", None) {
                Ok(reply) => Devices::Found(devices(&reply)),
                Err(e) => {
                    log(&format!("devices: {e}"));
                    Devices::Failed
                }
            };
            web.state().devices = Some(found);
            web.changed();
        });
    }

    pub fn devices(&self) -> Devices {
        self.state().devices.clone().unwrap_or(Devices::Loading)
    }

    /// Play on this device from now on; if that fails, `take_device_failed` tells once.
    pub fn transfer(self: &Arc<Self>, id: &str) {
        let (web, body) = (self.clone(), json!({"device_ids": [id], "play": true}));
        thread::spawn(move || {
            if let Err(e) = web.session.call(Method::Put, "/me/player", Some(&body)) {
                log(&format!("could not transfer to device: {e}"));
                web.state().device_failed = true;
            }
        });
    }

    pub fn take_device_failed(&self) -> bool {
        std::mem::take(&mut self.state().device_failed)
    }
}

/// What the polling thread remembers.
#[derive(Default)]
struct Poll {
    last: Option<f64>,
    again: Option<f64>,
    fails: u32,
}

/// A saved list; None if it is missing or broken.
fn load<T: DeserializeOwned>(cache: &std::path::Path, name: &str) -> Option<Vec<T>> {
    let saved = cache_read(&cache.join(name)).filter(Value::is_array)?;
    serde_json::from_value(saved).ok()
}
