//! Everything that changes Spotify's volume by itself: lowering it while someone talks, the sleep
//! timer and the alarm. The user's own volume is always known and saved ("vol_restore" in the
//! settings) before it is turned down, so it comes back even if the app is killed meanwhile.

use crate::config::Config;
use crate::log::log;

/// What this needs of the outside world.
pub trait Speaker {
    /// Spotify's volume, 0..1; None without a sound session.
    fn volume(&mut self) -> Option<f64>;
    fn set_volume(&mut self, v: f64);
    /// How loud the loudest of these programs is right now, 0..1.
    fn peak(&mut self, names: &[&str]) -> f64;
    fn play(&mut self);
    fn pause(&mut self);
    fn open_spotify(&mut self);
}

/// Local time as the alarm needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    /// "08:00"
    pub time: String,
    /// Of the year.
    pub day: u32,
}

/// Lowered because someone talks.
struct Duck {
    /// The volume to go back to; None: the user has changed it since.
    before: Option<f64>,
    low: f64,
    last_heard: f64,
}

/// On the way back up.
struct Rise {
    from: f64,
    to: f64,
    since: f64,
}

/// The alarm has gone off.
struct Alarm {
    /// Since when the music gets louder, and to what; None: Spotify is still starting.
    rising: Option<(f64, f64)>,
    give_up: f64,
    /// When to press play (again) while Spotify has no volume.
    press_play: f64,
}

#[derive(Default)]
pub struct Sound {
    /// Left low because the app was killed or Spotify closed: put this back when Spotify is there.
    left: Option<f64>,
    duck: Option<Duck>,
    rise: Option<Rise>,
    sleep_end: Option<f64>,
    sleep_choice: u32,
    /// Pause when this song ends: the song, and how many seconds of it were left.
    last_song: Option<(String, f64)>,
    /// The volume before the sleep timer faded it.
    sleep_fade: Option<f64>,
    /// After the timer's pause: put this volume back at that time.
    after_sleep: Option<(f64, f64)>,
    alarm: Option<Alarm>,
    alarm_day: Option<u32>,
}

/// Spotify as the tick sees it.
#[derive(Clone, Copy, Debug)]
pub struct Playback {
    /// It is running.
    pub ok: bool,
    /// It says it plays.
    pub playing: bool,
    /// The widget shows it as playing (a click counts at once).
    pub shown_playing: bool,
}

/// Save the user's volume while Spotify is turned down (None: it is back to normal).
fn mark(cfg: &Config, volume: Option<f64>) {
    if marked(cfg) != volume {
        match volume {
            Some(v) => cfg.set("vol_restore", v.into()),
            None => cfg.remove("vol_restore"),
        }
        cfg.save();
    }
}

fn marked(cfg: &Config) -> Option<f64> {
    cfg.get("vol_restore")?.as_f64()
}

impl Sound {
    pub fn new(cfg: &Config) -> Sound {
        Sound { left: marked(cfg), ..Sound::default() }
    }

    /// Something is going on that needs regular ticks.
    pub fn busy(&self) -> bool {
        self.alarm.is_some() || self.duck.is_some() || self.rise.is_some() || self.sleep_end.is_some()
    }

    /// One tick. Returns whether the alarm went off just now.
    pub fn tick(&mut self, now: f64, clock: &Clock, p: Playback, cfg: &Config, s: &mut impl Speaker) -> bool {
        if let Some((_, v)) = self.after_sleep.take_if(|(due, _)| *due <= now) {
            self.give_back(v, cfg, s);
        }
        if let Some(v) = self.left.filter(|_| p.ok && s.volume().is_some()) {
            log("restoring the Spotify volume that was left low");
            s.set_volume(v);
            self.left = None;
            mark(cfg, None);
        }
        self.tick_duck(now, p, cfg, s);
        let rings = self.tick_alarm(now, clock, p, cfg, s);
        self.tick_sleep(now, p, cfg, s);
        rings
    }

    /// Back to the user's volume; if Spotify has just closed, as soon as it is there again.
    fn give_back(&mut self, v: f64, cfg: &Config, s: &mut impl Speaker) {
        if s.volume().is_some() {
            s.set_volume(v);
            mark(cfg, None);
        } else {
            self.left = Some(v);
        }
    }

    /// The user changed the volume: what was remembered no longer counts.
    pub fn user_changed_volume(&mut self, cfg: &Config) {
        if self.duck.is_some() || self.rise.is_some() {
            mark(cfg, None);
        }
        self.rise = None;
        if let Some(d) = &mut self.duck {
            d.before = None;
        }
        if self.alarm.take_if(|a| a.rising.is_some()).is_some() {
            mark(cfg, None);
        }
    }

    // ---- lower while talking

    fn tick_duck(&mut self, now: f64, p: Playback, cfg: &Config, s: &mut impl Speaker) {
        if !p.shown_playing && self.duck.is_none() && self.rise.is_none() {
            return; // nothing to lower: don't look through the programs with sound
        }
        if cfg.get("duck") != Some(true.into()) || self.sleep_fade.is_some() || self.alarm.is_some() {
            self.stop_duck(now, cfg, s);
            return;
        }
        if let Some(r) = &self.rise {
            let (t, to) = ((now - r.since) / 0.8, r.to);
            if t >= 1.0 {
                self.rise = None;
                self.give_back(to, cfg, s);
            } else {
                s.set_volume(r.from + (to - r.from) * t);
            }
        }
        let apps = cfg.get("duck_apps").unwrap_or_default();
        let apps: Vec<&str> = apps.as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect();
        let talking = s.peak(&apps) > 0.015;
        match &mut self.duck {
            Some(d) if talking => d.last_heard = now,
            Some(d) if now - d.last_heard > 1.2 => self.stop_duck(now, cfg, s),
            None if talking && p.ok => {
                // talk goes on while it rises: the real volume is where that was going
                let current = s.volume();
                let volume = self.rise.as_ref().map(|r| r.to).or(current);
                if let Some(v) = volume.filter(|v| *v > 0.02) {
                    self.rise = None;
                    let low = v * cfg.get("duck_level").and_then(|l| l.as_f64()).unwrap_or(30.0) / 100.0;
                    self.duck = Some(Duck { before: Some(v), low, last_heard: now });
                    mark(cfg, Some(v));
                    s.set_volume(low);
                }
            }
            _ => {}
        }
    }

