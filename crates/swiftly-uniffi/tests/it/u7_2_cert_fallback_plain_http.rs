//! u7-2: a server address typed without a scheme whose https certificate is not trusted must end
//! in a sentence on the address page. It must never be retried over plain http, where the
//! password of the following sign-in travels in clear text.
//!
//! Local fixture only: one port on this machine answers TLS with a self-signed certificate
//! (handed to `openssl s_server`) and plain http (answered and logged here). The sign-in screen
//! (`LoginVm`) is driven with the real Jellyfin client over the reqwest transport, the way
//! `LoginModel::run` drives it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use swiftly_jellyfin::{ClientConfig, JellyfinClient};
use swiftly_l10n::Locale;
use swiftly_net::ReqwestTransport;
use swiftly_settings::MemoryStore;
use swiftly_vm::{LoginEffect, LoginIntent, LoginScreen, LoginVm};

/// A name that is not a home-network address (so https is tried first) and resolves to this machine.
const HOST: &str = "tv.swiftly-fixture.localhost";
/// Made up for this test; it only ever goes to the local fixture.
const PASSWORD: &str = "u7-2-fixture-password";

struct Fixture {
    port: u16,
    /// Every request that arrived WITHOUT TLS, head and body.
    plain: Arc<Mutex<Vec<String>>>,
    /// Connections that started a TLS handshake.
    tls: Arc<AtomicUsize>,
    openssl: Child,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.openssl.kill();
        let _ = self.openssl.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn read_request(stream: &mut TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut all = Vec::new();
    let mut buf = [0u8; 4096];
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
        all.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&all).to_string();
        if let Some(head_end) = text.find("\r\n\r\n") {
            let wanted = text[..head_end]
                .lines()
                .find_map(|l| {
                    let (name, value) = l.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())?
                })
                .unwrap_or(0);
            if all.len() >= head_end + 4 + wanted {
                break;
            }
        }
    }
    String::from_utf8_lossy(&all).to_string()
}

fn answer_plain(mut stream: TcpStream, log: &Mutex<Vec<String>>) {
    let raw = read_request(&mut stream);
    let body = if raw.contains("AuthenticateByName") {
        r#"{"AccessToken":"fixture-token","ServerId":"fixture","User":{"Id":"u1","Name":"anna"}}"#
    } else {
        r#"{"ServerName":"Fixture","Version":"10.10.0","Id":"fixture"}"#
    };
    log.lock().unwrap().push(raw);
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.shutdown(Shutdown::Both);
}

fn tunnel(client: TcpStream, tls_port: u16) {
    let Ok(server) = TcpStream::connect(("127.0.0.1", tls_port)) else {
        return;
    };
    let (mut c_in, mut s_out) = (client.try_clone().unwrap(), server.try_clone().unwrap());
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut c_in, &mut s_out);
        let _ = s_out.shutdown(Shutdown::Write);
    });
    let (mut s_in, mut c_out) = (server, client);
    let _ = std::io::copy(&mut s_in, &mut c_out);
    let _ = c_out.shutdown(Shutdown::Write);
}

