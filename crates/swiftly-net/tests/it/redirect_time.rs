//! One time limit for a request and everything it is led on to. Real local services (127.0.0.1) and the default transport.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::{Duration, Instant};

use swiftly_net::{
    ErrorKind, HttpRequest, HttpTransport, Method, ReqwestTransport, TransportConfig, Url,
    url_error,
};

use crate::local_services::{Service, reply};

// Two answers fit into the limit, three do not. The room between them is what a busy machine may lose on the way.
const STEP: Duration = Duration::from_millis(1200);
const LIMIT: Duration = Duration::from_millis(3000);

/// Leads on `steps` times and takes [`STEP`] for every answer.
fn slow(steps: usize) -> Service {
    Service::http(move |request| {
        std::thread::sleep(STEP);
        let at: usize = request
            .split(['/', ' '])
            .nth(2)
            .and_then(|n| n.parse().ok())
            .unwrap_or_default();
        if at < steps {
            reply("302 Found", &format!("Location: /{}\r\n", at + 1), "")
        } else {
            reply("200 OK", "", "{}")
        }
    })
}

/// Status or error of `/0`, how long it took and how many addresses were asked. `own`: the limit is the request's.
async fn asked(steps: usize, own: bool, stream: bool) -> (Result<u16, ErrorKind>, Duration, usize) {
    let service = slow(steps);
    let t = ReqwestTransport::with_config(TransportConfig {
        resource_timeout: if own { Duration::from_secs(20) } else { LIMIT },
        ..TransportConfig::default()
    })
    .expect("transport");
    let url = format!("http://127.0.0.1:{}/0", service.port);
    let mut r = HttpRequest::new(Method::Get, Url::parse(&url).expect("url"));
    r.timeout = own.then_some(LIMIT);
    let started = Instant::now();
    let answer = if stream {
        t.send_stream(r).await.map(|a| a.status)
    } else {
        t.send(r).await.map(|a| a.status)
    };
    (answer, started.elapsed(), service.seen().len())
}

#[tokio::test]
async fn the_limit_counts_for_the_whole_way() {
    for (own, stream) in [(false, false), (true, false), (true, true)] {
        let (answer, took, asked) = asked(8, own, stream).await;
        let timed_out = ErrorKind::Network {
            code: url_error::TIMED_OUT,
        };
        assert_eq!(answer, Err(timed_out), "{own} {stream}");
        assert!(took < LIMIT + STEP, "{own} {stream}: {took:?}");
        assert!((2..=3).contains(&asked), "{own} {stream}: {asked}");
    }
}

#[tokio::test]
async fn a_way_within_the_limit_arrives() {
    for (own, stream) in [(false, false), (true, false), (true, true)] {
        let (answer, _, asked) = asked(1, own, stream).await;
        assert_eq!((answer, asked), (Ok(200), 2), "{own} {stream}");
    }
}
