//! The desktop WebSocket of the control channel (`/socket`): one blocking link over tungstenite (MIT), polled in
//! short slices by the thread that owns it, so the same thread can also send and stop. The rules of the channel
//! (keep-alive, silence, reconnect) live in `swiftly_sync::RemoteControl` and in [`crate::together`]; this file only
//! moves text. On mobile shells (no tungstenite there) `connect` always fails and the channel stays quiet.

use swiftly_sync::LinkError;

/// How long one read waits before the owner may do something else.
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
const SLICE_MS: u64 = 100;

#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "tvos")))]
mod real {
    use super::{LinkError, SLICE_MS};
    use std::io::ErrorKind as IoKind;
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use swiftly_jellyfin::{OwnHeader, OwnHeaders};
    use swiftly_net::{TlsOptions, Url, same_server};
    use swiftly_sync::{LinkPulse, PulseStep};
    use tungstenite::client::IntoClientRequest;
    use tungstenite::http::{HeaderName, HeaderValue};
    use tungstenite::stream::MaybeTlsStream;
    use tungstenite::{Connector, Error, Message, WebSocket};

    use rustls::client::WebPkiServerVerifier;
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::crypto::{WebPkiSupportedAlgorithms, aws_lc_rs};
    use rustls::{DigitallySignedStruct, RootCertStore, SignatureScheme};
    use rustls_pki_types::pem::PemObject;
    use rustls_pki_types::{CertificateDer, ServerName, UnixTime};

    /// The checks the app's options switch off: every host (the legacy switch) or the hosts the user accepted; all
    /// other hosts go through the normal verifier.
    #[derive(Debug)]
    struct Lenient {
        inner: Arc<WebPkiServerVerifier>,
        algs: WebPkiSupportedAlgorithms,
        all: bool,
        hosts: Vec<String>,
    }

    impl Lenient {
        fn skips(&self, name: &ServerName<'_>) -> bool {
            self.all
                || matches!(name, ServerName::DnsName(d)
                    if self.hosts.iter().any(|h| h.eq_ignore_ascii_case(d.as_ref())))
                || matches!(name, ServerName::IpAddress(ip)
                    if self.hosts.iter().any(|h| *h == std::net::IpAddr::from(*ip).to_string()))
        }
    }