    fn stop_duck(&mut self, now: f64, cfg: &Config, s: &mut impl Speaker) {
        let Some(d) = self.duck.take() else { return };
        // only louder means the user changed it; softer (e.g. Discord's own lowering) still goes back
        match (s.volume(), d.before) {
            (Some(from), Some(to)) if from < d.low + 0.03 => self.rise = Some(Rise { from, to, since: now }),
            (None, Some(to)) => self.left = Some(to), // Spotify has closed
            _ => mark(cfg, None),
        }
    }

    // ---- sleep timer

    /// 0 switches it off.
    pub fn set_sleep(&mut self, minutes: f64, now: f64, cfg: &Config, s: &mut impl Speaker) {
        if let Some(v) = self.sleep_fade.take() {
            self.give_back(v, cfg, s);
        }
        self.sleep_end = (minutes > 0.0).then_some(now + minutes * 60.0);
        self.sleep_choice = minutes as u32;
        self.last_song = None;
    }

    /// Sleep when the song that plays then ends.
    pub fn sleep_after_song(&mut self, now: f64, cfg: &Config, s: &mut impl Speaker) {
        self.set_sleep(0.0, now, cfg, s);
        self.last_song = Some((String::new(), f64::INFINITY));
    }

    /// Minutes left; 0: until the song ends.
    pub fn sleep_minutes(&self, now: f64) -> Option<u32> {
        if self.last_song.is_some() {
            return Some(0);
        }
        self.sleep_end.map(|end| ((end - now) / 60.0).ceil().max(1.0) as u32)
    }

    /// The choice in minutes that is running, 0 if none.
    pub fn sleep_choice(&self) -> u32 {
        self.sleep_choice
    }

    /// left: seconds until the song ends.
    pub fn tick_song(&mut self, song: &str, left: f64, p: Playback, s: &mut impl Speaker) {
        let Some((last, before)) = &mut self.last_song else { return };
        if !p.ok {
            return;
        }
        // Spotify can blend songs for up to 12 seconds: then the next one is there before the end.
        // One that comes earlier was picked by the user, and counts from now on.
        let blended = !last.is_empty() && last != song && *before < 13.0;
        if p.playing && (blended || left < 0.5) {
            self.last_song = None;
            s.pause();
        } else {
            (*last, *before) = (song.into(), left);
        }
    }

    /// The volume fades out in the last 20 seconds, then Spotify pauses.
    fn tick_sleep(&mut self, now: f64, p: Playback, cfg: &Config, s: &mut impl Speaker) {
        let Some(end) = self.sleep_end else { return };
        let left = end - now;
        if left <= 0.0 {
            (self.sleep_end, self.sleep_choice) = (None, 0);
            if p.ok && p.playing {
                s.pause();
            }
            // once it has paused, back to the old volume
            self.after_sleep = self.sleep_fade.take().map(|v| (now + 1.5, v));
        } else if left <= 20.0 && p.shown_playing {
            let Some(current) = s.volume() else { return };
            let full = *self.sleep_fade.get_or_insert_with(|| {
                // lowered for talk right now: the volume to go back to is the one before that
                let full = marked(cfg).filter(|v| *v > 0.0).unwrap_or(current);
                mark(cfg, Some(full));
                // or it would come back before Spotify has paused
                (self.duck, self.rise) = (None, None);
                full
            });
            s.set_volume(current.min(full * left / 20.0));
        }
    }

    // ---- alarm

    /// After switching it on or off: it may ring today (again).
    pub fn reset_alarm(&mut self) {
        self.alarm_day = None;
    }

    fn tick_alarm(&mut self, now: f64, clock: &Clock, p: Playback, cfg: &Config, s: &mut impl Speaker) -> bool {
        let alarm = cfg.get("alarm").unwrap_or_default();
        let due = alarm["on"] == true && alarm["time"] == clock.time.as_str() && self.alarm_day != Some(clock.day);
        if due {
            self.alarm_day = Some(clock.day);
            log(&format!("alarm: {}", clock.time));
            if !p.ok {
                s.open_spotify();
            }
            self.alarm = Some(Alarm { rising: None, give_up: now + 90.0, press_play: now });
        }
        let Some(a) = &mut self.alarm else { return due };
        if let Some((since, to)) = a.rising {
            // louder over a minute
            let t = (now - since) / 60.0;
            if t >= 1.0 {
                self.alarm = None;
                self.give_back(to, cfg, s);
            } else {
                s.set_volume(0.02 + (to - 0.02) * t);
            }
        } else if now > a.give_up {
            self.alarm = None;
        } else if p.ok
            && let Some(v) = s.volume()
        {
            // lowered for talk right now: the user's volume is the one before that
            let v = marked(cfg).unwrap_or(v);
            let to = if v > 0.1 { v } else { 0.6 };
            a.rising = Some((now, to));
            (self.duck, self.rise) = (None, None);
            mark(cfg, Some(to));
            s.set_volume(0.02);
            if !p.playing {
                s.play();
            }
        } else if p.ok && !p.playing && now >= a.press_play {
            // it may get a volume only by playing
            a.press_play = now + 5.0;
            s.play();
        }
        due
    }
}
