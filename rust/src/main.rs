use coverglow::{config::Config, log, paths::AppPaths, update::APP_VERSION};

fn main() {
    let paths = AppPaths::app();
    log::init(&paths.log);
    let _config = Config::load(&paths.config);
    log::log(&format!("started {APP_VERSION}"));
}
