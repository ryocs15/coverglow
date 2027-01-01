//! Volume and loudness of programs, as in Windows' volume mixer.

use crate::log::log_error;
use crate::win::{com, process_name};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance};
use windows::core::Interface;

const SPOTIFY: &str = "spotify.exe";

/// Time between two looks at a program's loudness: each one costs a quarter of a millisecond. A bit
/// under 50 ms, so that it is every third frame at 64 a second.
const LISTEN: f64 = 0.045;

/// The sound of one program. None / false: it is gone (closed, or its device unplugged).
pub trait AudioSession {
    fn process(&self) -> &str;
    /// 0..1
    fn volume(&self) -> Option<f32>;
    fn set_volume(&self, v: f32) -> bool;
    /// How loud it is right now, 0..1.
    fn peak(&self) -> Option<f32>;
}

pub trait Mixer {
    /// Every program with sound on the default speakers.
    fn sessions(&mut self) -> Vec<Box<dyn AudioSession>>;
}

/// Listing the sessions is slow (every process name is read), so lists are kept for a while.
struct Known {
    since: f64,
    sessions: Vec<Box<dyn AudioSession>>,
}

pub struct AppVolume<M> {
    mixer: M,
    /// Spotify's sessions, for its volume.
    spotify: Option<Known>,
    /// All sessions, for their loudness.
    all: Option<Known>,
    /// When each of them was asked for its loudness, and the answer.
    heard: Vec<Option<(f64, f32)>>,
}

impl<M: Mixer> AppVolume<M> {
    pub fn new(mixer: M) -> AppVolume<M> {
        AppVolume { mixer, spotify: None, all: None, heard: Vec::new() }
    }

    fn spotify(&mut self, now: f64) -> &[Box<dyn AudioSession>] {
        let fresh = self.spotify.take().filter(|k| !k.sessions.is_empty() && now - k.since < 3.0);
        let mixer = &mut self.mixer;
        let known = self.spotify.insert(fresh.unwrap_or_else(|| {
            let mut sessions = mixer.sessions();
            sessions.retain(|s| s.process() == SPOTIFY);
            Known { since: now, sessions }
        }));
        &known.sessions
    }

    /// Spotify's volume, 0..1; None if it has no sound session.
    pub fn get(&mut self, now: f64) -> Option<f64> {
        for _ in 0..2 {
            let volume = self.spotify(now).first()?.volume();
            if let Some(v) = volume {
                return Some(v as f64);
            }
            self.spotify = None; // gone: look again
        }
        None
    }

    /// Returns the volume after keeping it in 0..1.
    pub fn set(&mut self, now: f64, v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        let set: Vec<bool> = self.spotify(now).iter().map(|s| s.set_volume(v as f32)).collect();
        if set.contains(&false) {
            self.spotify = None;
        }
        v
    }

    /// Names of all programs with sound.
    pub fn programs(&mut self, now: f64) -> Vec<String> {
        self.peak(now, &[]); // looks them up if the list is old
        self.all.iter().flat_map(|k| &k.sessions).map(|s| s.process().to_string()).collect()
    }

    /// How loud the loudest of these programs is right now, 0..1.
    pub fn peak(&mut self, now: f64, names: &[&str]) -> f64 {
        if self.all.as_ref().is_none_or(|k| now - k.since >= 8.0) {
            let sessions = self.mixer.sessions();
            self.heard = vec![None; sessions.len()];
            self.all = Some(Known { since: now, sessions });
        }
        let (mut loudest, mut gone) = (0.0_f32, false);
        let sessions = self.all.iter().flat_map(|k| &k.sessions).zip(&mut self.heard);
        for (session, heard) in sessions.filter(|(s, _)| names.contains(&s.process())) {
            if heard.is_none_or(|(at, _)| now - at >= LISTEN) {
                *heard = session.peak().map(|p| (now, p));
            }
            match heard {
                Some((_, p)) => loudest = loudest.max(*p),
                None => gone = true,
            }
        }
        if gone {
            self.all = None;
        }
        loudest as f64
    }
}

/// The real volume mixer.
pub struct CoreAudio;

struct Session {
    process: String,
    volume: ISimpleAudioVolume,
    meter: IAudioMeterInformation,
}

impl Mixer for CoreAudio {
    fn sessions(&mut self) -> Vec<Box<dyn AudioSession>> {
        com(COINIT_APARTMENTTHREADED);
        list().unwrap_or_else(|e| {
            log_error(&format!("could not read audio sessions: {e:?}"));
            Vec::new()
        })
    }
}

fn list() -> windows::core::Result<Vec<Box<dyn AudioSession>>> {
    let mut out: Vec<Box<dyn AudioSession>> = Vec::new();
    // SAFETY: COM is running on this thread; the calls take no pointers of ours.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let sessions = speakers.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            // a program may close while we look
            let session = || {
                let control: IAudioSessionControl2 = sessions.GetSession(i).ok()?.cast().ok()?;
                let process = process_name(control.GetProcessId().ok().filter(|pid| *pid != 0)?)?;
                Some(Session { process, volume: control.cast().ok()?, meter: control.cast().ok()? })
            };
            if let Some(s) = session() {
                out.push(Box::new(s));
            }
        }
    }
    Ok(out)
}

impl AudioSession for Session {
    fn process(&self) -> &str {
        &self.process
    }

    fn volume(&self) -> Option<f32> {
        // SAFETY: a plain COM call; a lost device gives an error.
        unsafe { self.volume.GetMasterVolume() }.ok()
    }

    fn set_volume(&self, v: f32) -> bool {
        // SAFETY: the context is optional.
        unsafe { self.volume.SetMasterVolume(v, std::ptr::null()) }.is_ok()
    }

    fn peak(&self) -> Option<f32> {
        // SAFETY: as in volume().
        unsafe { self.meter.GetPeakValue() }.ok()
    }
}
