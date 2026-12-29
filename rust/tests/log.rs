use coverglow::log::{self, ErrorLimiter};
use std::fs;

#[test]
fn the_same_error_is_logged_once_a_minute() {
    let mut lim = ErrorLimiter::new();
    let mut logged = 0;
    for (text, now) in [("A", 1000.0), ("A", 1000.0), ("A", 1061.0), ("B", 1061.0)] {
        logged += lim.should_log(text, now) as i32;
    }
    assert_eq!(logged, 3);
}

#[test]
fn log_reset_past_one_megabyte() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.log");
    fs::write(&big, vec![b'.'; 1_000_001]).unwrap();
    log::init(&big);
    log::log("x");
    let text = fs::read_to_string(&big).unwrap();
    assert_eq!(text.lines().count(), 1, "{text:.80}");
    assert!(text.ends_with(" x\n") || text.ends_with(" x\r\n"), "{text}");

    let small = dir.path().join("small.log");
    fs::write(&small, "0123456789").unwrap();
    log::init(&small);
    log::log("y");
    let text = fs::read_to_string(&small).unwrap();
    assert!(text.starts_with("0123456789") && text.trim_end().ends_with(" y"), "{text}");
}
