//! The app reports a change of network ([`swiftly_vm::network_changed`]): no request and no picture takes the token to the
//! http address at home before the server there has proven itself again. A test binary of its own: the report counts for every
//! account of the process.
//!
//! Green: `cargo test -p swiftly-vm --test network_change`. Red, undone afterwards:
//! `perl -pi -e 's/^(\s*)routes\.iter\(\)\.for_each.*/$1let _ = routes;/' crates/swiftly-vm/src/plex.rs`
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

#[path = "it/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::script::{Script, host};
use futures_executor::block_on;
use swiftly_jellyfin::ServerKind;
use swiftly_vm::{AccountRef, ServerClient, make_client, network_changed, settled_picture};

const SECTIONS: &str = include_str!("../../swiftly-plex/tests/fixtures/sections.json");
const IDENTITY: &str = include_str!("../../swiftly-plex/tests/fixtures/identity.json");

#[test]
fn after_a_change_of_network_nothing_takes_the_token_before_a_new_proof() {
    let moved = Arc::new(AtomicBool::new(false));
    let away = Arc::clone(&moved);
    // Away, plex.tv does not answer and another device has the address of the server.
    let net = Script::new(move |r| match r.url.path() {
        _ if r.url.host_str() != Some("change.example.test") => None,
        "/identity" if away.load(Ordering::SeqCst) => Some(IDENTITY.replace("MACHINE1", "OTHER")),
        "/identity" => Some(IDENTITY.into()),
        "/library/sections" => Some(SECTIONS.into()),
        _ => Some("{}".into()),
    });
    // The clock stands: the minute of a proof is never over here.
    let host = swiftly_vm::Host {
        clock: common::Manual::at(1000.0),
        ..host()
    };
    let account = AccountRef {
        base_url: "http://change.example.test:32400".into(),
        user_id: "u1".into(),
        token: "OLDTOKEN".into(),
        server_kind: ServerKind::Plex,
        device_id: "dev-1".into(),
        plex_machine_id: Some("MACHINE1".into()),
        plex_account_token: Some("ACCOUNT".into()),
        plex_is_local: Some(true),
    };
    let ServerClient::Plex(plex) = make_client(&net, &host, &account).unwrap() else {
        panic!("a Plex account")
    };
    let picture = plex
        .image_url_path("/library/metadata/1/thumb/1700000000", Some(300), None)
        .unwrap();
    assert!(block_on(plex.views()).is_ok());
    assert!(block_on(settled_picture(&picture)).is_some(), "at home");
    let seen = || {
        let seen = net.seen.lock().unwrap();
        let here = seen
            .iter()
            .filter(|r| r.url.host_str() == Some("change.example.test"));
        let asked = here.clone().filter(|r| r.url.path() == "/identity").count();
        let told = here
            .filter(|r| r.header("X-Plex-Token").is_some() || r.url.as_str().contains("TOKEN"))
            .count();
        (asked, told)
    };
    assert_eq!(seen(), (1, 1));

    moved.store(true, Ordering::SeqCst);
    network_changed();
    assert!(plex.ready_route().is_none());
    assert_eq!(block_on(settled_picture(&picture)), None);
    assert!(block_on(plex.views()).is_err());
    assert_eq!(
        seen(),
        (3, 1),
        "asked who it is each time, never with the token"
    );

    moved.store(false, Ordering::SeqCst);
    network_changed();
    assert!(block_on(plex.views()).is_ok());
    assert_eq!(seen(), (4, 2));
}
