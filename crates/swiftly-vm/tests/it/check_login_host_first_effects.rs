//! The sign-in flow queues effects when it opens: `Entry::AddAccount` checks its server at once (`login_flow.rs`).
//! The Apple host `LoginFlowRun` once dropped them, so "Konto hinzufügen" stayed on "Server wird geprüft" forever.
//! Source scan: the host drains `takeEffects()` in `begin()`, and every Apple view that makes a run calls `run.begin()`.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use swiftly_jellyfin::ServerKind;
use swiftly_vm::login_flow::{Effect, Entry, LoginFlow};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn an_added_account_queues_its_server_check_on_open() {
    let (_, effects) = LoginFlow::start(Entry::AddAccount {
        server: "https://jf.example.com".into(),
        kind: ServerKind::Jellyfin,
    });
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::CheckAddress { .. })),
        "AddAccount must ask the host to check the server when it opens"
    );
}

#[test]
fn apple_login_hosts_run_the_first_effects() {
    let r = root();
    let run = std::fs::read_to_string(r.join("Sources/Shared/LoginFlowRun.swift")).unwrap();
    let begin = run
        .split("func begin()")
        .nth(1)
        .expect("LoginFlowRun has begin()");
    let body = &begin[..begin.find("\n    }").unwrap()];
    assert!(
        body.contains("flow.takeEffects()"),
        "begin() must run the effects queued when the flow opened"
    );
    let mut missing = Vec::new();
    for f in [
        "Sources/Shared/LoginFlowView.swift",
        "Sources/macOS/MacLoginFlow.swift",
        "Sources/tvOS/TVLoginFlow.swift",
    ] {
        let t = std::fs::read_to_string(r.join(f)).unwrap();
        if t.contains("LoginFlowRun(") && !t.contains("run.begin()") {
            missing.push(f);
        }
    }
    assert!(
        missing.is_empty(),
        "views make a run but never begin it: {missing:?}"
    );
}
