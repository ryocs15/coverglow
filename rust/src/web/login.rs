//! Logging in to Spotify (OAuth with PKCE): its page opens in the browser and sends the browser
//! back to a small server here, with a code that is exchanged for the login.

use super::{SCOPES, Web};
use crate::lang::t;
use crate::log::log;
use crate::net::query;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Security::Cryptography::{
    BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, BCryptHash,
};

/// Registered with the user's Spotify app.
pub const REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
const AUTHORIZE: &str = "https://accounts.spotify.com/authorize";

#[derive(Clone, Debug, PartialEq)]
pub enum Login {
    /// The user has to say yes in the browser.
    Waiting,
    Done,
    PortTaken,
    /// Said no, or never answered.
    Denied,
    TokenFailed(String),
}

#[derive(Clone, Copy)]
pub struct Settings {
    pub port: u16,
    /// How long to wait for the user.
    pub patience: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { port: 8888, patience: Duration::from_secs(300) }
    }
}

#[derive(Default)]
pub(super) struct Logins {
    now: Mutex<Progress>,
    /// One at a time: they share the port.
    turn: Mutex<()>,
}

#[derive(Default)]
struct Progress {
    /// Number of the newest login; older ones give up.
    newest: u64,
    state: Option<Login>,
}

impl Logins {
    fn now(&self) -> MutexGuard<'_, Progress> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// None if Windows has no random numbers.
fn random<const N: usize>() -> Option<String> {
    let mut bytes = [0; N];
    // SAFETY: fills the given buffer.
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then(|| URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> Option<String> {
    let mut hash = [0; 32];
    // SAFETY: reads and fills the given buffers; 32 bytes is SHA-256's size.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, verifier.as_bytes(), &mut hash) }.is_ok().then(|| URL_SAFE_NO_PAD.encode(hash))
}

impl Web {
    /// Start a login; `open` shows its page in the browser. A login still waiting ends.
    pub fn start_login(self: &Arc<Self>, client_id: &str, settings: Settings, open: impl FnOnce(&str) + Send + 'static) {
        let n = {
            let mut now = self.logins.now();
            now.newest += 1;
            now.state = Some(Login::Waiting);
            now.newest
        };
        self.changed();
        let (web, client_id) = (self.clone(), client_id.trim().to_string());
        thread::spawn(move || {
            let _turn = web.logins.turn.lock().unwrap_or_else(|e| e.into_inner());
            let Some(result) = web.login(&client_id, n, settings, open) else { return };
            if let Login::TokenFailed(why) = &result {
                log(&format!("could not log in to Spotify: {why}"));
            }
            let mut now = web.logins.now();
            if now.newest == n {
                now.state = Some(result);
                drop(now);
                web.changed();
            }
        });
    }

    /// How the newest login goes; None if there was none.
    pub fn login_state(&self) -> Option<Login> {
        self.logins.now().state.clone()
    }

    /// None: a newer login has begun.
    fn login(&self, client_id: &str, n: u64, settings: Settings, open: impl FnOnce(&str)) -> Option<Login> {
        let newest = || self.logins.now().newest == n;
        if !newest() {
            return None;
        }
        let (Some(verifier), Some(state)) = (random::<48>(), random::<12>()) else {
            return Some(Login::TokenFailed("no random numbers".into()));
        };
        let Some(challenge) = challenge(&verifier) else { return Some(Login::TokenFailed("no SHA-256".into())) };
        let Ok(server) = TcpListener::bind(("127.0.0.1", settings.port)) else { return Some(Login::PortTaken) };
        if server.set_nonblocking(true).is_err() {
            return Some(Login::PortTaken);
        }
        let address = query(&[
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", REDIRECT_URI),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
            ("state", &state),
            ("scope", SCOPES),
        ]);
        open(&format!("{AUTHORIZE}?{address}"));
        let end = Instant::now() + settings.patience;
        // only a visit with our state counts: another web page can't end or fake the login
        let code = loop {
            if !newest() {
                return None;
            }
            if Instant::now() >= end {
                break None;
            }
            match server.accept() {
                Ok((visitor, _)) => {
                    if let Some(code) = answer(visitor, &state) {
                        break code;
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(50)),
                Err(_) => thread::sleep(Duration::from_millis(50)), // the visitor left
            }
        };
        drop(server);
        let Some(code) = code else { return Some(Login::Denied) };
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", client_id),
            ("code_verifier", &verifier),
        ];
        let reply = self.session.ask_for_token(&form);
        if !newest() {
            return None;
        }
        if let Err(e) = reply.and_then(|r| self.session.store_login(client_id, &r)) {
            return Some(Login::TokenFailed(e.to_string()));
        }
        self.forget(); // it may be another account
        self.refresh_now();
        Some(Login::Done)
    }
}

/// Answer one visit. Some if it carries our state: the code, or None if the user said no.
fn answer(mut visitor: TcpStream, state: &str) -> Option<Option<String>> {
    let line = first_line(&mut visitor)?;
    let path = line.strip_prefix("GET ")?.split(' ').next()?;
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let value = |key: &str| {
        let (_, v) = query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == key)?;
        Some(unquote(v)).filter(|v| !v.is_empty())
    };
    let ours = path == "/callback" && value("state").as_deref() == Some(state);
    let code = value("code").filter(|_| ours);
    let text = t(if code.is_some() { "auth_page_ok" } else { "auth_page_fail" }, &[]);
    let page = format!(
        "<html><meta charset='utf-8'><body style='font-family:Segoe UI;background:#111;color:#eee;display:grid;\
         place-items:center;height:100vh;margin:0'><h2>{text}</h2></body></html>"
    );
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close";
    let _ = write!(visitor, "{head}\r\nContent-Length: {}\r\n\r\n{page}", page.len());
    ours.then_some(code)
}

/// The first line of a request; None if it doesn't come within a second (browsers also open
/// connections they don't use) or is too long.
fn first_line(visitor: &mut TcpStream) -> Option<String> {
    let end = Instant::now() + Duration::from_secs(1);
    visitor.set_nonblocking(false).ok()?;
    visitor.set_write_timeout(Some(Duration::from_secs(1))).ok()?;
    let (mut got, mut buf) = (Vec::new(), [0; 2048]);
    // the whole head: closing with unread bytes would cut our answer off
    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        visitor.set_read_timeout(Some(left)).ok()?;
        let n = visitor.read(&mut buf).ok().filter(|n| *n > 0)?;
        got.extend(&buf[..n]);
        if got.len() > 64_000 {
            return None;
        }
    }
    String::from_utf8_lossy(&got).lines().next().map(String::from)
}

fn unquote(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 2;
            }
            (b'+', ..) => out.push(b' '),
            (b, ..) => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
