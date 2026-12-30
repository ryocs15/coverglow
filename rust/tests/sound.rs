mod common;

use coverglow::config::Config;
use coverglow::sound::{Clock, Playback, Sound, Speaker};
use serde_json::{Value, json};
use std::path::Path;

struct Fake {
    v: f64,
    there: bool,
    talk: f64,
    sent: Vec<&'static str>,
}

impl Speaker for Fake {
    fn volume(&mut self) -> Option<f64> {
        self.there.then_some(self.v)
    }
    fn set_volume(&mut self, v: f64) {
        self.v = v.clamp(0.0, 1.0);
    }
    fn peak(&mut self, names: &[&str]) -> f64 {
        if names.contains(&"discord.exe") { self.talk } else { 0.0 }
    }
    fn play(&mut self) {
        self.sent.push("play");
    }
    fn pause(&mut self) {
        self.sent.push("pause");
    }
    fn open_spotify(&mut self) {
        self.sent.push("open");
    }
}

fn speaker(v: f64, talk: f64) -> Fake {
    Fake { v, there: true, talk, sent: Vec::new() }
}

fn config(values: Value) -> Config {
    let cfg = Config::load(Path::new("no such folder/config.json"));
    for (k, v) in values.as_object().unwrap() {
        cfg.set(k, v.clone());
    }
    cfg
}

fn duck() -> Config {
    config(json!({"duck": true, "duck_apps": ["discord.exe"], "duck_level": 30}))
}

const ON: Playback = Playback { ok: true, playing: true, shown_playing: true };

fn noon() -> Clock {
    Clock { time: "12:00".into(), day: 1 }
}

#[test]
fn volumes_match_python() {
    for (run, c) in common::fixture("sound").cases.iter().enumerate() {
        let cfg = config(c["cfg"].clone());
        let (mut sound, mut s) = (Sound::new(&cfg), speaker(0.0, 0.0));
        for (i, f) in c["frames"].as_array().unwrap().iter().enumerate() {
            let num = |v: &Value| v.as_f64().unwrap();
            let now = num(&f["now"]);
            if i == 0 {
                // Python starts with one of these; its first tick changes it only by ducking
                s.v = [0.8, 0.55, 0.03].into_iter().find(|v| (v - num(&f["volume"])).abs() < 1e-9).unwrap();
            }
            (s.there, s.talk) = (f["there"] == true, num(&f["talk"]));
            match f["do"][0].as_str() {
                Some("volume") if s.there => {
                    s.set_volume(((s.v + num(&f["do"][1])) * 100.0).round_ties_even() / 100.0);
                    sound.user_changed_volume(&cfg);
                }
                Some("sleep") => sound.set_sleep(num(&f["do"][1]), now, &cfg, &mut s),
                _ => {}
            }
            let (ok, playing) = (f["ok"] == true, f["playing"] == true);
            let clock = Clock { time: f["clock"][0].as_str().unwrap().into(), day: num(&f["clock"][1]) as u32 };
            s.sent.clear();
            let p = Playback { ok, playing, shown_playing: playing && ok };
            if sound.tick(now, &clock, p, &cfg, &mut s) {
                let at = s.sent.iter().take_while(|c| **c == "open").count();
                s.sent.insert(at, "message");
            }
            let at = format!("run {run}, tick {i}: {f}");
            assert!((s.v - num(&f["volume"])).abs() < 1e-9, "{} at {at}", s.v);
            assert_eq!(json!(s.sent), f["sent"], "{at}");
            assert_eq!(cfg.get("vol_restore").unwrap_or_default(), f["mark"], "{at}");
            assert_eq!(json!(sound.sleep_minutes(now)), f["minutes"], "{at}");
        }
    }
}

#[test]
fn duck_never_ratchets_the_volume_down() {
    let (cfg, mut s) = (duck(), speaker(0.8, 0.0));
    let mut sound = Sound::new(&cfg);
    let mut now = 100.0;
    let mut tick = |s: &mut Fake, sound: &mut Sound, talk, after| {
        (s.talk, now) = (talk, now + after);
        sound.tick(now, &noon(), ON, &cfg, s);
    };
    for _ in 0..5 {
        // talk resumes halfway through every rise
        tick(&mut s, &mut sound, 0.5, 0.0);
        tick(&mut s, &mut sound, 0.0, 1.3);
        tick(&mut s, &mut sound, 0.0, 0.4);
    }
    tick(&mut s, &mut sound, 0.5, 0.0);
    s.v *= 0.2; // Discord's own lowering on top
    tick(&mut s, &mut sound, 0.0, 1.3);
    tick(&mut s, &mut sound, 0.0, 1.0);
    assert!((s.v - 0.8).abs() < 1e-6 && cfg.get("vol_restore").is_none(), "{}", s.v);
    tick(&mut s, &mut sound, 0.5, 0.0); // lowered to 0.24, the user turns it down with the volume key
    s.v = 0.1;
    sound.user_changed_volume(&cfg);
    tick(&mut s, &mut sound, 0.0, 1.3);
    tick(&mut s, &mut sound, 0.0, 1.0);
    assert!((s.v - 0.1).abs() < 1e-6 && cfg.get("vol_restore").is_none(), "{}", s.v);
}

