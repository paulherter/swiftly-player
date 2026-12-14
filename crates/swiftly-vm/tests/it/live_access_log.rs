//! Every 401/403 of a Live TV request leaves one `[LiveTV]` line without query, key or long bodies.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::{Arc, Mutex};

use futures_executor::block_on;
use swiftly_net::{HttpRequest, HttpTransport, Method, MockTransport, Url};
use swiftly_vm::LiveAccessLog;


fn run(status: u16, body: &str) -> Vec<String> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&lines);
    let t = LiveAccessLog::new(
        Arc::new(MockTransport::new().route("LiveTv/Info", status, body)),
        Arc::new(move |l: &str| seen.lock().unwrap().push(l.to_owned())),
    );
    let url = Url::parse("https://tv.example.de/LiveTv/Info?ApiKey=SECRET123&userId=u1").unwrap();
    let _ = block_on(t.send(HttpRequest::new(Method::Get, url)));
    let out = lines.lock().unwrap().clone();
    out
}

#[test]
fn a_401_and_a_403_each_log_one_line_without_query_or_key() {
    for status in [401, 403] {
        let lines = run(status, "no entry");
        assert_eq!(lines.len(), 1, "{status}");
        assert_eq!(
            lines[0],
            format!("[LiveTV] GET /LiveTv/Info -> {status} · no entry")
        );
        assert!(!lines[0].contains("SECRET123"));
    }
}

#[test]
fn other_answers_log_nothing() {
    for status in [200, 404, 500] {
        assert!(run(status, "x").is_empty(), "{status}");
    }
}

#[test]
fn the_body_is_cut_at_200_bytes_and_credentials_are_blacked_out() {
    let long = format!("{} api_key=TOPSECRET {}", "a".repeat(150), "b".repeat(400));
    let lines = run(401, &long);
    assert!(!lines[0].contains("TOPSECRET"), "{}", lines[0]);
    let body = lines[0].split(" · ").nth(1).unwrap();
    assert!(body.len() <= 200 + 20, "{}", body.len());
}
