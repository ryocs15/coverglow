//! Picking an update from GitHub's "latest release" answer and the installer's command line.

use serde_json::Value;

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

/// Silent install over this copy: same folder, same scope (per-user installs live under
/// %LOCALAPPDATA%; anything else is an all-users install and asks for admin rights as before).
pub fn installer_args(path: &str, app_dir: &str, local_appdata: Option<&str>) -> Vec<String> {
    let norm = |p: &str| p.replace('/', "\\").to_lowercase();
    let local = norm(local_appdata.unwrap_or(""));
    let per_user = !local.is_empty() && norm(app_dir).starts_with(&local);
    let scope = if per_user { "/CURRENTUSER" } else { "/ALLUSERS" };
    let dir = format!("/DIR={app_dir}");
    [path, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", scope, &dir, "/RELAUNCH=1"]
        .map(String::from)
        .to_vec()
}
