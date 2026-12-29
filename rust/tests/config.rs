use coverglow::config::Config;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn on_disk(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

#[test]
fn config_encrypts_token_and_migrates_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    fs::write(&p, r#"{"client_id": "x", "refresh_token": "secret-rt"}"#).unwrap();
    let c = Config::load(&p); // old plain-text file: encrypted on load
    assert_eq!(c.get("refresh_token"), Some(json!("secret-rt")));
    let raw = fs::read_to_string(&p).unwrap();
    assert!(!raw.contains("secret-rt") && raw.contains("refresh_token_enc"), "{raw}");
    assert_eq!(Config::load(&p).get("refresh_token"), Some(json!("secret-rt"))); // round trip
}

#[test]
fn corrupt_config_is_set_aside_not_overwritten() {
    for broken in ["", "[1, 2]"] {
        // e.g. empty after a power cut, or not an object at all
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, broken).unwrap();
        let c = Config::load(&p);
        c.set("x", json!(1));
        c.save();
        assert_eq!(fs::read_to_string(dir.path().join("config.json.bad")).unwrap(), broken);
        assert_eq!(on_disk(&p)["x"], 1);
    }
}

#[test]
fn half_an_emoji_does_not_cost_the_settings() {
    // Python writes a title cut in the middle of an emoji as a lone \ud83d and reads it back
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    let text = r#"{"a": "x\ud83d", "b": "\ude00\ud83d\ude00", "c": "\\ud83d", "lang": "tr"}"#;
    fs::write(&p, text).unwrap();
    let c = Config::load(&p);
    let want = [("a", "x\u{fffd}"), ("b", "\u{fffd}😀"), ("c", "\\ud83d"), ("lang", "tr")];
    for (key, value) in want {
        assert_eq!(c.get(key), Some(json!(value)), "{key}");
    }
}

#[test]
fn config_keeps_unknown_keys() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    let data = json!({"lang": "tr", "scale": 1.0, "zz_future": [1, {"a": "İstanbul 東京 🎵"}]});
    fs::write(&p, data.to_string()).unwrap();
    let c = Config::load(&p);
    c.set_default("lang", json!("en")); // already set: kept
    c.set_default("new", json!(true));
    c.save();
    let mut want = data;
    want["new"] = json!(true);
    assert_eq!(on_disk(&p), want);
}

#[test]
fn python_encrypted_token_decrypts() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/dpapi_config.json");
    let text = fs::read(fixture).expect("run rust/tools/golden.py first");
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    fs::write(&p, text).unwrap();
    assert_eq!(Config::load(&p).get("refresh_token"), Some(json!("secret-rt")));
}

#[test]
fn an_undecryptable_token_is_dropped_and_the_rest_kept() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("config.json");
    fs::write(&p, r#"{"client_id": "x", "refresh_token_enc": "AAAA"}"#).unwrap();
    let c = Config::load(&p); // copied from another PC
    assert_eq!((c.get("refresh_token"), c.get("client_id")), (None, Some(json!("x"))));
}
