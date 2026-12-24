//! The switches for the walk-through of the apps (`fixture_walk.rs`) over plain HTTP. Every test starts its own servers on
//! this machine and ends them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    addr: String,
    _stdout: BufReader<ChildStdout>,
}

impl Server {
    fn start(args: &[&str], env: &[(&str, &str)]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["fixture-server", "--port", "0"])
            .args(args)
            .envs(env.iter().copied())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the fixture server");
        let mut out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        out.read_line(&mut line).expect("listening line");
        let addr = line.trim().strip_prefix("listening on http://");
        let addr = addr.expect("the address").to_owned();
        Self {
            child,
            addr,
            _stdout: out,
        }
    }

    fn ask(&self, method: &str, target: &str, headers: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(&self.addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(
            s,
            "{method} {target} HTTP/1.1\r\nHost: fixture\r\n{headers}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut raw = String::new();
        s.read_to_string(&mut raw).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").expect("header end");
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        (status, body.to_owned())
    }

    fn get(&self, target: &str) -> (u16, String) {
        self.ask("GET", target, "", "")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn an_account_may_not_convert() {
    const DENIED: &str = r#""EnableVideoPlaybackTranscoding":false"#;
    let on = [("SWIFTLY_FIXTURE_NO_CONVERT", "1")];
    for args in [&[][..], &["--admin"], &["--real-shapes"], &["--big"]] {
        let s = Server::start(args, &on);
        for path in ["/Users/u1", "/Users/Me"] {
            let (status, body) = s.get(path);
            assert!(
                status == 200 && body.contains(DENIED),
                "{args:?} {path} {body}"
            );
            assert_eq!(body.matches(r#""Policy""#).count(), 1, "{body}");
        }
    }
    let plain = Server::start(&["--admin"], &[]);
    assert!(!plain.get("/Users/u1").1.contains(DENIED));
}

/// Stands in for the sharing service: answers every request with its first line, as JSON.
fn echo_service() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let (mut length, mut signed) = (0, String::new());
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if let Some((_, v)) = h.split_once("X-Signature: ") {
                    signed = v.trim().to_owned();
                }
                if h.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let line = first.trim().rsplit_once(' ').unwrap().0;
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n[\"{line}\",\"{signed}\",{}]",
                String::from_utf8(body).unwrap()
            );
        }
    });
    port
}

#[test]
fn only_the_list_after_connecting_keeps_silent() {
    let port = echo_service().to_string();
    let s = Server::start(
        &[],
        &[
            ("SWIFTLY_FIXTURE_SHARE", &port),
            ("SWIFTLY_FIXTURE_SHARE_LIST_SECONDS", "2"),
        ],
    );
    let quick = |path: &str| {
        let from = Instant::now();
        let got = s.ask("POST", path, "X-Signature: own\r\n", "7");
        assert_eq!(got, (200, format!("[\"POST {path}\",\"own\",7]")));
        from.elapsed() < Duration::from_millis(1500)
    };
    assert!(quick("/devices"), "the list before");
    assert!(quick("/transfer/peek"));
    assert!(quick("/transfer/approve"), "connecting itself");
    assert!(!quick("/devices"), "the list after it");
    assert!(quick("/devices/remove"));
    // Everything else is still the media server.
    assert!(s.get("/System/Info/Public").1.contains("Fixture"));
}

#[test]
fn a_gate_lets_in_only_the_header() {
    let s = Server::start(&[], &[("SWIFTLY_FIXTURE_NEED_HEADER", "X-Test: abc")]);
    let asked = |headers: &str| s.ask("GET", "/System/Info/Public", headers, "").0;
    assert_eq!(asked(""), 403);
    assert_eq!(asked("X-Test: other\r\n"), 403);
    assert_eq!(asked("x-test: abc\r\n"), 200);
}

#[test]
fn the_test_shop_renews_a_key() {
    let ask = |s: &Server, id: &str| s.ask("POST", "/license", "", &format!("id={id}")).1;
    let id: String = b"walk-through-001"
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let s = Server::start(&[], &[("SWIFTLY_FIXTURE_KEY_SHOP", "1")]);
    let (status, old) = s.get("/fixture/key?days=0");
    assert!(status == 200 && old.starts_with("SS2-"), "{old}");
    let renewed = ask(&s, &id);
    assert!(renewed.starts_with(r#"{"state":"active","key":"SS2-"#) && !renewed.contains(&old));
    assert_eq!(ask(&s, "00"), r#"{"state":"unknown"}"#);
    let ended = Server::start(
        &[],
        &[
            ("SWIFTLY_FIXTURE_KEY_SHOP", "1"),
            ("SWIFTLY_FIXTURE_KEY_STATE", "ended"),
        ],
    );
    assert_eq!(ask(&ended, &id), r#"{"state":"ended"}"#);
    assert!(
        !Server::start(&[], &[])
            .get("/fixture/key")
            .1
            .contains("SS2-")
    );
}

#[test]
fn the_big_catalogue_grows_past_a_thousand_films() {
    let s = Server::start(&["--big"], &[("SWIFTLY_FIXTURE_BIG_MOVIES", "1200")]);
    let page = "/Users/u-demo/Items?IncludeItemTypes=Movie&Recursive=true&Limit=5&StartIndex=1190";
    let body = s.get(page).1;
    assert!(body.contains(r#""TotalRecordCount":1200"#), "{body}");
    assert!(s.get("/Users/u-demo/Items/bg-m1199").1.contains("bg-m1199"));
    let plain = Server::start(&["--big"], &[]);
    assert!(plain.get(page).1.contains(r#""TotalRecordCount":300"#));
}