/// One port: TLS (first byte 0x16, a handshake record) goes to `openssl s_server` with a fresh
/// self-signed certificate for [`HOST`]; everything else is plain http and is logged.
fn fixture() -> Fixture {
    // Not `CARGO_TARGET_TMPDIR`: that folder is on the computer that built the test, which may be another one.
    let dir = std::env::temp_dir().join(format!(
        "swiftly-u7-2-{}-{}",
        std::process::id(),
        free_port()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let (key, cert) = (dir.join("key.pem"), dir.join("cert.pem"));
    let made = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
        ])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .args(["-subj", &format!("/CN={HOST}")])
        .args(["-addext", &format!("subjectAltName=DNS:{HOST}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("openssl is needed for the fixture");
    assert!(made.success(), "openssl could not make the certificate");

    // The port is picked by binding and releasing it, so another test (or process) may take it before
    // `openssl s_server` binds it; then the connect check below would reach THAT listener and the tunnel
    // would end in "cannot connect" (-1004) instead of a certificate error. So the server must be alive
    // AND answer a TLS handshake record on the port it was given, else it takes another port. A loaded
    // machine needs far more than a fixed pause to start openssl, hence the long deadline.
    let (tls_port, openssl) = 'start: {
        let mut last = String::new();
        for _ in 0..5 {
            let tls_port = free_port();
            let mut openssl = Command::new("openssl")
                .args(["s_server", "-quiet", "-www", "-accept"])
                .arg(format!("127.0.0.1:{tls_port}"))
                .arg("-key")
                .arg(&key)
                .arg("-cert")
                .arg(&cert)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("openssl s_server");
            let deadline = std::time::Instant::now() + Duration::from_secs(60);
            loop {
                if let Ok(Some(status)) = openssl.try_wait() {
                    last = format!("openssl s_server on {tls_port} ended early: {status}");
                    break;
                }
                if TcpStream::connect(("127.0.0.1", tls_port)).is_ok() {
                    // Connected: only now is it certain the listener is ours (it is alive and was not
                    // already dead at the first look); a second look catches a bind that lost the race.
                    std::thread::sleep(Duration::from_millis(100));
                    if openssl.try_wait().ok().flatten().is_none() {
                        break 'start (tls_port, openssl);
                    }
                    last = format!("openssl s_server on {tls_port} ended right after start");
                    break;
                }
                if std::time::Instant::now() > deadline {
                    let _ = openssl.kill();
                    let _ = openssl.wait();
                    panic!("openssl s_server did not listen on {tls_port} within 60 s");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        panic!("no free port for openssl s_server: {last}");
    };

    // Both address families: the name may resolve to ::1 or 127.0.0.1.
    let listener = TcpListener::bind("[::]:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let plain = Arc::new(Mutex::new(Vec::new()));
    let tls = Arc::new(AtomicUsize::new(0));
    let (log, count) = (Arc::clone(&plain), Arc::clone(&tls));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let (log, count) = (Arc::clone(&log), Arc::clone(&count));
            std::thread::spawn(move || {
                let mut first = [0u8; 1];
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                if stream.peek(&mut first).unwrap_or(0) == 0 {
                    return;
                }
                if first[0] == 0x16 {
                    count.fetch_add(1, Ordering::SeqCst);
                    let _ = stream.set_read_timeout(None);
                    tunnel(stream, tls_port);
                } else {
                    answer_plain(stream, &log);
                }
            });
        }
    });
    Fixture {
        port,
        plain,
        tls,
        openssl,
    }
}

fn client(url: &str) -> JellyfinClient<ReqwestTransport> {
    JellyfinClient::new(
        ReqwestTransport::new().expect("transport"),
        url,
        ClientConfig::new("u7-2", "u7-2 check", "0"),
    )
    .expect("client")
}

/// The effects of the screen against the real client (`LoginModel::run`, swiftly-uniffi/src/login.rs).
async fn run(vm: &mut LoginVm<MemoryStore>, first: Vec<LoginEffect>, asked: &mut Vec<String>) {
    let mut queue: VecDeque<LoginEffect> = first.into();
    while let Some(effect) = queue.pop_front() {
        match effect {
            LoginEffect::CheckAddress { mark, url } => {
                let result = client(&url).check_reachability().await;
                asked.push(format!(
                    "check {url} -> {:?}",
                    result.as_ref().map(|_| "answered")
                ));
                queue.extend(vm.handle(LoginIntent::AddressChecked { mark, result }));
            }
            LoginEffect::Authenticate {
                url,
                user,
                password,
            } => {
                let result = client(&url).authenticate(&user, &password).await;
                asked.push(format!(
                    "sign in at {url} -> {:?}",
                    result.as_ref().map(|_| "signed in")
                ));
                queue.extend(vm.handle(LoginIntent::SignedIn(result)));
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn a_bad_certificate_never_sends_the_password_over_plain_http() {
    let fixture = fixture();
    let mut vm = LoginVm::new(MemoryStore::new(), Locale::parse("de"));
    let mut asked = Vec::new();

    // The user types the host without a scheme and presses "Verbinden".
    vm.handle(LoginIntent::EditAddress(format!("{HOST}:{}", fixture.port)));
    let first = vm.handle(LoginIntent::Connect);
    run(&mut vm, first, &mut asked).await;

    // If the screen went on to the credentials, the user signs in.
    if vm.part().screen == LoginScreen::Credentials {
        vm.handle(LoginIntent::EditUser("anna".into()));
        vm.handle(LoginIntent::EditPassword(PASSWORD.into()));
        let next = vm.handle(LoginIntent::SignIn);
        run(&mut vm, next, &mut asked).await;
    }

    let plain = fixture.plain.lock().unwrap().clone();
    eprintln!("u7-2 steps: {asked:#?}");
    eprintln!(
        "u7-2 screen: {:?}, address: {:?}, error: {:?}",
        vm.part().screen,
        vm.part().address,
        vm.part().error
    );
    eprintln!("u7-2 plain http requests seen by the fixture: {plain:#?}");

    assert!(
        fixture.tls.load(Ordering::SeqCst) >= 1,
        "fixture: the https attempt never reached the TLS listener ({asked:?})"
    );
    let leaked = plain.iter().find(|r| r.contains(PASSWORD));
    assert!(
        leaked.is_none(),
        "the password arrived in clear text over http after the certificate was refused:\n{}",
        leaked.map_or("", String::as_str)
    );
    assert!(
        plain.is_empty(),
        "the address was retried over plain http after the certificate was refused"
    );
    assert_eq!(vm.part().screen, LoginScreen::Address);
    assert!(
        vm.part().error.is_some(),
        "no sentence about the certificate"
    );
}

/// The sign-in paths the shells ship today (`LegacyLogin::check_address` for Apple and Android,
/// `Backend::connect` of the desktop app) walk "https, then http" themselves and ask this one
/// rule whether to go on. Asked with the error the real transport reports for the fixture.
#[tokio::test]
async fn the_refused_certificate_is_no_reason_to_try_http() {
    let fixture = fixture();
    let typed = format!("{HOST}:{}", fixture.port);
    let first = swiftly_jellyfin::normalize_server_url_string(&typed).expect("address");
    assert!(
        first.starts_with("https://"),
        "https is tried first: {first}"
    );
    let error = client(&first)
        .check_reachability()
        .await
        .expect_err("a self-signed certificate must be refused");
    eprintln!("u7-2 https answer of the fixture: {error:?}");
    assert!(
        matches!(error, swiftly_net::ErrorKind::Certificate(_)),
        "fixture: not a certificate error: {error:?}"
    );
    assert!(
        !error.fallback_pays_off(),
        "after {error:?} the sign-in goes on to {:?}",
        swiftly_jellyfin::reversed_server_url_string(&first)
    );
}
