#[path = "common/http.rs"]
mod http;

use coverglow::net::Request;
use coverglow::update::*;
use http::FakeHttp;
use serde_json::{Value, json};

fn asset() -> Value {
    json!({"name": "CoverglowSetup.exe", "size": 3, "digest": "sha256:ABC",
           "browser_download_url": format!("{UPDATE_PREFIX}v99.0.0/CoverglowSetup.exe")})
}

fn pick(tag: &str, asset: &Value) -> Option<Update> {
    pick_update(&json!({"tag_name": tag, "assets": [asset]}), APP_VERSION)
}

#[test]
fn update_takes_only_a_newer_installer_from_this_repo() {
    let good = asset();
    let want = Update {
        tag: "v99.0.0".into(),
        url: good["browser_download_url"].as_str().unwrap().into(),
        size: 3,
        sha256: "abc".into(),
    };
    assert_eq!(pick("v99.0.0", &good), Some(want));
    assert_eq!(pick(&format!("v{APP_VERSION}"), &good), None); // not newer
    let mut evil = good;
    evil["browser_download_url"] = json!("https://example.com/CoverglowSetup.exe");
    assert_eq!(pick("v99.0.0", &evil), None); // other host
    assert_eq!(pick_update(&json!({"message": "rate limited"}), APP_VERSION), None);
}

#[test]
fn update_without_a_digest_is_not_offered() {
    let mut a = asset();
    a.as_object_mut().unwrap().remove("digest");
    assert_eq!(pick("v99.0.0", &a), None);
}

#[test]
fn version_compare_and_installer_in_sync() {
    // the Coverglow.iss half comes with the installer (stage 7)
    assert!(version_tuple("v1.10.0") > version_tuple("1.9.3"));
    assert_eq!(version_tuple("v2.0.0"), version_tuple(APP_VERSION));
}

#[test]
fn silent_install_keeps_the_folder_and_scope() {
    let local = Some(r"C:\Users\Ada\AppData\Local");
    let has = |args: &[String], a: &str| args.iter().any(|x| x == a);
    let mine = r"c:\users\ada\appdata\local\Programs\Coverglow"; // other letter case than LOCALAPPDATA
    let per_user = installer_args("setup.exe", mine, local);
    assert!(has(&per_user, "/CURRENTUSER") && has(&per_user, &format!("/DIR={mine}")));
    let shared = r"C:\Program Files\Coverglow";
    let all = installer_args("setup.exe", shared, local);
    assert!(has(&all, "/ALLUSERS") && has(&all, &format!("/DIR={shared}")));
    assert!(all[0] == "setup.exe" && has(&all, "/VERYSILENT") && has(&all, "/RELAUNCH=1"));
    assert!(has(&installer_args("setup.exe", r"C:\Coverglow", None), "/ALLUSERS")); // no LOCALAPPDATA
}

#[test]
fn the_latest_release_is_asked_for() {
    let net = FakeHttp::new(|r: &Request| {
        assert_eq!(r.url, "https://api.github.com/repos/ryocs15/coverglow/releases/latest");
        assert!(r.headers.contains(&("Accept", "application/vnd.github+json".into())));
        http::ok(json!({"tag_name": "v99.0.0", "draft": false, "assets": [asset()]}))
    });
    assert_eq!(latest_release(&*net).unwrap().unwrap().tag, "v99.0.0");
}

#[test]
fn an_odd_answer_is_no_update() {
    for odd in ["[]", "7", "null", "", "<html>", r#"{"tag_name": "v99.0.0", "assets": null}"#, r#"{"tag_name": 99, "assets": []}"#] {
        let net = FakeHttp::new(|_| Ok(odd.into()));
        assert!(!matches!(latest_release(&*net), Ok(Some(_))), "{odd}");
    }
    assert!(latest_release(&*FakeHttp::new(|_| http::status(403))).is_err());
}