#[test]
fn sleep_timer_while_ducked_restores_the_real_volume() {
    let (cfg, mut s) = (duck(), speaker(0.8, 0.5));
    let mut sound = Sound::new(&cfg);
    sound.set_sleep(1.0, 100.0, &cfg, &mut s);
    sound.tick(101.0, &noon(), ON, &cfg, &mut s);
    assert!((s.v - 0.24).abs() < 1e-9);
    sound.tick(141.0, &noon(), ON, &cfg, &mut s);
    assert!(s.v <= 0.24, "the fade-out must not get louder first");
    sound.tick(159.0, &noon(), ON, &cfg, &mut s);
    assert!(s.v < 0.1);
    sound.tick(160.0, &noon(), ON, &cfg, &mut s);
    assert_eq!(s.sent, ["pause"]);
    sound.tick(161.6, &noon(), Playback { playing: false, shown_playing: false, ..ON }, &cfg, &mut s);
    assert!(s.v == 0.8 && cfg.get("vol_restore").is_none(), "{}", s.v);
}

#[test]
fn volume_key_during_a_duck_restore_forgets_the_old_volume() {
    let (cfg, mut s) = (duck(), speaker(0.8, 0.5));
    let mut sound = Sound::new(&cfg);
    sound.tick(100.0, &noon(), ON, &cfg, &mut s);
    s.talk = 0.0;
    sound.tick(101.3, &noon(), ON, &cfg, &mut s);
    assert_eq!(cfg.get("vol_restore"), Some(json!(0.8)));
    sound.user_changed_volume(&cfg);
    assert!(cfg.get("vol_restore").is_none()); // else the next start / sleep timer brings 0.8 back
}

#[test]
fn volume_stays_down_until_the_pause_after_a_sleep_fade() {
    let (cfg, mut s) = (duck(), speaker(0.8, 0.5));
    let mut sound = Sound::new(&cfg);
    sound.set_sleep(0.35, 0.0, &cfg, &mut s); // 21 s
    for i in 0..110 {
        // 22 s of ticks; the talk ends during the fade
        s.talk = if i < 25 { 0.5 } else { 0.0 };
        sound.tick(i as f64 * 0.2, &noon(), ON, &cfg, &mut s);
    }
    assert!(s.v < 0.05, "{}", s.v); // Spotify may not have paused yet
    sound.tick(22.7, &noon(), ON, &cfg, &mut s);
    assert_eq!(s.v, 0.8);
}

#[test]
fn volume_left_low_by_a_killed_run_is_restored() {
    let (cfg, mut s) = (config(json!({"vol_restore": 0.7})), speaker(0.02, 0.0));
    let mut sound = Sound::new(&cfg);
    let paused = Playback { playing: false, shown_playing: false, ..ON };
    sound.tick(0.0, &noon(), Playback { ok: false, ..paused }, &cfg, &mut s);
    assert_eq!(s.v, 0.02);
    sound.tick(0.5, &noon(), paused, &cfg, &mut s);
    assert!(s.v == 0.7 && cfg.get("vol_restore").is_none());
}

#[test]
fn the_alarm_rings_once_a_day() {
    let cfg = config(json!({"alarm": {"on": true, "time": "08:00"}}));
    let (mut sound, mut s) = (Sound::new(&cfg), speaker(0.5, 0.0));
    let at = |time: &str, day| Clock { time: time.into(), day };
    let mut ring = |clock, now| sound.tick(now, &clock, ON, &cfg, &mut s);
    assert!(!ring(at("07:59", 5), 0.0));
    assert!(ring(at("08:00", 5), 60.0));
    assert!(!ring(at("08:00", 5), 60.2));
    assert!(!ring(at("08:01", 5), 120.0));
    assert!(ring(at("08:00", 6), 86460.0));
}

/// Windows lists a program's volume only once it has played something.
#[test]
fn the_alarm_starts_a_spotify_without_a_volume() {
    let cfg = config(json!({"alarm": {"on": true, "time": "12:00"}}));
    let (mut sound, mut s) = (Sound::new(&cfg), speaker(0.8, 0.0));
    let paused = Playback { playing: false, shown_playing: false, ..ON };
    s.there = false;
    assert!(sound.tick(0.0, &noon(), GONE, &cfg, &mut s));
    assert_eq!(s.sent, ["open"]);
    for i in 1..=10 {
        sound.tick(i as f64 * 0.4, &noon(), paused, &cfg, &mut s);
    }
    assert_eq!(s.sent, ["open", "play"]); // not with every look
    sound.tick(6.0, &noon(), paused, &cfg, &mut s);
    assert_eq!(s.sent, ["open", "play", "play"]); // it wasn't ready for the first one
    s.there = true;
    sound.tick(6.4, &noon(), ON, &cfg, &mut s);
    assert_eq!(s.v, 0.02);
    sound.tick(67.0, &noon(), ON, &cfg, &mut s);
    assert_eq!((s.v, s.sent.len(), sound.busy()), (0.8, 3, false));
}

