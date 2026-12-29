//! Real data files must load, and lose nothing when saved. Works on copies and never prints their
//! contents. Run: COVERGLOW_DATA=<folder> cargo test --test real_files -- --ignored

use coverglow::config::Config;
use coverglow::import::load_imported_history;
use coverglow::paths::AppPaths;
use coverglow::stats::LiveStats;
use serde_json::Value;
use std::fs;
use std::path::Path;

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
#[ignore = "needs COVERGLOW_DATA"]
fn real_files_survive_a_load_and_save() {
    let real = AppPaths::in_dir(Path::new(&std::env::var("COVERGLOW_DATA").unwrap()));
    let dir = tempfile::tempdir().unwrap();
    let copy = AppPaths::in_dir(dir.path());
    for (from, to) in [(&real.config, &copy.config), (&real.stats, &copy.stats),
                       (&real.stats_import, &copy.stats_import)] {
        if from.exists() {
            fs::copy(from, to).unwrap();
        } else {
            println!("no {}", from.file_name().unwrap().display());
        }
    }
    if copy.config.exists() {
        let (mut before, cfg) = (json(&copy.config), Config::load(&copy.config));
        let had_token = before.as_object_mut().unwrap().shift_remove("refresh_token_enc").is_some();
        println!("config: {} keys, token: {had_token}", before.as_object().unwrap().len());
        assert_eq!(cfg.get("refresh_token").is_some(), had_token, "the token must decrypt");
        cfg.save();
        let mut after = json(&copy.config);
        after.as_object_mut().unwrap().shift_remove("refresh_token_enc");
        assert!(before == after, "config changed");
    }
    if copy.stats.exists() {
        let (before, mut stats) = (json(&copy.stats), LiveStats::load(&copy.stats));
        println!("stats: {} days", stats.file.days.len());
        stats.save(true);
        assert!(before == json(&copy.stats), "stats changed");
    }
    if copy.stats_import.exists() {
        println!("import: {} days", load_imported_history(&copy.stats_import).len());
        assert!(copy.stats_import.exists(), "the import was set aside");
    }
}
