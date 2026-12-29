#![cfg(not(feature = "real-data"))]

use coverglow::paths::AppPaths;
use coverglow::seed_dev::seed;
use serde_json::{Value, json};
use std::fs;

#[test]
fn dev_data_is_copied_once_without_the_login() {
    let (real_dir, dev_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (real, dev) = (AppPaths::in_dir(real_dir.path()), AppPaths::in_dir(dev_dir.path()));
    seed(&real, &dev); // no real app: nothing to copy
    assert_eq!(fs::read_dir(dev_dir.path()).unwrap().count(), 0);

    let config = json!({"lang": "tr", "ui": "neu", "x": 5, "y": 6, "locked": true, "vol_restore": 0.7, "client_id": "c", "duck": true,
                        "alarm": {"on": true, "time": "07:10"},
                        "refresh_token_enc": "secret", "refresh_token": "secret"});
    fs::write(&real.config, config.to_string()).unwrap();
    fs::write(&real.stats, r#"{"days": {}}"#).unwrap();
    fs::write(&real.last_art, b"jpg").unwrap();
    fs::write(real_dir.path().join("something else.txt"), "x").unwrap();
    seed(&real, &dev);
    let copied: Value = serde_json::from_slice(&fs::read(&dev.config).unwrap()).unwrap();
    assert_eq!(copied, json!({"lang": "tr", "ui": "neu", "client_id": "c", "duck": false, "hotkeys": false,
                               "alarm": {"on": false, "time": "07:10"}}));
    assert_eq!(fs::read(&dev.last_art).unwrap(), b"jpg");
    assert_eq!(fs::read_dir(dev_dir.path()).unwrap().count(), 3);
    assert_eq!(fs::read_to_string(&real.config).unwrap(), config.to_string());

    fs::write(&real.stats, "changed").unwrap();
    seed(&real, &dev); // a second start copies nothing
    assert_eq!(fs::read_to_string(&dev.stats).unwrap(), r#"{"days": {}}"#);
}