    impl ServerCertVerifier for Lenient {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            intermediates: &[CertificateDer<'_>],
            name: &ServerName<'_>,
            ocsp: &[u8],
            now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            if self.skips(name) {
                return Ok(ServerCertVerified::assertion());
            }
            self.inner
                .verify_server_cert(end_entity, intermediates, name, ocsp, now)
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs).or_else(|e| {
                if self.all || !self.hosts.is_empty() {
                    Ok(HandshakeSignatureValid::assertion())
                } else {
                    Err(e)
                }
            })
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs).or_else(|e| {
                if self.all || !self.hosts.is_empty() {
                    Ok(HandshakeSignatureValid::assertion())
                } else {
                    Err(e)
                }
            })
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.algs.supported_schemes()
        }
    }

    /// The TLS setup of the socket: the platform roots plus the authorities the user added, and the leniency the user
    /// switched on (`tls.ca`, `tls.acceptSelfSigned`, the accepted hosts) - the same cases `ReqwestTransport` honours.
    fn config(tls: &TlsOptions) -> Result<rustls::ClientConfig, LinkError> {
        let other = |e: &dyn std::fmt::Display| LinkError::Other(e.to_string());
        let mut roots = RootCertStore::empty();
        for cert in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(cert);
        }
        for bytes in &tls.extra_roots {
            // One broken certificate costs only itself, as in `ReqwestTransport`.
            let pem: Vec<CertificateDer<'static>> = swiftly_net::pem_certificates(bytes)
                .into_iter()
                .filter_map(|one| CertificateDer::from_pem_slice(one).ok())
                .collect();
            if pem.is_empty() {
                let _ = roots.add(CertificateDer::from(bytes.clone()));
            }
            for cert in pem {
                let _ = roots.add(cert);
            }
        }
        let provider = Arc::new(aws_lc_rs::default_provider());
        let algs = provider.signature_verification_algorithms;
        let builder = rustls::ClientConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .map_err(|e| other(&e))?;
        if tls.accept_invalid_certs || !tls.accept_invalid_hosts.is_empty() {
            let inner = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .map_err(|e| other(&e))?;
            let verifier = Lenient {
                inner,
                algs,
                all: tls.accept_invalid_certs,
                hosts: tls
                    .accept_invalid_hosts
                    .iter()
                    .map(|h| h.to_lowercase())
                    .collect(),
            };
            return Ok(builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(verifier))
                .with_no_client_auth());
        }
        Ok(builder.with_root_certificates(roots).with_no_client_auth())
    }

    /// A write that cannot finish within this long ends the link: on a vanished peer (sleep, a Wi-Fi switch) the
    /// kernel buffer fills and a blocking write would hang for good.
    const WRITE_LIMIT: Duration = Duration::from_secs(10);

    /// An open socket.
    pub struct Link {
        socket: WebSocket<MaybeTlsStream<TcpStream>>,
        /// The sign-of-life rule: a Ping after a quiet quarter minute, dead without any answer ten seconds later.
        pulse: LinkPulse,
    }

    fn failure(e: &Error) -> LinkError {
        match e {
            Error::Http(r) => LinkError::SetupFailed {
                code: i32::from(r.status().as_u16()),
            },
            other => LinkError::Other(other.to_string()),
        }
    }

    /// `url` with `ws` in the place of `http`, or the other way round.
    fn with_scheme(mut url: Url, plain: &str, secure: &str) -> Option<Url> {
        let scheme = match url.scheme() {
            "ws" | "http" => plain,
            "wss" | "https" => secure,
            _ => return None,
        };
        url.set_scheme(scheme).ok()?;
        Some(url)
    }

    /// Where a redirect from `at` leads, when that is the own server.
    fn own_server(at: &Url, location: &str, tls: &TlsOptions) -> Option<Url> {
        let from = with_scheme(at.clone(), "http", "https")?;
        let to = with_scheme(from.join(location).ok()?, "http", "https")?;
        // As `ReqwestTransport::certificate_counts`.
        let vouched = !tls.accept_invalid_certs
            || to.host_str().is_some_and(|host| {
                tls.accept_invalid_hosts
                    .iter()
                    .any(|accepted| accepted.eq_ignore_ascii_case(host))
            });
        same_server(&from, &to, vouched).then(|| with_scheme(to, "ws", "wss"))?
    }

    /// One handshake with one address, on a connection of its own. A redirect fails, with its `Location` beside the failure.
    fn open(
        url: &str,
        own: &[OwnHeader],
        tls: &TlsOptions,
    ) -> Result<WebSocket<MaybeTlsStream<TcpStream>>, (LinkError, Option<String>)> {
        let mut request = url.into_client_request().map_err(|e| (failure(&e), None))?;
        for own in own {
            if let (Ok(name), Ok(mut value)) = (
                HeaderName::from_bytes(own.name.as_bytes()),
                HeaderValue::from_bytes(own.value.as_bytes()),
            ) {
                value.set_sensitive(true);
                request.headers_mut().insert(name, value);
            }
        }
        let secure = request.uri().scheme_str() == Some("wss");
        let host = request
            .uri()
            .host()
            .ok_or_else(|| (LinkError::Other("no host".into()), None))?
            .to_owned();
        let port = request
            .uri()
            .port_u16()
            .unwrap_or(if secure { 443 } else { 80 });
        let tcp = TcpStream::connect((host.as_str(), port))
            .map_err(|e| (LinkError::Other(e.to_string()), None))?;
        let connector = if secure {
            Connector::Rustls(Arc::new(config(tls).map_err(|e| (e, None))?))
        } else {
            Connector::Plain
        };
        match tungstenite::client_tls_with_config(request, tcp, None, Some(connector)) {
            Ok((socket, _)) => Ok(socket),
            Err(tungstenite::HandshakeError::Failure(e)) => {
                let location = match &e {
                    Error::Http(r)
                        if matches!(r.status().as_u16(), 301 | 302 | 303 | 307 | 308) =>
                    {
                        r.headers()
                            .get("Location")
                            .and_then(|to| to.to_str().ok())
                            .map(str::to_owned)
                    }
                    _ => None,
                };
                Err((failure(&e), location))
            }
            Err(tungstenite::HandshakeError::Interrupted(_)) => {
                Err((LinkError::Other("handshake interrupted".into()), None))
            }
        }
    }

    impl Link {
        /// Opens `url` (`ws://` or `wss://`); `wss` honours the app's certificate options.
        ///
        /// # Errors
        /// Why the upgrade did not work.
        pub fn connect(url: &str, tls: &TlsOptions) -> Result<Link, LinkError> {
            Self::connect_with(
                url,
                tls,
                Duration::from_secs_f64(swiftly_sync::PING_AFTER),
                Duration::from_secs_f64(swiftly_sync::PONG_WITHIN),
            )
        }

        /// [`Link::connect`] with other sign-of-life limits (tests).
        ///
        /// # Errors
        /// Why the upgrade did not work.
        pub fn connect_with(
            url: &str,
            tls: &TlsOptions,
            ping_after: Duration,
            pong_within: Duration,
        ) -> Result<Link, LinkError> {
            // The server's own headers and the sign-in in the address go to the own server only (`swiftly_net::same_server`):
            // a redirect to any other one ends the attempt.
            let other = |e: &dyn std::fmt::Display| LinkError::Other(e.to_string());
            let mut at = Url::parse(url).map_err(|e| other(&e))?;
            let own = OwnHeaders::cleaned(&OwnHeaders::of(&at));
            let mut redirects = 0;
            let socket = loop {
                match open(at.as_str(), &own, tls) {
                    Ok(socket) => break socket,
                    Err((failed, location)) => {
                        redirects += 1;
                        let next = location.and_then(|to| own_server(&at, &to, tls));
                        match next.filter(|_| redirects <= swiftly_net::MAX_REDIRECTS) {
                            Some(next) => at = next,
                            None => return Err(failed),
                        }
                    }
                }
            };
            let tcp = match socket.get_ref() {
                MaybeTlsStream::Plain(s) => Some(s),
                MaybeTlsStream::Rustls(s) => Some(s.get_ref()),
                _ => None,
            };
            if let Some(tcp) = tcp {
                let _ = tcp.set_read_timeout(Some(Duration::from_millis(SLICE_MS)));
                let _ = tcp.set_write_timeout(Some(WRITE_LIMIT));
            }
            Ok(Link {
                socket,
                pulse: LinkPulse::with_limits(ping_after, pong_within, Instant::now()),
            })
        }

        /// The next text message, `Ok(None)` after one slice without news or for a frame to skip.
        ///
        /// # Errors
        /// The link ended, or the peer did not answer a Ping in time.
        pub fn read(&mut self) -> Result<Option<String>, LinkError> {
            let got = match self.socket.read() {
                Ok(Message::Text(t)) => {
                    self.pulse.heard(Instant::now());
                    Some(t.as_str().to_owned())
                }
                Ok(Message::Close(_)) => return Err(LinkError::Other("closed".into())),
                // Pong (our Ping answered), Ping, binary: the peer is there.
                Ok(_) => {
                    self.pulse.heard(Instant::now());
                    None
                }
                Err(Error::Io(e)) if matches!(e.kind(), IoKind::WouldBlock | IoKind::TimedOut) => {
                    None
                }
                Err(e) => return Err(failure(&e)),
            };
            match self.pulse.step(Instant::now()) {
                PulseStep::Wait => {}
                PulseStep::SendPing => self
                    .socket
                    .send(Message::Ping(Vec::new().into()))
                    .map_err(|e| failure(&e))?,
                PulseStep::Dead => return Err(LinkError::Other("no answer to ping".into())),
            }
            Ok(got)
        }

        /// Sends a text message.
        ///
        /// # Errors
        /// The link ended.
        pub fn send(&mut self, text: &str) -> Result<(), LinkError> {
            self.socket
                .send(Message::text(text))
                .map_err(|e| failure(&e))
        }

        /// Closes politely.
        pub fn close(&mut self) {
            let _ = self.socket.close(None);
            let _ = self.socket.flush();
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_os = "tvos"))]
mod real {
    use super::LinkError;

