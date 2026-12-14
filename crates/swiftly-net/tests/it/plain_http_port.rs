//! u7-2d: an https attempt against a port that only speaks plain http is "no TLS listener", never
//! a certificate problem. The sign-in then leads to the InsecureServer question (public host) or the
//! local-network http try, the same as a refused connection.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_net::{
    ErrorKind, HttpRequest, HttpTransport, Method, ReqwestTransport, SchemeFallback, Url,
    scheme_fallback,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// How the plain-http server reacts to the TLS ClientHello it cannot read.
#[derive(Clone, Copy)]
enum Reaction {
    /// Python `http.server` / nginx style: "400 Bad Request", then close.
    Answer400,
    /// A 200 answer to whatever came (the garbage is read as a request line).
    Answer200,
    /// Answer and keep the socket open.
    Answer400KeepOpen,
    /// Close without a byte.
    CloseSilently,
}

async fn plain_http_server(reaction: Reaction) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let _ = socket.read(&mut buf).await;
                match reaction {
                    Reaction::Answer400 => {
                        let _ = socket
                            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                        let _ = socket.shutdown().await;
                    }
                    Reaction::Answer200 => {
                        let _ = socket
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                            .await;
                        let _ = socket.shutdown().await;
                    }
                    Reaction::Answer400KeepOpen => {
                        let _ = socket
                            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                            .await;
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                    Reaction::CloseSilently => {
                        let _ = socket.shutdown().await;
                    }
                }
            });
        }
    });
    port
}

async fn https_attempt(reaction: Reaction) -> ErrorKind {
    let port = plain_http_server(reaction).await;
    let transport = ReqwestTransport::new().expect("transport");
    let url = Url::parse(&format!("https://127.0.0.1:{port}/System/Info/Public")).expect("url");
    transport
        .send(HttpRequest::new(Method::Get, url))
        .await
        .expect_err("a plain http port cannot answer https")
}

#[tokio::test]
async fn a_plain_http_port_is_no_tls_listener_not_a_certificate_problem() {
    for (name, reaction) in [
        ("400 then close", Reaction::Answer400),
        ("200 then close", Reaction::Answer200),
        ("400, socket kept open", Reaction::Answer400KeepOpen),
        ("closed without a byte", Reaction::CloseSilently),
    ] {
        let error = https_attempt(reaction).await;
        assert!(
            !matches!(error, ErrorKind::Certificate(_)),
            "{name}: a peer that is not speaking TLS is not a certificate problem: {error:?}"
        );
        assert!(
            error.fallback_pays_off(),
            "{name}: must lead to the http question like a refused port: {error:?}"
        );
        assert_eq!(
            scheme_fallback(&error, "203.0.113.9", None),
            SchemeFallback::AskInsecure,
            "{name}: public host asks, never auto-http"
        );
    }
}
