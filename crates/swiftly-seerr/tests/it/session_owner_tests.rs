//! Whose Seerr account a stored session is (F-490). The bodies have the fields Seerr's `GET auth/me` writes.
//!
//! Red: `cargo test -p swiftly-seerr --test it session_owner` after one of these, undone with `git checkout -- <file>`; <file> is
//! `crates/swiftly-seerr/src/session_owner.rs`:
//! - our id as it comes: `perl -pi -e 's/\.replace\(.-., ""\)\.to_lowercase\(\)/.to_owned()/' <file>`
//! - a login page taken for an account: `perl -pi -e 's/ \|\| !me\.get\("id"\).*\{$/ {/' <file>`
//! - an Engine taken for another account: `perl -pi -e 's/Some\(3 \| 4\)/Some(99)/' <file>`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use futures_executor::block_on;
use swiftly_net::{ErrorKind, HttpResponse, MockTransport};
use swiftly_seerr::{
    AutoSignIn, NoCookies, SeerrAccess, SeerrClient, SeerrSessionState, SessionOwner,
    auto_sign_in_for, session_owner,
};

const ID: &str = "01a2386781f377ab973f37e701f5d35e";

fn me(theirs: &str, kind: i64) -> String {
    format!(r#"{{"id":7,"userType":{kind},"jellyfinUserId":{theirs},"displayName":"Tester"}}"#)
}

fn access() -> SeerrAccess {
    SeerrAccess::new("https://s.test", "connect.sid=made-up", &[])
}

#[test]
fn only_the_same_jellyfin_id_is_the_media_server_account() {
    let same = format!("\"{ID}\"");
    let owner = |body: &str| session_owner(body.as_bytes(), ID);
    assert_eq!(owner(&me(&same, 3)), SessionOwner::MediaAccount);
    // Signed in with an e-mail address, the Jellyfin account linked: the same Seerr user.
    assert_eq!(owner(&me(&same, 2)), SessionOwner::MediaAccount);
    assert_eq!(
        owner(&me("\"ffffffffffffffffffffffffffffffff\"", 3)),
        SessionOwner::Another
    );
    assert_eq!(owner(&me("null", 2)), SessionOwner::Another);
    // Overseerr knows no Jellyfin.
    assert_eq!(owner(r#"{"id":7,"userType":2}"#), SessionOwner::Another);
}

#[test]
fn our_spelling_does_not_count_but_seerrs_does() {
    let same = me(&format!("\"{ID}\""), 3);
    let dashed = "01A23867-81F3-77AB-973F-37E701F5D35E";
    assert_eq!(
        session_owner(same.as_bytes(), dashed),
        SessionOwner::MediaAccount
    );
    // Seerr would not find that user at a sign-in and might make a new one.
    let theirs = me(&format!("\"{dashed}\""), 3);
    assert_eq!(session_owner(theirs.as_bytes(), ID), SessionOwner::Another);
}

#[test]
fn an_answer_that_does_not_name_the_account_says_nothing() {
    for body in ["", "<html>Sign in</html>", "{}", r#"{"id":null}"#, "[]"] {
        let owner = session_owner(body.as_bytes(), ID);
        assert_eq!(owner, SessionOwner::Unknown, "{body}");
    }
    // A Swiftly Engine leaves the id out.
    let engine = r#"{"id":7,"userType":3,"jellyfinUsername":"tester"}"#;
    assert_eq!(session_owner(engine.as_bytes(), ID), SessionOwner::Unknown);
    let same = me(&format!("\"{ID}\""), 3);
    assert_eq!(session_owner(same.as_bytes(), " "), SessionOwner::Unknown);
}

/// One request tells both; only a working session names its owner.
#[test]
fn the_owner_comes_with_the_answer_about_the_session() {
    let same = me(&format!("\"{ID}\""), 3);
    let mut elsewhere = HttpResponse::new(200, same.as_str());
    elsewhere.elsewhere = true;
    for (net, state, owner) in [
        (
            MockTransport::new().route("auth/me", 200, &same),
            SeerrSessionState::Valid,
            SessionOwner::MediaAccount,
        ),
        (
            MockTransport::new().route("auth/me", 401, &same),
            SeerrSessionState::Invalid,
            SessionOwner::Unknown,
        ),
        (
            MockTransport::new().route("auth/me", 503, &same),
            SeerrSessionState::Unreachable,
            SessionOwner::Unknown,
        ),
        (
            MockTransport::new().route_error("auth/me", ErrorKind::Network { code: -1009 }),
            SeerrSessionState::Unreachable,
            SessionOwner::Unknown,
        ),
        (
            MockTransport::new().route_response("auth/me", elsewhere),
            SeerrSessionState::Valid,
            SessionOwner::Unknown,
        ),
    ] {
        let client = SeerrClient::new(access(), net);
        let answer = block_on(client.applies_for(ID));
        assert_eq!((answer.state, answer.owner), (state, owner));
    }
}

#[test]
fn the_automatic_sign_in_hands_the_owner_on() {
    let run = |net: &MockTransport| {
        block_on(auto_sign_in_for(
            net,
            &NoCookies,
            "https://s.test",
            "tester",
            ID,
            Some(access()),
            || None,
            &[],
        ))
    };
    let net = MockTransport::new().route("auth/me", 200, &me("null", 2));
    assert_eq!(
        run(&net),
        (AutoSignIn::SignedIn(access()), SessionOwner::Another)
    );
    assert_eq!(net.requests().len(), 1, "no request of its own");
    let net = MockTransport::new().route("auth/me", 401, "{}");
    assert_eq!(run(&net), (AutoSignIn::NoPassword, SessionOwner::Unknown));
}
