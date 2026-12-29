//! Requests to Spotify's Web API, and keeping the login alive.

use crate::config::Config;
use crate::log::{log, monotonic};
use crate::net::{Http, Method, NetError, Request, query, read};
use serde_json::Value;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

/// The permissions the login asks for.
pub const SCOPES: &str = "user-read-playback-state user-read-currently-playing user-library-read user-library-modify user-modify-playback-state playlist-read-private playlist-read-collaborative";
const API: &str = "https://api.spotify.com/v1";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";

pub enum WebError {
    NotConnected,
    /// Spotify said "too many requests": nothing is sent for now.
    Waiting,
    Net(NetError),
    /// An answer to a login that makes no sense.
    Reply,
}

impl WebError {
    /// Spotify's status code.
    pub fn code(&self) -> Option<u16> {
        match self {
            WebError::Waiting => Some(429),
            WebError::Net(NetError::Status { code, .. }) => Some(*code),
            _ => None,
        }
    }

    /// A brief problem of the connection?
    pub fn is_transient(&self) -> bool {
        matches!(self, WebError::Net(e) if e.is_transient())
    }
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            WebError::NotConnected => f.write_str("not connected"),
            WebError::Waiting => f.write_str("waiting for Spotify's rate limit"),
            WebError::Net(e) => e.fmt(f),
            WebError::Reply => f.write_str("unexpected reply"),
        }
    }
}

impl fmt::Debug for WebError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Default)]
struct Access {
    token: Option<String>,
    expires: f64,
    /// Send nothing before then.
    blocked: f64,
}

pub struct Session {
    cfg: Arc<Config>,
    http: Arc<dyn Http>,
    /// Held while the settings' login changes: the check for a newer one and the change are one step.
    access: Mutex<Access>,
    /// One renewal at a time: Spotify changes the refresh token with it, so a second one with the
    /// old token would be refused.
    renewing: Mutex<()>,
}

impl Session {
    pub fn new(cfg: Arc<Config>, http: Arc<dyn Http>) -> Session {
        Session { cfg, http, access: Mutex::default(), renewing: Mutex::default() }
    }

    fn setting(&self, key: &str) -> String {
        self.cfg.get(key).and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
    }

    fn access(&self) -> MutexGuard<'_, Access> {
        self.access.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn connected(&self) -> bool {
        !self.setting("client_id").is_empty() && !self.setting("refresh_token").is_empty()
    }

    /// Did the user allow this?
    pub fn has(&self, scope: &str) -> bool {
        self.setting("scopes").contains(scope)
    }

    /// Seconds until requests are sent again.
    pub fn wait_left(&self) -> f64 {
        self.access().blocked - monotonic()
    }

    pub fn waiting(&self) -> bool {
        self.wait_left() > 0.0
    }

    /// Send a request; path begins after "/v1". Null: the reply was empty or no JSON.
    pub fn call(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value, WebError> {
        if self.waiting() {
            return Err(WebError::Waiting);
        }
        let mut headers = vec![("Authorization", format!("Bearer {}", self.token()?))];
        if body.is_some() {
            headers.push(("Content-Type", "application/json".into()));
        }
        let request = Request {
            method,
            headers,
            body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
            once: method == Method::Post,
            ..Request::get(format!("{API}{path}"))
        };
        match read(&*self.http, &request) {
            Ok(raw) => Ok(serde_json::from_slice(&raw).unwrap_or_default()),
            Err(e) => {
                if let NetError::Status { code: 429, retry_after, .. } = e {
                    let wait = retry_after.unwrap_or(10);
                    self.access().blocked = monotonic() + wait as f64;
                    log(&format!("Spotify rate limit, waiting {wait} s"));
                }
                Err(WebError::Net(e))
            }
        }
    }

    /// A valid access token, a new one if needed.
    fn token(&self) -> Result<String, WebError> {
        let _one = self.renewing.lock().unwrap_or_else(|e| e.into_inner());
        {
            let access = self.access();
            if let Some(token) = &access.token
                && monotonic() < access.expires - 30.0
            {
                return Ok(token.clone());
            }
        }
        if !self.connected() {
            return Err(WebError::NotConnected);
        }
        let sent = self.setting("refresh_token");
        let form = [("grant_type", "refresh_token"), ("refresh_token", &sent), ("client_id", &self.setting("client_id"))];
        let reply = self.ask_for_token(&form);
        let mut access = self.access();
        // a reconnect or disconnect meanwhile counts more than this answer
        let current = self.setting("refresh_token") == sent;
        let reply = match reply {
            Err(e) => {
                if current && matches!(e.code(), Some(400 | 401)) {
                    self.cfg.remove("refresh_token");
                    self.cfg.save();
                    log("Spotify refused the saved login");
                }
                return Err(e);
            }
            Ok(_) if !current => return Err(WebError::NotConnected),
            Ok(reply) => reply,
        };
        let token = reply["access_token"].as_str().ok_or(WebError::Reply)?.to_string();
        let mut changed = false;
        if let Some(new) = reply["refresh_token"].as_str().filter(|t| !t.is_empty()) {
            self.cfg.set("refresh_token", new.into());
            changed = true;
        }
        if let Some(scopes) = reply["scope"].as_str().filter(|s| *s != self.setting("scopes")) {
            self.cfg.set("scopes", scopes.into());
            log(&format!("Spotify scopes: {scopes}"));
            changed = true;
        }
        if changed {
            self.cfg.save();
        }
        access.token = Some(token.clone());
        access.expires = monotonic() + reply["expires_in"].as_f64().unwrap_or(3600.0);
        Ok(token)
    }

    pub(super) fn ask_for_token(&self, form: &[(&str, &str)]) -> Result<Value, WebError> {
        let request = Request {
            method: Method::Post,
            headers: vec![("Content-Type", "application/x-www-form-urlencoded".into())],
            body: query(form).into_bytes(),
            ..Request::get(TOKEN_URL.into())
        };
        let raw = read(&*self.http, &request).map_err(WebError::Net)?;
        serde_json::from_slice(&raw).ok().filter(Value::is_object).ok_or(WebError::Reply)
    }

    /// The access token was refused: get a new one with the next request.
    pub fn forget_access(&self) {
        self.access().token = None;
    }

    /// Save a finished login.
    pub(super) fn store_login(&self, client_id: &str, reply: &Value) -> Result<(), WebError> {
        let [access_token, refresh_token] = ["access_token", "refresh_token"].map(|k| reply[k].as_str());
        let (Some(access_token), Some(refresh_token)) = (access_token, refresh_token) else {
            return Err(WebError::Reply);
        };
        let mut access = self.access();
        self.cfg.set("client_id", client_id.into());
        self.cfg.set("refresh_token", refresh_token.into());
        self.cfg.set("scopes", reply["scope"].as_str().unwrap_or(SCOPES).into());
        self.cfg.save();
        *access = Access {
            token: Some(access_token.into()),
            expires: monotonic() + reply["expires_in"].as_f64().unwrap_or(3600.0),
            blocked: 0.0,
        };
        Ok(())
    }

    pub fn disconnect(&self) {
        let mut access = self.access();
        self.cfg.remove("refresh_token");
        self.cfg.remove("scopes");
        self.cfg.save();
        access.token = None;
    }
}
