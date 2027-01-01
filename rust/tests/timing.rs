use coverglow::timing::{FRAME_MS, ease, frame_ms, next_due, poll_interval};

#[test]
fn frame_pacing_keeps_the_chosen_rate_despite_late_timers() {
    let mut due = 0.0;
    for _ in 0..300 {
        // Windows wakes up on a 15.6 ms grid, never early
        let woke = (due / 0.015625_f64).ceil() * 0.015625;
        due = next_due(due, woke, 1000.0 / 30.0);
    }
    assert!((due - 10.0).abs() < 0.05, "{due}"); // 300 frames at 30 fps = 10 s, not ~14 s
    assert_eq!(next_due(1.0, 5.0, 1000.0 / 60.0), 5.0); // far behind (sleep): no catch-up burst
    // one 30 fps frame = two 60 fps frames
    assert!((ease(0.3, 32.0) - (1.0 - 0.7_f64.powi(2))).abs() < 1e-9);
}

#[test]
fn short_animations_follow_the_screen() {
    assert_eq!([0.0, 1.0, 60.0].map(frame_ms), [FRAME_MS; 3]); // unknown or slow: as always
    assert_eq!([144.0, 240.0].map(frame_ms), [1000.0 / 144.0; 2]);
}

#[test]
fn queue_is_checked_rarely_unless_shown() {
    assert_eq!(poll_interval(true, true, 0), 8);
    assert_eq!(poll_interval(true, false, 0), 30); // likes made in the Spotify app show within ~30 s
    assert_eq!(poll_interval(false, true, 0), 60);
    assert_eq!(poll_interval(true, true, 1), 16);
    assert_eq!(poll_interval(true, true, 2), 32);
    assert_eq!(poll_interval(true, true, 5), 60);
    assert_eq!(poll_interval(false, false, 9), 60);
    assert_eq!(poll_interval(true, true, 5000), 60); // offline for days
}
