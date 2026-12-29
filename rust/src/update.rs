//! Finding a newer release on GitHub, downloading its installer, and the installer's command line.

use crate::net::{Http, NetError, Request, read};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Error, Result as IoResult};
use std::path::{Path, PathBuf};
use std::fs;
use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const UPDATE_PREFIX: &str = "https://github.com/ryocs15/coverglow/releases/download/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub tag: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// "v1.10.0" -> [1, 10, 0], so versions compare as numbers, not text.
pub fn version_tuple(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split('.').filter_map(|x| x.parse().ok()).collect()
}

/// CoverglowSetup.exe of the release, if it is newer than `current`, really comes from this repo
/// and has a digest to check the download against.
pub fn pick_update(release: &Value, current: &str) -> Option<Update> {
    let tag = release["tag_name"].as_str()?;
    if version_tuple(tag) <= version_tuple(current) {
        return None;
    }
    let (asset, url) = release["assets"].as_array()?.iter().find_map(|a| {
        let url = a["browser_download_url"].as_str()?;
        (a["name"] == "CoverglowSetup.exe" && url.starts_with(UPDATE_PREFIX)).then_some((a, url))
    })?;
    Some(Update {
        tag: tag.into(),
        url: url.into(),
        size: asset["size"].as_u64().unwrap_or(0),
        sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase(),
    })
}

/// The newer release's installer, if there is one.
pub fn latest_release(http: &dyn Http) -> Result<Option<Update>, NetError> {
    let mut r = Request::get("https://api.github.com/repos/ryocs15/coverglow/releases/latest".into());
    r.headers.push(("Accept", "application/vnd.github+json".into()));
    r.timeout = Duration::from_secs(10);
    let release = serde_json::from_slice(&read(http, &r)?).map_err(|e| NetError::Other(e.to_string()))?;
    Ok(pick_update(&release, APP_VERSION))
}

/// Download the installer into the folder, alone. An error if it isn't the file that GitHub listed;
/// nothing is written then.
pub fn download_update(http: &dyn Http, u: &Update, folder: &Path) -> IoResult<PathBuf> {
    fs::create_dir_all(folder)?;
    for old in fs::read_dir(folder)?.flatten() {
        let _ = fs::remove_file(old.path());
    }
    let mut r = Request::get(u.url.clone());
    r.timeout = Duration::from_secs(600);
    let file = read(http, &r).map_err(|e| Error::other(e.to_string()))?;
    if (u.size > 0 && file.len() as u64 != u.size) || hex::encode(Sha256::digest(&file)) != u.sha256 {
        return Err(Error::other(format!("download check failed: {} bytes", file.len())));
    }
    let tag: String = u.tag.chars().filter(|c| c.is_ascii_alphanumeric() || ".-".contains(*c)).collect();
    let path = folder.join(format!("CoverglowSetup-{tag}.exe"));
    fs::write(&path, file)?;
    Ok(path)
}

/// Where the installer notes a per-user install (under HKEY_CURRENT_USER); the name is AppId in Coverglow.iss.
pub const INSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{52846197-9AA4-4AF0-962C-FC389C3B927B}_is1";

/// Was it installed for this user only? Such installs live under %LOCALAPPDATA%, or in a folder the
/// user picked: `noted` is the one in INSTALL_KEY. Any other is for all users, and needs admin rights.
pub fn is_per_user(app_dir: &str, local_appdata: Option<&str>, noted: Option<&str>) -> bool {
    let norm = |p: &str| p.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (dir, local) = (norm(app_dir), norm(local_appdata.unwrap_or("")));
    !local.is_empty() && dir.starts_with(&local) || noted.is_some_and(|n| norm(n) == dir)
}

/// Silent install over this copy: same folder, same scope.
pub fn installer_args(path: &str, app_dir: &str, per_user: bool) -> Vec<String> {
    let scope = if per_user { "/CURRENTUSER" } else { "/ALLUSERS" };
    let dir = format!("/DIR={app_dir}");
    [path, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", scope, &dir, "/RELAUNCH=1"]
        .map(String::from)
        .to_vec()
}
