use coverglow::store::*;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Hold a file the way an antivirus or backup program does: nobody else may open it.
fn hold(path: &Path) -> fs::File {
    OpenOptions::new().read(true).share_mode(0).open(path).unwrap()
}

#[test]
fn cache_names_are_safe() {
    let p = cache_file(Path::new("c"), "lyrics", "a/b:c?\"d");
    let name = p.file_name().unwrap().to_str().unwrap();
    assert!(name.len() == 20 && name.chars().all(|c| "0123456789abcdef".contains(c)), "{name}");
    // SHA-256 of "abc": other names would leave the files of the last version behind
    assert!(cache_file(Path::new("c"), "covers", "abc").ends_with("covers/ba7816bf8f01cfea4141"));
}

#[test]
fn cache_keeps_only_the_newest_files() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..5u64 {
        let p = cache_file(dir.path(), "covers", &i.to_string());
        cache_write(&p, b"x");
        let f = OpenOptions::new().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i)).unwrap();
    }
    cache_trim(dir.path(), "covers", 3);
    let left: Vec<bool> =
        (0..5).map(|i| cache_file(dir.path(), "covers", &i.to_string()).exists()).collect();
    assert_eq!(left, [false, false, true, true, true]);
}

#[test]
fn a_broken_cache_file_reads_as_missing() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("queue.json");
    assert!(cache_read(&p).is_none());
    fs::write(&p, "[{\"id\": \"1\", \"na").unwrap();
    assert!(cache_read(&p).is_none());
    cache_write(&p, b"[1]");
    assert_eq!(cache_read(&p), Some(json!([1])));
}

#[test]
fn a_locked_stats_file_is_retried_and_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    let text = r#"{"days": {"2025-01-01": {"sec": 99}}}"#;
    fs::write(&p, text).unwrap();

    let held = hold(&p); // locked for a moment
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    assert_eq!(read_json(&p).unwrap()["days"]["2025-01-01"]["sec"], 99);
    t.join().unwrap();

    let held = hold(&p); // locked the whole time
    let e = read_json_wait(&p, Duration::from_millis(100)).unwrap_err();
    assert!(matches!(e, ReadError::Locked(_)), "{e:?}");
    set_aside(&p, &e);
    drop(held);
    assert!(save_text(&p, "{}").is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), text);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

    read_json(&p).unwrap(); // readable again: may be written again
    save_text(&p, "{}").unwrap();
}

#[test]
fn broken_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    assert!(matches!(read_json(&p), Err(ReadError::Missing)));
    fs::write(&p, "{").unwrap();
    let e = read_json(&p).unwrap_err();
    assert!(matches!(e, ReadError::Broken(_)), "{e:?}");
    set_aside(&p, &e);
    assert_eq!(fs::read_to_string(dir.path().join("stats.json.bad")).unwrap(), "{");
    save_text(&p, "{}").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "{}");
}

/// A power cut in the middle of writing must not cost the old file.
#[test]
fn a_failed_save_leaves_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats.json");
    save_text(&p, "old").unwrap();
    fs::create_dir(dir.path().join("stats.json.tmp")).unwrap(); // nothing can be written there
    assert!(save_text(&p, "new").is_err());
    assert_eq!(fs::read_to_string(&p).unwrap(), "old");
}

#[test]
fn a_locked_file_that_was_deleted_may_be_written_anew() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("stats_import.json");
    fs::write(&p, "{}").unwrap();
    let held = hold(&p);
    set_aside(&p, &read_json_wait(&p, Duration::ZERO).unwrap_err());
    drop(held);
    fs::remove_file(&p).unwrap();
    save_text(&p, "1").unwrap();
    save_text(&p, "2").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "2");
}