const GONE: Playback = Playback { ok: false, playing: false, shown_playing: false };

/// Spotify closes for a while, then it is there again as Windows left it.
fn closes_and_comes_back(sound: &mut Sound, s: &mut Fake, cfg: &Config, now: f64) {
    (s.there, s.talk) = (false, 0.0);
    for i in 0..20 {
        sound.tick(now + i as f64 * 0.4, &noon(), GONE, cfg, s);
    }
    assert_eq!(cfg.get("vol_restore"), Some(json!(0.8)), "still known on the disk");
    s.there = true;
    for after in [60.0, 62.0] {
        sound.tick(now + after, &noon(), Playback { playing: false, shown_playing: false, ..ON }, cfg, s);
    }
    assert_eq!((s.v, cfg.get("vol_restore")), (0.8, None));
}

#[test]
fn spotify_closing_while_lowered_keeps_the_real_volume() {
    // while someone talks, and on the way back up
    for rising in [false, true] {
        let (cfg, mut s) = (duck(), speaker(0.8, 0.5));
        let mut sound = Sound::new(&cfg);
        sound.tick(100.0, &noon(), ON, &cfg, &mut s);
        if rising {
            s.talk = 0.0;
            sound.tick(101.3, &noon(), ON, &cfg, &mut s);
        }
        closes_and_comes_back(&mut sound, &mut s, &cfg, 101.4);
    }
    // during the sleep timer's fade (left alone, or switched off then), and right after its pause
    for (until, cancel) in [(50.0f64, false), (50.0, true), (60.1, false)] {
        let (cfg, mut s) = (duck(), speaker(0.8, 0.0));
        let mut sound = Sound::new(&cfg);
        sound.set_sleep(1.0, 0.0, &cfg, &mut s);
        for now in [45.0, until.min(55.0), until] {
            sound.tick(now, &noon(), ON, &cfg, &mut s);
        }
        assert!(s.v < 0.5);
        if cancel {
            s.there = false;
            sound.set_sleep(0.0, until, &cfg, &mut s);
        }
        closes_and_comes_back(&mut sound, &mut s, &cfg, until + 0.1);
    }
    // during the alarm's minute
    let (cfg, mut s) = (config(json!({"alarm": {"on": true, "time": "12:00"}})), speaker(0.8, 0.0));
    let mut sound = Sound::new(&cfg);
    sound.tick(0.0, &noon(), ON, &cfg, &mut s);
    sound.tick(20.0, &noon(), ON, &cfg, &mut s);
    closes_and_comes_back(&mut sound, &mut s, &cfg, 55.0);
}

#[test]
fn the_alarm_while_lowered_rises_to_the_real_volume() {
    let (cfg, mut s) = (duck(), speaker(0.8, 0.5));
    let mut sound = Sound::new(&cfg);
    sound.tick(0.0, &noon(), ON, &cfg, &mut s);
    cfg.set("alarm", json!({"on": true, "time": "12:00"}));
    sound.tick(1.0, &noon(), ON, &cfg, &mut s);
    assert_eq!(cfg.get("vol_restore"), Some(json!(0.8)));
    s.talk = 0.0;
    sound.tick(61.0, &noon(), ON, &cfg, &mut s);
    assert_eq!((s.v, cfg.get("vol_restore")), (0.8, None));
}

#[test]
fn the_real_volume_is_saved_before_it_is_lowered() {
    struct Watch<'a>(Fake, &'a Config);
    impl Speaker for Watch<'_> {
        fn volume(&mut self) -> Option<f64> {
            self.0.volume()
        }
        fn set_volume(&mut self, v: f64) {
            assert_eq!(self.1.get("vol_restore"), Some(json!(0.8)));
            self.0.set_volume(v);
        }
        fn peak(&mut self, names: &[&str]) -> f64 {
            self.0.peak(names)
        }
        fn play(&mut self) {}
        fn pause(&mut self) {}
        fn open_spotify(&mut self) {}
    }
    let cfg = duck();
    Sound::new(&cfg).tick(0.0, &noon(), ON, &cfg, &mut Watch(speaker(0.8, 0.5), &cfg));
    let cfg = config(json!({"alarm": {"on": true, "time": "12:00"}}));
    Sound::new(&cfg).tick(0.0, &noon(), ON, &cfg, &mut Watch(speaker(0.8, 0.0), &cfg));
}

#[test]
fn turning_the_alarm_down_ends_it() {
    let (cfg, mut s) = (config(json!({"alarm": {"on": true, "time": "12:00"}})), speaker(0.8, 0.0));
    let mut sound = Sound::new(&cfg);
    sound.tick(0.0, &noon(), ON, &cfg, &mut s);
    sound.tick(30.0, &noon(), ON, &cfg, &mut s);
    assert!(s.v > 0.3);
    s.v = 0.1;
    sound.user_changed_volume(&cfg);
    for now in [30.2, 61.0, 100.0] {
        assert!(!sound.tick(now, &noon(), ON, &cfg, &mut s)); // and it doesn't ring again
    }
    assert_eq!((s.v, cfg.get("vol_restore")), (0.1, None));
}
