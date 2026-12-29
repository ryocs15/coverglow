//! A made-up internet.
#![allow(dead_code)] // each test file uses its own part of this

use coverglow::config::Config;
use coverglow::net::{Http, Method, NetError, Request};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Answer = Result<Vec<u8>, NetError>;

pub struct FakeHttp {
    answer: Box<dyn Fn(&Request) -> Answer + Send + Sync>,
    /// Method, address and body of each request.
    pub seen: Mutex<Vec<(Method, String, String)>>,
}

impl FakeHttp {
    pub fn new(answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Arc<FakeHttp> {
        Arc::new(FakeHttp { answer: Box::new(answer), seen: Mutex::default() })
    }

    pub fn count(&self, part: &str) -> usize {
        self.seen.lock().unwrap().iter().filter(|(_, url, _)| url.contains(part)).count()
    }
}

impl Http for FakeHttp {
    fn send(&self, r: &Request) -> Answer {
        let body = String::from_utf8_lossy(&r.body).into_owned();
        self.seen.lock().unwrap().push((r.method, r.url.clone(), body));
        (self.answer)(r)
    }
}

pub fn ok(v: Value) -> Answer {
    Ok(v.to_string().into_bytes())
}

pub fn status(code: u16) -> Answer {
    Err(NetError::Status { code, retry_after: None, body: Vec::new() })
}

pub fn dropped() -> Answer {
    Err(NetError::Dropped { sent: false, why: "no internet".into() })
}

/// A good answer to a renewal of the login.
pub fn token() -> Answer {
    ok(json!({"access_token": "a", "expires_in": 3600}))
}

pub fn is_token(r: &Request) -> bool {
    r.url.starts_with("https://accounts.spotify.com/")
}

/// Settings of someone who is logged in, with all permissions.
pub fn logged_in(dir: &Path) -> Arc<Config> {
    let cfg = Config::load(&dir.join("config.json"));
    cfg.set("client_id", "c".into());
    cfg.set("refresh_token", "rt1".into());
    cfg.set("scopes", coverglow::web::SCOPES.into());
    Arc::new(cfg)
}

/// Wait for something another thread does.
pub fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
