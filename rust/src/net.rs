//! The internet: requests, a second try after a dropped connection, and how much was downloaded.

use crate::update::APP_VERSION;
use flate2::read::GzDecoder;
use std::fmt;
use std::io::{ErrorKind, Read};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Error, Timeout, http};

/// Larger replies are refused; the largest real ones are covers.
const MAX_BODY: u64 = 20_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// No Debug on purpose: address, headers and body can hold the login.
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
    pub timeout: Duration,
    /// Must not arrive twice.
    pub once: bool,
}

impl Request {
    pub fn get(url: String) -> Request {
        Request { method: Method::Get, url, headers: Vec::new(), body: Vec::new(), timeout: Duration::from_secs(15), once: false }
    }
}

pub enum NetError {
    Status { code: u16, retry_after: Option<u64>, body: Vec<u8> },
    /// No connection, or it broke. sent: the request may have arrived.
    Dropped { sent: bool, why: String },
    Other(String),
}

impl NetError {
    /// A brief problem, worth another try?
    pub fn is_transient(&self) -> bool {
        match self {
            NetError::Status { code, .. } => matches!(code, 500 | 502 | 503 | 504),
            NetError::Dropped { .. } => true,
            NetError::Other(_) => false,
        }
    }
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            NetError::Status { code, .. } => write!(f, "HTTP {code}"),
            NetError::Dropped { why, .. } | NetError::Other(why) => f.write_str(why),
        }
    }
}

/// The same as Display: a reply's body can hold the login.
impl fmt::Debug for NetError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

pub trait Http: Send + Sync {
    /// One try; returns the unpacked body.
    fn send(&self, r: &Request) -> Result<Vec<u8>, NetError>;
}

/// Send a request; after a dropped connection once more, unless it might arrive twice.
pub fn read(http: &dyn Http, r: &Request) -> Result<Vec<u8>, NetError> {
    let first = http.send(r);
    let again = match &first {
        Err(NetError::Dropped { sent, .. }) => !(r.once && *sent),
        Err(e) => e.is_transient() && !r.once,
        Ok(_) => false,
    };
    if !again {
        return first;
    }
    sleep(Duration::from_millis(800));
    http.send(r)
}

/// The real internet.
pub struct Net(Agent);

impl Net {
    pub fn new() -> Net {
        Net::with_patience(Duration::from_secs(30))
    }

    /// silence: give up when nothing arrives for this long, however much time the request has.
    pub fn with_patience(silence: Duration) -> Net {
        // Windows' own TLS, certificates and proxy settings
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .user_agent(format!("Coverglow/{APP_VERSION}"))
            .accept_encoding("gzip")
            .timeout_per_read(Some(silence))
            .build();
        Net(agent.new_agent())
    }
}

impl Default for Net {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for Net {
    fn send(&self, r: &Request) -> Result<Vec<u8>, NetError> {
        let method = match r.method {
            Method::Get => http::Method::GET,
            Method::Post => http::Method::POST,
            Method::Put => http::Method::PUT,
            Method::Delete => http::Method::DELETE,
        };
        let has_body = matches!(r.method, Method::Post | Method::Put);
        let mut request = http::Request::builder().method(method).uri(&r.url);
        for (name, value) in &r.headers {
            request = request.header(*name, value);
        }
        let bad = |_| NetError::Other("not a valid request".into()); // no details: they hold the address
        let sent = if has_body {
            let request = request.body(&r.body[..]).map_err(bad)?;
            self.0.run(self.0.configure_request(request).timeout_global(Some(r.timeout)).build())
        } else {
            let request = request.body(()).map_err(bad)?;
            self.0.run(self.0.configure_request(request).timeout_global(Some(r.timeout)).build())
        };
        let mut reply = sent.map_err(explain)?;
        let header = |name: &str| reply.headers().get(name).and_then(|v| v.to_str().ok()).map(String::from);
        let packed = header("content-encoding").as_deref() == Some("gzip");
        let retry_after = header("retry-after").and_then(|v| v.parse().ok());
        let code = reply.status().as_u16();
        let raw = reply.body_mut().with_config().limit(MAX_BODY).read_to_vec();
        let failed = !(200..300).contains(&code);
        let raw = if failed { raw.unwrap_or_default() } else { raw.map_err(explain)? };
        let wire = raw.len();
        let body = if packed { unpack(&raw) } else { Ok(raw) };
        if failed {
            return Err(NetError::Status { code, retry_after, body: body.unwrap_or_default() });
        }
        let body = body?;
        TRAFFIC.add(wire, body.len());
        Ok(body)
    }
}

fn unpack(raw: &[u8]) -> Result<Vec<u8>, NetError> {
    let mut out = Vec::new();
    match GzDecoder::new(raw).take(MAX_BODY).read_to_end(&mut out) {
        Ok(_) => Ok(out),
        Err(e) => Err(NetError::Other(format!("broken gzip reply: {e}"))),
    }
}

fn explain(e: Error) -> NetError {
    let dropped = |sent, why: String| NetError::Dropped { sent, why };
    match e {
        Error::HostNotFound => dropped(false, "host not found".into()),
        Error::ConnectionFailed => dropped(false, "could not connect".into()),
        Error::Timeout(t @ (Timeout::Resolve | Timeout::Connect)) => dropped(false, format!("timeout: {t}")),
        Error::Timeout(t) => dropped(true, format!("timeout: {t}")),
        Error::BodyStalled => dropped(true, "the reply stopped".into()),
        Error::Io(e) => dropped(e.kind() != ErrorKind::ConnectionRefused, e.to_string()),
        Error::NativeTls(e) => dropped(true, format!("tls: {e}")),
        Error::ConnectProxyFailed(e) => dropped(false, format!("proxy: {e}")),
        // its text would show the address
        Error::BadUri(_) | Error::Http(_) => NetError::Other("not a valid request".into()),
        Error::Protocol(e) => dropped(true, format!("broken reply: {e}")),
        e => NetError::Other(e.to_string()),
    }
}

#[derive(Default)]
struct Counts {
    /// When it was last reported.
    since: Option<f64>,
    wire: usize,
    body: usize,
    requests: u32,
}

/// Downloaded since the last report: as sent, and unpacked.
#[derive(Default)]
pub struct Traffic(Mutex<Counts>);

static TRAFFIC: Traffic = Traffic(Mutex::new(Counts { since: None, wire: 0, body: 0, requests: 0 }));

pub fn traffic() -> &'static Traffic {
    &TRAFFIC
}

impl Traffic {
    pub fn add(&self, wire: usize, body: usize) {
        let mut c = self.0.lock().unwrap_or_else(|e| e.into_inner());
        c.wire += wire;
        c.body += body;
        c.requests += 1;
    }

    /// Once an hour: a log line about the time since the last one. The first call starts the clock.
    pub fn report(&self, now: f64) -> Option<String> {
        let mut c = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let since = *c.since.get_or_insert(now);
        if now - since < 3600.0 {
            return None;
        }
        let mb = |bytes: usize| bytes as f64 / 1e6;
        let line = format!(
            "internet, last hour: {:.1} MB ({:.1} MB unpacked), {} requests",
            mb(c.wire),
            mb(c.body),
            c.requests
        );
        *c = Counts { since: Some(now), ..Counts::default() };
        Some(line)
    }
}

/// "a=1&b=2", percent-encoded, a space as "+" (Python's urlencode).
pub fn query(pairs: &[(&str, &str)]) -> String {
    let pairs: Vec<_> = pairs.iter().map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v))).collect();
    pairs.join("&")
}

fn quote_plus(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