    /// No socket on this shell.
    pub struct Link;

    impl Link {
        /// Always fails: the shell has no socket here.
        ///
        /// # Errors
        /// Always.
        pub fn connect(_url: &str, _tls: &swiftly_net::TlsOptions) -> Result<Link, LinkError> {
            Err(LinkError::NotSupported)
        }
        /// Never reached.
        ///
        /// # Errors
        /// Always.
        pub fn read(&mut self) -> Result<Option<String>, LinkError> {
            Err(LinkError::NotSupported)
        }
        /// Never reached.
        ///
        /// # Errors
        /// Always.
        pub fn send(&mut self, _text: &str) -> Result<(), LinkError> {
            Err(LinkError::NotSupported)
        }
        /// Nothing to close.
        pub fn close(&mut self) {}
    }
}

pub use real::Link;

#[cfg(all(
    test,
    not(any(target_os = "android", target_os = "ios", target_os = "tvos"))
))]
// The configured `allow-unwrap-in-tests` knows only a plain `#[cfg(test)]`, not this `all(test, ...)`.
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::Link;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};
    use swiftly_jellyfin::{OwnHeader, OwnHeaders};
    use swiftly_net::{TlsOptions, Url};
    use swiftly_sync::LinkError;
    use tungstenite::Message;
    use tungstenite::handshake::server::{Request, Response};

    /// A server that finishes the handshake and then never reads or answers: a peer that vanished after sleep or a
    /// Wi-Fi switch (the TCP connection stays open, nothing comes back).
    fn half_open() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut keep = Vec::new();
            while let Ok((stream, _)) = listener.accept() {
                if let Ok(ws) = tungstenite::accept(stream) {
                    keep.push(ws);
                }
            }
        });
        format!("ws://127.0.0.1:{port}/socket")
    }

    fn echo() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                std::thread::spawn(move || {
                    let Ok(mut ws) = tungstenite::accept(stream) else {
                        return;
                    };
                    while let Ok(m) = ws.read() {
                        if let Message::Text(t) = m {
                            let _ = ws.send(Message::text(format!("echo:{}", t.as_str())));
                        }
                    }
                });
            }
        });
        format!("ws://127.0.0.1:{port}/socket")
    }

    /// A server that answers every request with a redirect to `to`; its port and the request heads it got.
    fn sends_on(to: &str) -> (u16, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tell, heads) = mpsc::channel();
        let answer = format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                let _ = tell.send(String::from_utf8_lossy(&head).into_owned());
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        (port, heads)
    }

    /// The handshake carries the own headers of its server, a value with commas whole, and a redirect to another
    /// server is not followed.
    #[test]
    fn the_handshake_carries_the_own_headers_to_the_own_server_only() {
        let (other, other_heads) = sends_on("/");
        let (port, heads) = sends_on(&format!("ws://localhost:{other}/socket"));
        let base = Url::parse(&format!("http://127.0.0.1:{port}")).unwrap();
        OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up, with,commas")], &base);
        let url = format!("ws://127.0.0.1:{port}/socket");
        let refused = Link::connect(&url, &TlsOptions::default()).err();
        assert_eq!(refused, Some(LinkError::SetupFailed { code: 302 }));
        let head = heads.try_recv().unwrap().to_lowercase();
        assert!(head.contains("x-gate: made-up, with,commas\r\n"));
        assert!(
            other_heads.try_recv().is_err(),
            "the redirect is not followed"
        );

        // Without own headers the handshake stays as it was.
        OwnHeaders::set_down(&[], &base);
        assert!(Link::connect(&url, &TlsOptions::default()).is_err());
        assert!(!heads.try_recv().unwrap().to_lowercase().contains("x-gate"));
    }

    /// The servers of a move to https: every plain request is sent on to `goal` (`None`: https on the same port), over TLS
    /// there is an echo. Gives the port and the heads of the handshakes, each with whether it came over TLS.
    fn moves(
        config: &Arc<rustls::ServerConfig>,
        goal: Option<String>,
    ) -> (u16, mpsc::Receiver<(bool, String)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let goal = goal.unwrap_or_else(|| format!("https://127.0.0.1:{port}"));
        let (config, (tell, heads)) = (Arc::clone(config), mpsc::channel());
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let mut first = [0u8; 1];
                if stream.peek(&mut first).is_ok_and(|n| n == 1) && first[0] == 0x16 {
                    let session = rustls::ServerConnection::new(Arc::clone(&config)).unwrap();
                    let tell = tell.clone();
                    std::thread::spawn(move || {
                        // The size of the refusal is tungstenite's.
                        #[allow(clippy::result_large_err)]
                        let head = |request: &Request, answer: Response| {
                            let gate = request.headers().get("X-Gate");
                            let gate = gate.and_then(|v| v.to_str().ok()).unwrap_or("");
                            let _ = tell.send((true, format!("{} {gate}", request.uri())));
                            Ok(answer)
                        };
                        let stream = rustls::StreamOwned::new(session, stream);
                        let Ok(mut ws) = tungstenite::accept_hdr(stream, head) else {
                            return;
                        };
                        while let Ok(m) = ws.read() {
                            if let Message::Text(t) = m {
                                let _ = ws.send(Message::text(format!("echo:{}", t.as_str())));
                            }
                        }
                    });
                    continue;
                }
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let target = head.split(' ').nth(1).unwrap_or("/").to_owned();
                let _ = tell.send((false, head));
                let answer = format!(
                    "HTTP/1.1 301 Moved Permanently\r\nLocation: {goal}{target}\r\nContent-Length: 0\r\n\r\n"
                );
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        (port, heads)
    }

    /// The account keeps the http address of a server that moved to https, on the same port or on another one: the channel
    /// opens there with the sign-in and the own headers. Another name gets nothing, and neither does an address whose
    /// certificate proves nothing.
    #[test]
    fn the_channel_follows_the_own_server_to_https() {
        let key = rcgen::KeyPair::generate().unwrap();
        let names = vec!["127.0.0.1".to_owned(), "localhost".to_owned()];
        let certificate = rcgen::CertificateParams::new(names)
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![certificate.der().clone()],
                rustls_pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
            )
            .unwrap();
        let config = Arc::new(config);
        let trusted = TlsOptions {
            extra_roots: vec![certificate.pem().into_bytes()],
            ..TlsOptions::default()
        };
        let every = TlsOptions {
            accept_invalid_certs: true,
            ..TlsOptions::default()
        };
        let headed = |port: u16| {
            let base = Url::parse(&format!("http://127.0.0.1:{port}")).unwrap();
            OwnHeaders::set_down(&[OwnHeader::new("X-Gate", "made-up-gate")], &base);
            format!("ws://127.0.0.1:{port}/socket?ApiKey=made-up-key&deviceId=d")
        };
        let whole = "/socket?ApiKey=made-up-key&deviceId=d made-up-gate";

        let (one, at_one) = moves(&config, None);
        let (secure, at_secure) = moves(&config, None);
        let (plain, at_plain) = moves(&config, Some(format!("https://127.0.0.1:{secure}")));
        for (port, asked, answered) in [(one, &at_one, &at_one), (plain, &at_plain, &at_secure)] {
            let mut link = Link::connect(&headed(port), &trusted).unwrap();
            link.send("x").unwrap();
            let echoed = (0..30).find_map(|_| link.read().unwrap());
            assert_eq!(echoed.as_deref(), Some("echo:x"));
            link.close();
            assert!(!asked.recv().unwrap().0, "asked at the kept address first");
            assert_eq!(answered.recv().unwrap(), (true, whole.to_owned()));
        }

        let (named, _at_named) = moves(&config, Some(format!("https://localhost:{secure}")));
        for (port, tls) in [(named, &trusted), (plain, &every)] {
            let refused = Link::connect(&headed(port), tls).err();
            assert_eq!(refused, Some(LinkError::SetupFailed { code: 301 }));
            assert!(at_secure.try_recv().is_err(), "nothing arrives there");
        }
    }

    #[test]
    fn a_peer_that_stops_answering_ends_the_read_with_an_error() {
        let mut link = Link::connect_with(
            &half_open(),
            &TlsOptions::default(),
            Duration::from_millis(200),
            Duration::from_millis(300),
        )
        .unwrap();
        let began = Instant::now();
        let ended = loop {
            match link.read() {
                Ok(_) if began.elapsed() < Duration::from_secs(5) => {}
                other => break other,
            }
        };
        assert_eq!(ended, Err(LinkError::Other("no answer to ping".into())));
        let waited = began.elapsed();
        assert!(
            waited >= Duration::from_millis(450) && waited < Duration::from_secs(2),
            "ended after {waited:?}"
        );
    }

    #[test]
    fn a_quiet_answering_server_keeps_the_link_up() {
        let mut link = Link::connect_with(
            &echo(),
            &TlsOptions::default(),
            Duration::from_millis(150),
            Duration::from_millis(250),
        )
        .unwrap();
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(1500) {
            assert_eq!(link.read(), Ok(None), "quiet, but alive");
        }
        link.send("x").unwrap();
        let echoed = (0..30).find_map(|_| link.read().unwrap());
        assert_eq!(echoed.as_deref(), Some("echo:x"));
        link.close();
    }
}
