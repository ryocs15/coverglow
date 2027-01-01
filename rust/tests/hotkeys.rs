use coverglow::config::Config;
use coverglow::win::hotkeys::{Keys, chosen};
use serde_json::json;
use std::path::Path;

#[test]
fn keys_are_written_as_people_read_them() {
    for text in ["Ctrl+Alt+P", "Ctrl+Alt+→", "Alt+Shift+F12", "Ctrl+7", "Ctrl+Alt+Shift+↑", "Alt+F"] {
        assert_eq!(Keys::parse(text).map(|k| k.to_string()).as_deref(), Some(text));
    }
    for wrong in ["", "P", "+", "Shift+P", "F5", "Ctrl+", "Ctrl+Ü", "Ctrl+F25", "Ctrl+F0", "Win+P", "Ctrl+Space"] {
        assert_eq!(Keys::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn only_some_keys_can_be_a_shortcut() {
    let p = b'P' as u16;
    assert_eq!(Keys::new(true, false, true, p).unwrap().to_string(), "Ctrl+Shift+P");
    assert_eq!(Keys::new(false, false, true, p), None); // it could no longer be typed
    for (key, name) in [(0x1B, "Esc"), (0x11, "Ctrl itself"), (0x20, "space")] {
        assert_eq!(Keys::new(true, true, false, key), None, "{name}");
    }
    let everywhere = |t: &str| Keys::parse(t).unwrap().needed_elsewhere();
    assert!(everywhere("Ctrl+C") && everywhere("Alt+F4"));
    assert!(!everywhere("Ctrl+Alt+C") && !everywhere("Ctrl+Shift+C") && !everywhere("Ctrl+F4"));
}

#[test]
fn the_settings_change_single_shortcuts() {
    let cfg = Config::load(Path::new("no such folder/config.json"));
    let names = |cfg: &Config| chosen(cfg).map(|k| k.to_string());
    let usual = ["Ctrl+Alt+P", "Ctrl+Alt+→", "Ctrl+Alt+←", "Ctrl+Alt+↑", "Ctrl+Alt+↓", "Ctrl+Alt+S", "Ctrl+Alt+L"];
    assert_eq!(names(&cfg), usual);
    cfg.set("shortcuts", json!({"hk_next": "Alt+Shift+N", "hk_prev": "nonsense", "hk_like": 5}));
    let mut want = usual;
    want[1] = "Alt+Shift+N";
    assert_eq!(names(&cfg), want);
    cfg.set("shortcuts", json!("nonsense"));
    assert_eq!(names(&cfg), usual);
}
