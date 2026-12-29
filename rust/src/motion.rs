//! Everything that moves by itself: the wave, the play button, colours and the window's fade.

use crate::num::py_round;
use crate::palette::{Palette, mix_scheme};
use crate::timing::ease;
use crate::widget::LAM;

/// Height of the wave while playing.
const AMP: f64 = 3.0;

/// How loud the music is right now, 0..1. Mastered music keeps peaks high all the time, so the
/// peak is scaled by the lowest and highest of the last few seconds: beats swing between 0 and 1.
#[derive(Default)]
pub struct Level {
    pub value: f64,
    range: Option<(f64, f64)>,
    last: Option<f64>,
}

impl Level {
    /// peak: Spotify's output level; None if the wave doesn't react to the music now.
    pub fn step(&mut self, now: f64, peak: Option<f64>) {
        let Some(p) = peak else {
            self.value *= 0.8;
            self.range = None;
            return;
        };
        let (lo, hi) = self.range.unwrap_or((p * 0.6, p));
        // frames since the last look, at 60 a second
        let k = self.last.map_or(1.0, |last| ((now - last) * 60.0).clamp(0.2, 3.0));
        self.last = Some(now);
        let hi = p.max(hi + (lo - hi) * 0.015 * k); // the ceiling slowly drops
        let lo = p.min(lo + (hi - lo) * 0.015 * k); // the floor slowly rises
        self.range = Some((lo, hi));
        let target = if p < 0.01 { 0.0 } else { ((p - lo) / (hi - lo).max(0.04)).clamp(0.0, 1.0) };
        let speed = if target > self.value { 0.7 } else { 0.3 }; // rise fast, fall slowly
        self.value += (target - self.value) * (speed * k).min(1.0);
    }
}

/// The wave of the progress bar.
#[derive(Default)]
pub struct Wave {
    pub amp: f64,
    pub phase: f64,
}

impl Wave {
    /// level: the music's, if the wave follows it. Returns whether it still moves.
    pub fn step(&mut self, dt: f64, on: bool, level: Option<f64>) -> bool {
        let level = level.filter(|_| on);
        let target = if on { AMP * level.map_or(1.0, |l| 0.25 + 1.75 * l) } else { 0.0 };
        let mut moving = (self.amp - target).abs() > 0.05;
        if moving {
            self.amp += (target - self.amp) * (dt * if level.is_some() { 30.0 } else { 6.0 }).min(1.0);
        } else {
            self.amp = target;
        }
        if self.amp > 0.05 {
            // flows a bit faster as the music gets louder
            self.phase += dt * LAM / 1.4 * level.map_or(1.0, |l| 0.7 + 0.8 * l);
            moving = true;
        }
        moving
    }
}

/// Corner radius of the play button on its way to a pill (playing) or a squircle (paused), and
/// whether it still changes.
pub fn play_radius(r: f64, dt: f64, playing: bool) -> (f64, bool) {
    let target = if playing { 28.0 } else { 16.0 };
    if (r - target).abs() > 0.2 { (r + (target - r) * (dt * 12.0).min(1.0), true) } else { (target, false) }
}

/// Half a second from one set of colours to another.
#[derive(Default)]
pub struct ColorFade(Option<(Palette, Palette, f64)>);

impl ColorFade {
    pub fn start(&mut self, from: Palette, to: Palette) {
        self.0 = Some((from, to, 0.0));
    }

    pub fn stop(&mut self) {
        self.0 = None;
    }

    /// The colours for this frame; None if nothing fades.
    pub fn step(&mut self, dt: f64) -> Option<Palette> {
        let (from, to, t) = self.0.as_mut()?;
        *t += dt / 0.5;
        if *t >= 1.0 {
            return self.0.take().map(|(_, to, _)| to);
        }
        Some(mix_scheme(from, to, 1.0 - (1.0 - *t).powi(3)))
    }
}

/// How opaque the window should be, 0..255. Settings are in percent.
pub fn target_alpha(opacity: f64, idle: f64, hover_opaque: bool, inside: bool) -> u8 {
    let percent = if hover_opaque && !inside { opacity.min(idle) } else { opacity };
    py_round(255.0 * percent / 100.0).clamp(0.0, 255.0) as u8
}

/// The next step towards it: in fast, out slowly.
pub fn next_alpha(current: u8, target: u8, frame_ms: f64) -> u8 {
    let (cur, to) = (current as f64, target as f64);
    let next = cur + (to - cur) * ease(if to > cur { 0.35 } else { 0.18 }, frame_ms);
    let rounded = py_round(next) as u8;
    if (to - next).abs() < 2.0 || rounded == current { target } else { rounded }
}
