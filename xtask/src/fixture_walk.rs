//! Switches of the fixture server for the walk-through of the apps: situations a plain server never makes. Without its
//! variable none of them answers.
//!
//! - `SWIFTLY_FIXTURE_NO_CONVERT=1`: the account may not have video converted (`Policy.EnableVideoPlaybackTranscoding`
//!   false), so the player offers no quality.
//! - `SWIFTLY_FIXTURE_NEED_HEADER="X-Test: abc"`: everything is refused (403) that comes without this header, as behind a
//!   gate in front of the server.
//! - `SWIFTLY_FIXTURE_KEY_SHOP=1`: renews supporter keys (`fixture_shop.rs`).
//! - `SWIFTLY_FIXTURE_SHARE=8791`: the sharing service of this machine (`dev/teilen/start.sh 8791`) answers through this
//!   server: `/transfer/*`, `/devices*`, `/licence/*` and `/dev/*`. With `SWIFTLY_FIXTURE_SHARE_LIST_SECONDS=60` the list
//!   of devices keeps silent that long once a device was connected; the list before it answers at once.

use crate::fixture_server::Reply;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.trim().parse().ok()
}

fn on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

/// What a switch answers in place of the plain server.
/// `sent`: the header lines of the request.
pub(crate) fn answer(method: &str, target: &str, sent: &[String], body: &str) -> Option<Reply> {
    if let Ok(gate) = std::env::var("SWIFTLY_FIXTURE_NEED_HEADER")
        && !carries(sent, &gate)
    {
        return Some(Reply(403, "text/plain", b"header missing".to_vec()));
    }
    if let Some(reply) = crate::fixture_shop::answer(method, target, body) {
        return Some(reply);
    }
    let path = target.split('?').next().unwrap_or(target);
    let port = number("SWIFTLY_FIXTURE_SHARE").and_then(|p| u16::try_from(p).ok())?;
    is_sharing(path).then(|| {
        static CONNECTED: AtomicBool = AtomicBool::new(false);
        if path == "/devices" && CONNECTED.load(Ordering::SeqCst) {
            let wait = number("SWIFTLY_FIXTURE_SHARE_LIST_SECONDS").unwrap_or(0);
            std::thread::sleep(Duration::from_secs(wait));
        }
        let reply = forward(port, method, target, sent, body)
            .unwrap_or_else(|e| Reply(502, "text/plain", e.to_string().into_bytes()));
        if path == "/transfer/approve" && reply.0 == 200 {
            CONNECTED.store(true, Ordering::SeqCst);
        }
        reply
    })
}

/// Whether the wanted header (`Name: value`) is among the sent ones; the case of the name does not count.
fn carries(sent: &[String], wanted: &str) -> bool {
    let parts = |line: &str| {
        line.split_once(':')
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
    };
    let wanted = parts(wanted);
    wanted.is_some() && sent.iter().any(|line| parts(line) == wanted)
}

fn is_sharing(path: &str) -> bool {
    path == "/devices"
        || ["/devices/", "/transfer/", "/licence/", "/dev/"]
            .iter()
            .any(|p| path.starts_with(p))
}

/// Asks the service on this machine and hands its answer on.
fn forward(
    port: u16,
    method: &str,
    target: &str,
    sent: &[String],
    body: &str,
) -> std::io::Result<Reply> {
    // A device signs its questions in headers of its own.
    let headers: String = sent
        .iter()
        .filter(|h| {
            let name = h.split(':').next().unwrap_or("").to_ascii_lowercase();
            ![
                "host",
                "connection",
                "content-length",
                "expect",
                "accept-encoding",
            ]
            .contains(&name.as_str())
        })
        .map(|h| format!("{h}\r\n"))
        .collect();
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    write!(
        stream,
        "{method} {target} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    parse(&raw).ok_or_else(|| std::io::Error::other("the sharing service gave no answer"))
}

fn parse(raw: &[u8]) -> Option<Reply> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    let kind = if head.contains("application/json") {
        "application/json"
    } else {
        "text/html; charset=utf-8"
    };
    Some(Reply(status, kind, raw[split + 4..].to_vec()))
}

/// The account's own record (`GET Users/{id}`, `Users/Me`) without the right to convert; every other answer as it was.
pub(crate) fn with_rights(method: &str, path: &str, reply: Reply) -> Reply {
    if method != "GET" || !on("SWIFTLY_FIXTURE_NO_CONVERT") || !is_account(path) {
        return reply;
    }
    let known = String::from_utf8_lossy(&reply.2).into_owned();
    let text = if reply.0 == 200 {
        without_convert(&known)
    } else {
        // The plain server knows no such record.
        let id = path.rsplit('/').next().filter(|i| *i != "Me");
        without_convert(&format!(
            r#"{{"Id":"{}","Name":"demo","ServerId":"{}","HasPassword":true,"Configuration":{{}},"Policy":{{"IsAdministrator":false,"EnableContentDownloading":true}}}}"#,
            id.unwrap_or("u1"),
            crate::fixture_server::server_id()
        ))
    };
    Reply(200, "application/json", text.into_bytes())
}

fn is_account(path: &str) -> bool {
    let rest = path.strip_prefix("/Users/").unwrap_or("");
    !rest.is_empty() && !rest.contains('/') && rest != "Public"
}

fn without_convert(user: &str) -> String {
    const DENIED: &str = r#""EnableVideoPlaybackTranscoding":false"#;
    if let Some((head, rest)) = user.split_once(r#""Policy":{"#) {
        return format!(r#"{head}"Policy":{{{DENIED},{rest}"#);
    }
    let head = user.trim_end().strip_suffix('}').unwrap_or(user);
    format!(r#"{head},"Policy":{{{DENIED}}}}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_accounts_own_record_loses_the_right() {
        for (path, own) in [
            ("/Users/u1", true),
            ("/Users/Me", true),
            ("/Users/Public", false),
            ("/Users", false),
            ("/Users/u1/Views", false),
        ] {
            assert_eq!(is_account(path), own, "{path}");
        }
        assert_eq!(
            without_convert(r#"{"Id":"u1","Policy":{"IsAdministrator":true}}"#),
            r#"{"Id":"u1","Policy":{"EnableVideoPlaybackTranscoding":false,"IsAdministrator":true}}"#
        );
        assert_eq!(
            without_convert(r#"{"Id":"u1"}"#),
            r#"{"Id":"u1","Policy":{"EnableVideoPlaybackTranscoding":false}}"#
        );
    }

    #[test]
    fn an_answer_of_the_service_keeps_its_status_and_body() {
        let r = parse(b"HTTP/1.0 409 Conflict\r\nContent-Type: application/json\r\n\r\n{\"a\":1}")
            .unwrap();
        assert_eq!(
            (r.0, r.1, r.2.as_slice()),
            (409, "application/json", &b"{\"a\":1}"[..])
        );
        assert!(parse(b"").is_none());
    }
}
