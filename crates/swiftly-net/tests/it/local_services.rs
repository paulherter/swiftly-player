//! Small real services for the tests: http and https on 127.0.0.1 only, a free port each, every request kept.
//! A service ends when its value is dropped. Shared with the tests of `swiftly-vm`.
#![allow(clippy::expect_used, clippy::unwrap_used)] // test helpers outside #[test] fns

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use rustls::crypto::aws_lc_rs;
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// One running service.
pub struct Service {
    /// The port it got.
    pub port: u16,
    /// The certificate of an https service (PEM); empty for http.
    #[allow(dead_code)] // not every crate that shares this file reads it
    pub certificate: String,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Service {
    /// A plain http service; `answer` gets the raw request and gives the raw answer.
    pub fn http(answer: impl Fn(&str) -> String + Send + 'static) -> Self {
        Self::start(None, answer)
    }

    /// The same behind TLS, with a self-signed certificate for 127.0.0.1 made now.
    pub fn https(answer: impl Fn(&str) -> String + Send + 'static) -> Self {
        let key = rcgen::KeyPair::generate().expect("key");
        let cert = rcgen::CertificateParams::new(vec!["127.0.0.1".to_owned()])
            .expect("names")
            .self_signed(&key)
            .expect("certificate");
        let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .expect("server config");
        let mut service = Self::start(Some(Arc::new(config)), answer);
        service.certificate = cert.pem();
        service
    }

    fn start(
        tls: Option<Arc<ServerConfig>>,
        answer: impl Fn(&str) -> String + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (log, ends) = (Arc::clone(&seen), Arc::clone(&stop));
        let thread = std::thread::spawn(move || {
            for socket in listener.incoming() {
                if ends.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(socket) = socket else { continue };
                let _ = socket.set_read_timeout(Some(Duration::from_secs(5)));
                match &tls {
                    None => serve(socket, &log, &answer),
                    Some(config) => {
                        let Ok(session) = ServerConnection::new(Arc::clone(config)) else {
                            continue;
                        };
                        serve(StreamOwned::new(session, socket), &log, &answer);
                    }
                }
            }
        });
        Self {
            port,
            certificate: String::new(),
            seen,
            stop,
            thread: Some(thread),
        }
    }

    /// Every request so far, raw (head and body).
    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("lock").clone()
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the accept call, so the thread sees the end.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(
    mut stream: impl Read + Write,
    log: &Mutex<Vec<String>>,
    answer: &impl Fn(&str) -> String,
) {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    while !complete(&raw) {
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => raw.extend_from_slice(&chunk[..n]),
            _ => break,
        }
    }
    if raw.is_empty() {
        return;
    }
    let raw = String::from_utf8_lossy(&raw).into_owned();
    log.lock().expect("lock").push(raw.clone());
    let _ = stream.write_all(answer(&raw).as_bytes());
    let _ = stream.flush();
}

/// The head is there and as much body as it announces.
fn complete(raw: &[u8]) -> bool {
    let text = String::from_utf8_lossy(raw).to_ascii_lowercase();
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return false;
    };
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    body.len() >= length
}

/// A raw answer with a JSON body; `headers` are whole lines, each ending in `\r\n`.
pub fn reply(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
