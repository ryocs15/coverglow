#[path = "common/http.rs"]
mod http;

use coverglow::net::Request;
use coverglow::update::*;
use http::FakeHttp;
use serde_json::{Value, json};
use sha2::Digest;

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
    assert!(version_tuple("v1.10.0") > version_tuple("1.9.3"));
    let read = |name: &str| std::fs::read_to_string(name).unwrap();
    assert!(read("../Coverglow.iss").contains(&format!("#define AppVersion \"{APP_VERSION}\"")), "bump AppVersion in Coverglow.iss");
    assert!(read("../Coverglow.iss").contains(&format!("AppId={{{}", INSTALL_KEY.rsplit('\\').next().unwrap().trim_end_matches("_is1"))));
    // the exe's own version: twice as numbers, twice as text
    let (rc, numbers) = (read("coverglow.rc"), format!("VERSION {},0", APP_VERSION.replace('.', ",")));
    assert_eq!([rc.matches(&numbers).count(), rc.matches(&format!("Version\", \"{APP_VERSION}\"")).count()], [2, 2], "bump coverglow.rc");
}

#[test]
fn silent_install_keeps_the_folder_and_scope() {
    let local = Some(r"C:\Users\Ada\AppData\Local");
    let mine = r"c:\users\ada\appdata\local\Programs\Coverglow"; // other letter case than LOCALAPPDATA
    assert!(is_per_user(mine, local, None));
    let shared = r"C:\Program Files\Coverglow";
    assert!(!is_per_user(shared, local, None));
    assert!(!is_per_user(r"C:\Coverglow", None, None)); // no LOCALAPPDATA
    // a folder the user picked: the installer noted for this user where it is
    let picked = r"D:\Apps\Coverglow";
    assert!(is_per_user(picked, local, Some(r"D:\apps\Coverglow\")));
    assert!(!is_per_user(shared, local, Some(r"D:\Apps\Coverglow\"))); // another copy
    assert!(!is_per_user(picked, local, Some("")));

    let args = |per_user| installer_args("setup.exe", picked, per_user);
    let has = |args: &[String], a: &str| args.iter().any(|x| x == a);
    assert!(has(&args(true), "/CURRENTUSER") && has(&args(false), "/ALLUSERS"));
    for all in [args(true), args(false)] {
        assert!(all[0] == "setup.exe" && has(&all, "/VERYSILENT") && has(&all, "/RELAUNCH=1") && has(&all, r"/DIR=D:\Apps\Coverglow"));
    }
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

/// Download these bytes, listed with this size and the digest of "installer". Returns what is in the folder then.
fn download(answer: fn() -> http::Answer, size: u64, tag: &str) -> (bool, Vec<(String, Vec<u8>)>) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Coverglow-update");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("CoverglowSetup-v1.exe"), "old").unwrap();
    let sha256 = hex::encode(sha2::Sha256::digest(b"installer"));
    let u = Update { tag: tag.into(), url: format!("{UPDATE_PREFIX}{tag}/CoverglowSetup.exe"), size, sha256 };
    let url = u.url.clone();
    let net = FakeHttp::new(move |r: &Request| {
        assert_eq!(r.url, url);
        answer()
    });
    let path = download_update(&*net, &u, &folder);
    let files = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path());
    let files: Vec<_> = files.map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap())).collect();
    if let Ok(path) = &path {
        assert_eq!(path.parent(), Some(&*folder));
        assert!(path.exists());
    }
    (path.is_ok(), files)
}

#[test]
fn downloaded_update_must_match_the_listed_digest() {
    let good = || Ok(b"installer".to_vec());
    // the old one is gone
    assert_eq!(download(good, 9, "v99.0.0"), (true, vec![("CoverglowSetup-v99.0.0.exe".into(), b"installer".to_vec())]));
    assert!(download(good, 0, "v99.0.0").0); // no size listed
}

#[test]
fn a_download_that_differs_is_thrown_away() {
    let bad: [(fn() -> http::Answer, u64); 6] = [
        (|| Ok(b"Installer".to_vec()), 9),
        (|| Ok(b"install".to_vec()), 9),
        (|| Ok(b"installer and more".to_vec()), 9),
        (|| Ok(b"installer".to_vec()), 10),
        (|| Ok(b"<html>Sign in to this Wi-Fi</html>".to_vec()), 9),
        (http::dropped, 9),
    ];
    for (i, (answer, size)) in bad.into_iter().enumerate() {
        assert_eq!(download(answer, size, "v99.0.0"), (false, vec![]), "{i}");
    }
}

#[test]
fn a_tag_cannot_leave_the_folder() {
    let (ok, files) = download(|| Ok(b"installer".to_vec()), 9, r"v9/../..\x:y");
    assert!(ok && files.len() == 1, "{files:?}");
}
