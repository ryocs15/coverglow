#[path = "common/http.rs"]
mod http;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use coverglow::config::Config;
use coverglow::net::{Http, Net, Request, query};
use coverglow::web::{Login, REDIRECT_URI, SCOPES, Settings, Web};
use http::*;
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};

struct Test {
    dir: TempDir,
    http: Arc<FakeHttp>,
    web: Arc<Web>,
    port: u16,
}

fn test(answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Test {
    let dir = tempdir().unwrap();
    let cfg = Arc::new(Config::load(&dir.path().join("config.json")));
    let http = FakeHttp::new(answer);
    let web = Web::new(cfg, http.clone(), dir.path().join("cache"));
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    Test { dir, http, web, port }
}

impl Test {
    /// Start a login; returns the values in the address of the page that opens.
    fn start(&self, client: &str, patience: Duration) -> HashMap<String, String> {
        let (tx, rx) = mpsc::channel();
        self.web.start_login(client, Settings { port: self.port, patience }, move |url| tx.send(url.to_string()).unwrap());
        assert_eq!(self.web.login_state(), Some(Login::Waiting));
        let url = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (page, values) = url.split_once('?').unwrap();
        assert_eq!(page, "https://accounts.spotify.com/authorize");
        values.split('&').map(|p| p.split_once('=').unwrap()).map(|(k, v)| (k.into(), v.into())).collect()
    }

    fn visit(&self, path: &str) -> String {
        let page = Net::new().send(&Request::get(format!("http://127.0.0.1:{}{path}", self.port)));
        String::from_utf8(page.unwrap_or_else(|e| panic!("{e}"))).unwrap()
    }

    fn ends_with(&self, state: Login) {
        until("the end of the login", || self.web.login_state() != Some(Login::Waiting));
        assert_eq!(self.web.login_state(), Some(state));
    }
}

const LONG: Duration = Duration::from_secs(20);

#[test]
fn a_login_saves_the_token() {
    let t = test(|_| ok(json!({"access_token": "a", "refresh_token": "rt", "scope": "x y"})));
    let page = t.start(" client ", LONG);
    let fixed = [("client_id", "client"), ("response_type", "code"), ("redirect_uri", REDIRECT_URI), ("code_challenge_method", "S256"), ("scope", SCOPES)];
    for (key, value) in fixed {
        assert_eq!(format!("{key}={}", page[key]), query(&[(key, value)]));
    }
    // other visits don't end the wait, nor does somebody else's state
    for stray in ["/favicon.ico", "/callback", "/callback?code=evil&state=wrong", "/callback?error=x"] {
        assert!(t.visit(stray).contains("<h2>"));
        assert_eq!(t.web.login_state(), Some(Login::Waiting), "{stray}");
    }
    // nor a visitor who says nothing
    let silent = TcpStream::connect(("127.0.0.1", t.port)).unwrap();
    let good = t.visit(&format!("/callback?code=c%2Fd&state={}", page["state"]));
    assert_ne!(good, t_fail(&t));
    drop(silent);
    t.ends_with(Login::Done);

    let sent = t.http.seen.lock().unwrap()[0].2.clone();
    let (rest, verifier) = sent.rsplit_once("&code_verifier=").unwrap();
    assert_eq!(rest, format!("grant_type=authorization_code&code=c%2Fd&{}&client_id=client", query(&[("redirect_uri", REDIRECT_URI)])));
    assert_eq!((verifier.len(), page["code_challenge"].as_str()), (64, sha256(verifier).as_str()));
    let saved = Config::load(&t.dir.path().join("config.json"));
    let get = |k| saved.get(k).unwrap();
    assert_eq!([get("client_id"), get("refresh_token"), get("scopes")], ["client", "rt", "x y"]);
    assert!(t.web.session().connected());
}

/// The page for a visit that brings nothing, from a second login.
fn t_fail(_: &Test) -> String {
    let t = test(|_| dropped());
    t.start("c", LONG);
    t.visit("/callback")
}

/// Windows' own tool as the second opinion.
fn sha256(text: &str) -> String {
    let dir = tempdir().unwrap();
    let file = dir.path().join("x");
    std::fs::write(&file, text).unwrap();
    let out = std::process::Command::new("certutil").arg("-hashfile").arg(&file).arg("SHA256").output().unwrap();
    let hash = String::from_utf8_lossy(&out.stdout).lines().find_map(|l| hex::decode(l.trim()).ok().filter(|h| h.len() == 32));
    URL_SAFE_NO_PAD.encode(hash.unwrap())
}

#[test]
fn no_permission_says_so() {
    let t = test(|_| panic!("nothing to ask for"));
    let page = t.start("c", LONG);
    t.visit(&format!("/callback?error=access_denied&state={}", page["state"]));
    t.ends_with(Login::Denied);
    assert!(!t.web.session().connected());
}

#[test]
fn a_failed_exchange_says_so() {
    let t = test(|_| status(400));
    let page = t.start("c", LONG);
    t.visit(&format!("/callback?code=c&state={}", page["state"]));
    t.ends_with(Login::TokenFailed("HTTP 400".into()));
}

#[test]
fn a_taken_port_says_so() {
    let t = test(|_| dropped());
    let _other = TcpListener::bind(("127.0.0.1", t.port)).unwrap();
    t.web.start_login("c", Settings { port: t.port, patience: LONG }, |_| panic!("no page without a port"));
    t.ends_with(Login::PortTaken);
}

#[test]
fn waiting_ends_and_frees_the_port() {
    let t = test(|_| dropped());
    t.start("c", Duration::from_millis(100));
    t.ends_with(Login::Denied);
    TcpListener::bind(("127.0.0.1", t.port)).unwrap();
}

#[test]
fn second_connect_click_replaces_the_first_login() {
    let t = test(|_| ok(json!({"access_token": "a", "refresh_token": "rt"})));
    let first = t.start("first-client", LONG);
    let second = t.start("second-client", LONG); // gets the port
    assert_eq!(second["client_id"], "second-client");
    t.visit(&format!("/callback?code=c&state={}", first["state"]));
    assert_eq!(t.web.login_state(), Some(Login::Waiting));
    t.visit(&format!("/callback?code=c&state={}", second["state"]));
    t.ends_with(Login::Done);
}

#[test]
fn a_slow_or_endless_visitor_is_sent_away() {
    let t = test(|_| dropped());
    t.start("c", LONG);
    let mut visitor = TcpStream::connect(("127.0.0.1", t.port)).unwrap();
    let start = Instant::now();
    while visitor.write_all(&[b'x'; 5000]).is_ok() {
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let _ = visitor.read(&mut [0; 10]);
    assert_eq!(t.web.login_state(), Some(Login::Waiting));
}
