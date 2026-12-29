//! Windows' media service: what Spotify plays, and commands to it. Lives on its own thread, because
//! an answer may take a while.

use crate::log::{log, monotonic};
use crate::player::{Poller, Reading, TrackState};
use crate::win::com;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::COINIT_MULTITHREADED;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Toggle,
    Play,
    Pause,
    Next,
    /// Next, so many times.
    Skip(usize),
    Prev,
    /// Seconds.
    Seek(f64),
    Shuffle(bool),
    /// 0 off, 1 this song, 2 the list.
    Repeat(u8),
}

pub trait Source {
    /// None: Spotify isn't running.
    fn read(&mut self) -> Result<Option<Reading>, String>;
    /// The cover (a picture file) of the song last read.
    fn cover(&mut self) -> Option<Vec<u8>>;
    fn run(&mut self, c: Command) -> Result<(), String>;
}

/// The thread ends when this is dropped.
pub struct Media {
    poller: Arc<Mutex<Poller>>,
    commands: Sender<Command>,
}

impl Media {
    /// The source is made on the worker thread and stays there.
    pub fn start(source: impl FnOnce() -> Box<dyn Source> + Send + 'static) -> Media {
        let poller = Arc::new(Mutex::new(Poller::new()));
        let (commands, inbox) = channel();
        let shared = poller.clone();
        std::thread::spawn(move || work(source(), &shared, &inbox));
        Media { poller, commands }
    }

    pub fn snapshot(&self) -> TrackState {
        lock(&self.poller).snapshot()
    }

    pub fn send(&self, c: Command) {
        let _ = self.commands.send(c); // fails only if the worker is gone
    }
}

fn lock(poller: &Mutex<Poller>) -> MutexGuard<'_, Poller> {
    poller.lock().unwrap_or_else(|e| e.into_inner())
}

fn work(mut source: Box<dyn Source>, poller: &Mutex<Poller>, inbox: &Receiver<Command>) {
    let mut fast_until = 0.0;
    loop {
        let answer = source.read();
        // read the cover without holding the lock: the widget must not wait for it
        let wanted = matches!(&answer, Ok(Some(r)) if lock(poller).wants_cover(r));
        let cover = if wanted { source.cover() } else { None };
        lock(poller).apply(answer, || cover);

        // right after a command look often, so the change shows at once
        let wait = if monotonic() < fast_until { 100 } else { 1000 };
        let mut command = match inbox.recv_timeout(Duration::from_millis(wait)) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        loop {
            let (one, times) = match command {
                Command::Skip(n) => (Command::Next, n),
                c => (c, 1),
            };
            for i in 0..times {
                if i > 0 {
                    std::thread::sleep(Duration::from_millis(250)); // Spotify loses faster ones
                }
                if let Err(e) = source.run(one) {
                    log(&format!("command error: {command:?} {e}"));
                    break;
                }
            }
            fast_until = monotonic() + 2.8;
            match inbox.try_recv() {
                Ok(c) => command = c,
                Err(_) => break,
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// The real media service.
#[derive(Default)]
pub struct Gsmtc {
    manager: Option<Manager>,
    session: Option<Session>,
    song: Option<Properties>,
}

type Answer<T> = windows::core::Result<T>;

impl Gsmtc {
    pub fn new() -> Gsmtc {
        com(COINIT_MULTITHREADED);
        Gsmtc::default()
    }

    fn try_read(&mut self) -> Answer<Option<Reading>> {
        let manager = match &self.manager {
            Some(m) => m,
            None => self.manager.insert(Manager::RequestAsync()?.get()?),
        };
        let is_spotify = |s: &Session| {
            s.SourceAppUserModelId().is_ok_and(|id| id.to_string().to_lowercase().contains("spotify"))
        };
        self.session = manager.GetSessions()?.into_iter().find(is_spotify);
        let Some(session) = &self.session else {
            self.song = None;
            return Ok(None);
        };
        let song = session.TryGetMediaPropertiesAsync()?.get()?;
        let playback = session.GetPlaybackInfo()?;
        let time = session.GetTimelineProperties()?;
        const SECOND: f64 = 10_000_000.0;
        const SECONDS_1601_TO_1970: f64 = 11_644_473_600.0;
        let updated = time.LastUpdatedTime()?.UniversalTime;
        let reading = Reading {
            title: song.Title()?.to_string(),
            artist: song.Artist()?.to_string(),
            album: song.AlbumTitle()?.to_string(),
            playing: playback.PlaybackStatus()? == Status::Playing,
            shuffle: playback.IsShuffleActive().and_then(|s| s.Value()).unwrap_or(false),
            repeat: playback.AutoRepeatMode().and_then(|r| r.Value()).map_or(0, |r| r.0.clamp(0, 2) as u8),
            pos: time.Position()?.Duration as f64 / SECOND,
            end: time.EndTime()?.Duration as f64 / SECOND,
            updated: (updated > 0).then(|| updated as f64 / SECOND - SECONDS_1601_TO_1970),
        };
        self.song = Some(song);
        Ok(Some(reading))
    }

    fn try_cover(&self) -> Answer<Option<Vec<u8>>> {
        let Some(song) = &self.song else { return Ok(None) };
        let picture = song.Thumbnail()?.OpenReadAsync()?.get()?;
        let size = picture.Size()? as u32;
        let reader = DataReader::CreateDataReader(&picture.GetInputStreamAt(0)?)?;
        let size = reader.LoadAsync(size)?.get()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(Some(bytes))
    }

    fn try_run(&self, c: Command) -> Answer<()> {
        let Some(s) = &self.session else { return Ok(()) };
        let repeat = |mode| match mode {
            1 => Repeat::Track,
            2 => Repeat::List,
            _ => Repeat::None,
        };
        // false means Spotify refused, e.g. a skip without Premium; the next poll shows the truth
        match c {
            Command::Toggle => s.TryTogglePlayPauseAsync(),
            Command::Play => s.TryPlayAsync(),
            Command::Pause => s.TryPauseAsync(),
            Command::Next | Command::Skip(_) => s.TrySkipNextAsync(),
            Command::Prev => s.TrySkipPreviousAsync(),
            Command::Seek(to) => s.TryChangePlaybackPositionAsync((to * 10_000_000.0) as i64),
            Command::Shuffle(on) => s.TryChangeShuffleActiveAsync(on),
            Command::Repeat(mode) => s.TryChangeAutoRepeatModeAsync(repeat(mode)),
        }?
        .get()
        .map(|_| ())
    }
}

impl Source for Gsmtc {
    fn read(&mut self) -> Result<Option<Reading>, String> {
        self.try_read().map_err(|e| {
            self.manager = None; // connect again on the next poll
            format!("{e:?}")
        })
    }

    fn cover(&mut self) -> Option<Vec<u8>> {
        self.try_cover().ok().flatten() // no picture is an error too
    }

    fn run(&mut self, c: Command) -> Result<(), String> {
        self.try_run(c).map_err(|e| format!("{e:?}"))
    }
}
