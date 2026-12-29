use coverglow::net::{Http, Method, Net, NetError, Request, Traffic, query, read, traffic};
use flate2::{Compression, write::GzEncoder};
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// A server that gives these answers, one per connection; "" hangs up. Returns its address and the requests.
fn server(answers: Vec<Vec<u8>>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/x", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let requests = seen.clone();
    thread::spawn(move || {
        for answer in answers {
            let (mut c, _) = listener.accept().unwrap();
            let (mut got, mut buf) = (Vec::new(), [0; 4096]);
            loop {
                let n = c.read(&mut buf).unwrap();
                got.extend(&buf[..n]);
                let text = String::from_utf8_lossy(&got).into_owned();
                let body = text.split_once("\r\n\r\n").map(|(_, b)| b.len());
                let want = text.to_lowercase().split_once("content-length: ").map_or(0, |(_, r)| {
                    r.split("\r\n").next().unwrap().parse().unwrap()
                });
                if n == 0 || body.is_some_and(|b| b >= want) {
                    break;
                }
            }
            requests.lock().unwrap().push(String::from_utf8_lossy(&got).into_owned());
            let _ = c.write_all(&answer);
            let _ = c.shutdown(Shutdown::Both);
        }
    });
    (url, seen)
}

fn answer(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n", body.len()).into_bytes();
    out.extend(body);
    out
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut z = GzEncoder::new(Vec::new(), Compression::default());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}

#[test]
fn replies_are_asked_compressed_and_unpacked() {
    let plain = br#"{"a":1}"#.repeat(200);
    let (url, seen) = server(vec![answer("200 OK", "Content-Encoding: gzip\r\n", &gzip(&plain))]);
    let mut r = Request::get(url);
    r.headers.push(("User-Agent", "UA".into()));
    assert!(Net::new().send(&r).is_ok_and(|b| b == plain));
    let sent = seen.lock().unwrap()[0].to_lowercase();
    assert!(sent.contains("accept-encoding: gzip\r\n") && sent.contains("user-agent: ua\r\n"), "{sent}");
    assert_eq!(sent.matches("user-agent").count(), 1);
}

#[test]
fn uncompressed_replies_still_work() {
    let (url, _) = server(vec![answer("200 OK", "", b"plain")]);
    assert!(read(&Net::new(), &Request::get(url)).is_ok_and(|b| b == b"plain"));
    traffic().report(0.0);
    assert!(traffic().report(3600.0).is_some_and(|l| l.starts_with("internet, last hour: ")));
}

#[test]
fn downloads_are_counted() {
    let t = Traffic::default();
    t.report(0.0);
    t.add(1_000_000, 2_500_000);
    t.add(500_000, 1_500_000);
    assert_eq!(t.report(3599.0), None);
    assert_eq!(t.report(3600.0).unwrap(), "internet, last hour: 1.5 MB (4.0 MB unpacked), 2 requests");
    assert_eq!(t.report(7201.0).unwrap(), "internet, last hour: 0.0 MB (0.0 MB unpacked), 0 requests");
}

#[test]
fn a_dropped_connection_is_tried_again() {
    let (url, seen) = server(vec![vec![], answer("200 OK", "", b"ok")]);
    assert!(read(&Net::new(), &Request::get(url)).is_ok_and(|b| b == b"ok"));
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn a_post_is_not_sent_twice() {
    let (url, seen) = server(vec![vec![], answer("200 OK", "", b"ok")]);
    let r = Request { method: Method::Post, once: true, ..Request::get(url) };
    assert!(matches!(read(&Net::new(), &r), Err(NetError::Dropped { sent: true, .. })));
    assert_eq!(seen.lock().unwrap().len(), 1);
    // nobody there: it never left
    let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let e = Net::new().send(&Request::get(format!("http://{free}/")));
    assert!(matches!(e, Err(NetError::Dropped { sent: false, .. })), "{:?}", e.err());
}

#[test]
fn a_status_is_an_error_with_its_code() {
    let zipped = gzip(b"no");
    let (url, _) = server(vec![
        answer("429 Too Many", "Retry-After: 7\r\nContent-Encoding: gzip\r\n", &zipped),
        answer("503 Busy", "Content-Encoding: gzip\r\n", b"not gzip"),
        answer("403 Forbidden", "", b""),
    ]);
    let net = Net::new();
    let Err(e) = net.send(&Request::get(url.clone())) else { panic!() };
    assert!(matches!(&e, NetError::Status { code: 429, retry_after: Some(7), body } if body == b"no"));
    assert!(!e.is_transient());
    let Err(e) = net.send(&Request::get(url.clone())) else { panic!() };
    assert!(e.is_transient() && matches!(e, NetError::Status { code: 503, .. }));
    let Err(e) = net.send(&Request::get(url)) else { panic!() };
    assert!(!e.is_transient());
}

#[test]
fn bodies_and_methods_arrive() {
    let ok = || answer("204 No Content", "", b"");
    let (url, seen) = server(vec![ok(), ok(), ok()]);
    let net = Net::new();
    for (method, body) in [(Method::Put, "{}"), (Method::Put, ""), (Method::Delete, "")] {
        let r = Request { method, body: body.into(), ..Request::get(url.clone()) };
        assert!(net.send(&r).is_ok_and(|b| b.is_empty()));
    }
    let seen = seen.lock().unwrap();
    assert!(seen[0].starts_with("PUT /x") && seen[0].ends_with("\r\n\r\n{}"));
    assert!(seen[1].to_lowercase().contains("content-length: 0\r\n"), "{}", seen[1]);
    assert!(seen[2].starts_with("DELETE /x"));
}

#[test]
fn errors_show_no_secrets() {
    let e = NetError::Status { code: 400, retry_after: None, body: b"secret".to_vec() };
    assert_eq!((format!("{e}"), format!("{e:?}")), ("HTTP 400".into(), "HTTP 400".into()));
    // the address of a login reply holds the code: a library error must not show it
    let Err(e) = Net::new().send(&Request::get("no address?code=secret".into())) else { panic!() };
    assert!(!format!("{e:?}").contains("secret"), "{e:?}");
}

#[test]
fn query_matches_python() {
    let g: Value = serde_json::from_str(include_str!("golden/query.json")).unwrap();
    let v = g["value"].as_str().unwrap();
    assert_eq!(query(&[("q", v), ("b c", "1")]), g["out"].as_str().unwrap());
}

/// Windows' TLS and certificates; needs the internet: cargo test --test net -- --ignored
#[test]
#[ignore]
fn a_secure_page_answers() {
    assert!(read(&Net::new(), &Request::get("https://example.com/".into())).is_ok_and(|b| b.len() > 100));
}

#[test]
fn a_silent_connection_is_given_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut r = Request::get(format!("http://{}/x", listener.local_addr().unwrap()));
    r.timeout = Duration::from_secs(600);
    thread::spawn(move || {
        let mut c = listener.accept().unwrap().0;
        let _ = c.read(&mut [0; 4096]);
        let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n");
        for _ in 0..4 { // slow is fine
            thread::sleep(Duration::from_millis(150));
            let _ = c.write_all(b"some");
        }
        thread::sleep(Duration::from_secs(20));
    });
    let start = Instant::now();
    let e = Net::with_patience(Duration::from_millis(400)).send(&r).unwrap_err();
    let took = start.elapsed().as_secs_f64();
    assert!(e.is_transient() && (0.9..10.0).contains(&took), "{e} after {took}");
}
