use coverglow::config::Config;
use coverglow::store::{ReadError, read_json, set_aside};
use coverglow::win::startup;
use serde_json::json;
use std::fs;
use std::io;

/// Never the real key.
const KEY: &str = r"Software\CoverglowRustTest";

#[test]
fn the_startup_entry_is_written_and_removed() {
    let old = |on| startup::write(KEY, "SpotifyWidget", on);
    old(Some("old.exe")).unwrap(); // from before the app was renamed
    startup::set(KEY, true, r#""C:\Program Files\Coverglow\Coverglow.exe""#);
    assert_eq!(startup::read(KEY, "Coverglow").as_deref(), Some(r#""C:\Program Files\Coverglow\Coverglow.exe""#));
    assert_eq!(startup::read(KEY, "SpotifyWidget"), None);
    startup::set(KEY, false, "unused");
    startup::set(KEY, false, "unused"); // already gone: fine
    assert_eq!(startup::read(KEY, "Coverglow"), None);
    startup::delete_key(KEY);
}

#[test]
fn unread_settings_do_not_turn_on_autostart() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    fs::write(&p, "{}").unwrap();
    let cfg = Config::load(&p);
    cfg.set("startup", json!(true));
    let wanted = || startup::wanted(&cfg, &p);
    assert!(wanted());
    set_aside(&p, &ReadError::Locked(io::Error::from_raw_os_error(32))); // "startup" is only the default here
    assert!(!wanted());
    read_json(&p).unwrap();
    assert!(wanted());
    cfg.set("startup", json!(false));
    assert!(!wanted());
}
