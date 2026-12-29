//! F-590. The address page of the sign-in names the start of a Swiftly Engine; any other 503 stays an error with its number. The
//! app's own check over a scripted network.
//!
//! Green: `cargo test -p swiftly-desktop --test it signin_starting`
//! Red, undone with `git checkout -- <file>`: the core does not put the word back,
//!   `perl -pi -e 's/status: 503, \.\. \} if swiftly_net::server_starting\(address\)/status: 503, .. } if address.is_empty()/' crates/swiftly-vm/src/login_flow.rs`
#![allow(clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use swiftly_desktop::live::Core;
use swiftly_desktop::login_flow::FlowRun;
use swiftly_jellyfin::ServerKind;
use swiftly_net::MockTransport;
use swiftly_uniffi::{LoginFlowEntry, LoginFlowIntent as I, LoginFlowStep as S};

fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args([
            "--exact",
            &format!("signin_starting::{name}"),
            "--nocapture",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .expect("child");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

/// Title and sentence after the check of a server whose every answer is a 503.
fn page(own_word: &str, elsewhere: &str) -> (String, Option<String>) {
    let run = checked(
        MockTransport::new()
            .route("/swiftly/v1/system", 503, own_word)
            .route("/System/Info/Public", 503, elsewhere),
    );
    (run.state.title.clone(), run.state.line.clone())
}

fn wait(run: &mut FlowRun) {
    let since = Instant::now();
    while run.state.step == S::Checking {
        assert!(since.elapsed() < Duration::from_secs(10), "no verdict");
        std::thread::sleep(Duration::from_millis(10));
        run.pump(since.elapsed().as_secs_f64() * 1000.0);
    }
}

/// The page after its first check, which this server does not answer well.
fn checked(net: MockTransport) -> FlowRun {
    let core = Arc::new(Core::open_with(Some(net)).expect("core"));
    let mut run = FlowRun::new(LoginFlowEntry::FirstRun, Some(core));
    run.send(I::PickKind {
        kind: ServerKind::Jellyfin,
    });
    run.send(I::EditAddress {
        text: "https://tv.example.de".into(),
    });
    run.send(I::Connect);
    wait(&mut run);
    assert_eq!(run.state.step, S::Unreachable);
    run
}

#[test]
fn a_starting_engine_is_named() {
    if ran_as_child("a_starting_engine_is_named") {
        return;
    }
    let (title, line) = page(r#"{"code":"starting"}"#, "Migrating");
    assert_eq!(title, swiftly_l10n::tr("Der Server startet gerade"));
    assert!(!line.unwrap_or_default().contains("503"));
}

#[test]
fn any_other_503_keeps_its_number() {
    if ran_as_child("any_other_503_keeps_its_number") {
        return;
    }
    // "Migrating" alone is no start: only the Engine's own word is.
    for elsewhere in ["", "Migrating"] {
        let (title, line) = page("", elsewhere);
        assert_eq!(
            title,
            swiftly_l10n::tr("Der Server hat die Anfrage abgelehnt")
        );
        assert!(line.unwrap_or_default().contains("503"));
    }
}

/// The start is over: "Erneut versuchen" finds the server.
#[test]
fn the_engine_is_found_after_its_start() {
    if ran_as_child("the_engine_is_found_after_its_start") {
        return;
    }
    let mut net = MockTransport::new();
    for _ in 0..3 {
        net = net
            .route("/swiftly/v1/system", 503, r#"{"code":"starting"}"#)
            .route("/System/Info/Public", 503, "Migrating");
    }
    let mut run = checked(
        net.route(
            "/swiftly/v1/system",
            200,
            r#"{"product":"swiftly-engine","version":"1.0.0"}"#,
        )
        .route(
            "/System/Info/Public",
            200,
            r#"{"ServerName":"Media","Version":"10.11.0","Id":"s1","ProductName":"Jellyfin Server"}"#,
        ),
    );
    assert_eq!(
        run.state.title,
        swiftly_l10n::tr("Der Server startet gerade")
    );
    // One check may ask more than once, so the good answer comes after a few tries at the latest.
    for _ in 0..4 {
        if run.state.step == S::Unreachable {
            run.send(I::Retry);
            wait(&mut run);
        }
    }
    assert!(
        matches!(run.state.step, S::Found | S::Who),
        "{:?}",
        run.state.step
    );
}
