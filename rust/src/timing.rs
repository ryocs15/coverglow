//! Frame pacing and how often to ask Spotify.

/// Frame of what moves all the time at the "smooth" setting (~64 fps; saver: 2x). Whole Windows timer ticks
/// (15.625 ms): with 1000 / 60 about 7 frames a second would wait a whole extra tick.
pub const FRAME_MS: f64 = 1000.0 / 64.0;

/// Time between two pictures of a short animation: as many as the screen shows.
/// shortcut: 144 a second at most, one takes up to 5 ms to draw; raise it when drawing gets faster.
pub fn frame_ms(hz: f64) -> f64 {
    if hz > 1.0 { FRAME_MS.min(1000.0 / hz.min(144.0)) } else { FRAME_MS }
}

/// Wake-up time (s) of the next tick. Windows timers wake up to ~15.6 ms late, so counting from
/// the previous due time (not from now) keeps the average at 1000 / interval per second.
pub fn next_due(due: f64, now: f64, interval_ms: f64) -> f64 {
    (due + interval_ms / 1000.0).max(now) // fell behind (slow frame, sleep): no catch-up burst
}

/// Per-frame step of an exponential approach tuned at 16 ms, for a frame of ms: the same
/// duration at 30 or 60 fps.
pub fn ease(speed: f64, ms: f64) -> f64 {
    1.0 - (1.0 - speed).powf(ms / 16.0)
}

/// Seconds between queue checks. Song changes and button presses check at once anyway, so the
/// list is only polled often while it's on screen; after failures the wait doubles.
pub fn poll_interval(playing: bool, watching: bool, fails: u32) -> u64 {
    let base: u64 = match (playing, watching) {
        (true, true) => 8,
        (true, false) => 30, // likes made elsewhere show
        _ => 60,
    };
    base.saturating_mul(2u64.saturating_pow(fails)).min(60)
}
