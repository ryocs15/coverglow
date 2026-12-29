use coverglow::paths::{AppPaths, DATA_FOLDER, MUTEX_NAME};
use std::path::Path;

#[cfg(not(feature = "real-data"))]
#[test]
fn dev_builds_use_their_own_folder_and_mutex() {
    assert_eq!(DATA_FOLDER, "Coverglow-dev");
    assert_eq!(MUTEX_NAME, "Local\\Coverglow-dev");
    let p = AppPaths::in_dir(Path::new("D:\\x"));
    assert_eq!(p.stats_import, Path::new("D:\\x\\stats_import.json"));
    assert_eq!(p.cache, Path::new("D:\\x\\cache"));
}
