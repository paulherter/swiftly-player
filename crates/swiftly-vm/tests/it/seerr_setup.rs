//! The Seerr sign-in screen over a fake transport: the three ways, the automatic sign-in, one address per
//! server and the German words of every cause.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use futures_executor::block_on;
use swiftly_l10n::{Locale, Translator};
use swiftly_net::{HttpResponse, MockTransport};
use swiftly_seerr::{
    NoCookies, SeerrAccess, SeerrMode, SeerrServerConfig, SignInCause as C, SignInKind,
    SignInMethod as M,
};
use swiftly_vm::{LinkState, SeerrSetupVm, SetupEntry, SetupPhase, cause_text};

const ADDRESS: &str = "https://seerr.example.de";

fn mock() -> MockTransport {
    let ok = HttpResponse::new(200, "{}").with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
    MockTransport::new()
        .route_response("auth/jellyfin", ok.clone())
        .route_response("auth/local", ok.clone())
        .route_response("auth/plex", ok)
        .route("auth/me", 403, "{}")
}

fn vm(t: MockTransport) -> SeerrSetupVm<MockTransport, NoCookies> {
    SeerrSetupVm::new(t, NoCookies, "de")
}

fn config() -> SeerrServerConfig {
    SeerrServerConfig::typed(ADDRESS, &[]).unwrap()
}

fn local() -> SignInKind {
    SignInKind::Local {
        email: "lena@example.com".into(),
        password: "richtig".into(),
    }
}

#[test]
fn the_admin_types_the_address_once_and_the_screen_hands_it_back_to_store() {
    let s = vm(mock());
    block_on(s.start(true, None, None, || None));
    let info = s.info();
    assert_eq!(
        (info.phase, info.entry),
        (SetupPhase::NotConnected, SetupEntry::AskAddress)
    );
    assert_eq!(info.methods.len(), 3);
    block_on(s.sign_in("seerr.example.de", &[], local()));
    let info = s.info();
    assert_eq!(info.phase, SetupPhase::Connected);
    assert_eq!(info.address.as_deref(), Some(ADDRESS));
    assert!(info.can_edit_address && info.methods.is_empty());
    let stored = SeerrServerConfig::from_json(info.server_config.unwrap().as_bytes()).unwrap();
    assert_eq!(stored.address, ADDRESS);
    assert_eq!(s.connection().unwrap().cookie, "connect.sid=s%3Aneu");
}

#[test]
fn another_profile_only_signs_in_the_typed_address_is_not_used() {
    let t = mock();
    let s = vm(t);
    block_on(s.start(false, Some(config()), None, || None));
    let info = s.info();
    assert_eq!(
        (info.entry, info.address.as_deref()),
        (SetupEntry::KnownAddress, Some(ADDRESS))
    );
    assert!(!info.can_edit_address);
    // Whatever the host passes as text, the server's address is used and nothing is handed back to store.
    block_on(s.sign_in("anderswo.example.org", &[], local()));
    let info = s.info();
    assert_eq!(info.phase, SetupPhase::Connected);
    assert_eq!(s.connection().unwrap().address, ADDRESS);
    assert_eq!(info.server_config, None);
}

#[test]
fn nobody_set_up_and_not_the_admin_says_so_and_does_not_call_seerr() {
    let t = mock();
    let s = vm(t);
    block_on(s.start(false, None, None, || Some(local())));
    let info = s.info();
    assert_eq!(info.entry, SetupEntry::NotSetUp);
    assert!(
        info.not_set_up.unwrap().contains("noch nicht eingerichtet") && info.methods.is_empty()
    );
    block_on(s.sign_in("x.example.org", &[], local()));
    assert_eq!(s.info().phase, SetupPhase::NotConnected);
}

#[test]
fn the_automatic_sign_in_runs_with_the_account_and_falls_back_with_words() {
    // Seerr takes the Jellyfin account: connected without any input.
    let s = vm(mock());
    block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "x".into(),
        })
    }));
    assert_eq!(s.info().phase, SetupPhase::Connected);
    // This Seerr user is a local account: the Jellyfin account is refused, the screen explains and offers the rest.
    let t = MockTransport::new().route("auth/jellyfin", 401, r#"{"message":"Unauthorized"}"#);
    let s = vm(t);
    block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "x".into(),
        })
    }));
    let info = s.info();
    assert_eq!(info.phase, SetupPhase::Failed);
    assert!(
        info.error
            .unwrap()
            .contains("E-Mail und Passwort deines Seerr-Kontos")
    );
    assert_eq!(info.methods.len(), 3);
    // No password stored: nothing is tried, the form simply shows.
    let s = vm(mock());
    block_on(s.start(false, Some(config()), None, || None));
    assert_eq!(s.info().phase, SetupPhase::NotConnected);
}

#[test]
fn a_stored_session_that_still_works_is_kept_without_a_sign_in() {
    let t = MockTransport::new().route("auth/me", 200, "{}");
    let s = vm(t);
    let stored = SeerrAccess::new(ADDRESS, "connect.sid=alt", &[]);
    block_on(s.start(false, Some(config()), Some(stored.clone()), || {
        panic!("no sign-in needed")
    }));
    assert_eq!(s.info().phase, SetupPhase::Connected);
    assert_eq!(s.connection(), Some(stored));
    assert!(s.disconnect());
    assert_eq!(s.info().phase, SetupPhase::NotConnected);
}

#[test]
fn a_wrong_password_shows_the_word_and_a_second_try_works() {
    let t = MockTransport::new().route_method(
        swiftly_net::Method::Post,
        "auth/local",
        403,
        r#"{"message":"Access denied."}"#,
    );
    let s = vm(t);
    block_on(s.start(true, Some(config()), None, || None));
    block_on(s.sign_in("", &[], local()));
    let info = s.info();
    assert_eq!(
        (info.phase, info.error.as_deref()),
        (
            SetupPhase::Failed,
            Some("E-Mail oder Passwort stimmen nicht.")
        )
    );
    assert!(
        s.edit_address(),
        "the admin may change the address after a failure"
    );
    assert_eq!(s.info().entry, SetupEntry::AskAddress);
}

#[test]
fn every_cause_has_a_german_sentence() {
    let t = Translator::new(Locale::parse("de"));
    let causes = [
        C::BadAddress,
        C::Unreachable,
        C::Certificate,
        C::LoginPage,
        C::NoSeerr,
        C::Wrong(M::Jellyfin),
        C::Wrong(M::Local),
        C::Wrong(M::Plex),
        C::NoAccess(M::Jellyfin),
        C::NoAccess(M::Local),
        C::NoAccess(M::Plex),
        C::Disabled(M::Jellyfin),
        C::Disabled(M::Local),
        C::Disabled(M::Plex),
        C::NotViaMediaServer,
        C::MediaServerUnreachable,
        C::NoSession,
        C::ServerError(500),
    ];
    let mut seen = std::collections::BTreeSet::new();
    for c in &causes {
        let text = cause_text(&t, c);
        assert!(
            text.chars().count() > 12
                && !text.contains("%lld")
                && !text.contains("reported an error"),
            "{c:?}: {text}"
        );
        assert!(
            seen.insert(text.clone()) || matches!(c, C::NoAccess(_)),
            "two causes say the same: {text}"
        );
    }
    assert_eq!(
        cause_text(&t, &C::ServerError(500)),
        "Seerr meldet einen Fehler (500)."
    );
}

#[test]
fn a_refused_stored_password_is_reported_so_the_host_deletes_it_and_a_working_one_is_not() {
    let wrong = MockTransport::new().route("auth/jellyfin", 401, r#"{"message":"Unauthorized"}"#);
    let s = vm(wrong);
    let refused = block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "old".into(),
        })
    }));
    assert!(refused, "Seerr said no to the stored password");
    // The old one-time form stays as the fallback.
    assert_eq!(s.info().phase, SetupPhase::Failed);
    assert_eq!(s.info().methods.len(), 3);
    // A refusal of anything else, or a working password, keeps the stored password.
    let s = vm(mock());
    let refused = block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "ok".into(),
        })
    }));
    assert!(!refused);
    let s = vm(MockTransport::new().route("auth/jellyfin", 503, "{}"));
    let refused = block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "ok".into(),
        })
    }));
    assert!(
        !refused,
        "an unreachable Seerr is no verdict on the password"
    );
    assert!(!block_on(vm(mock()).start(
        false,
        Some(config()),
        None,
        || None
    )));
}

#[test]
fn the_account_password_never_reaches_the_screen_the_stored_session_or_the_synced_fields() {
    let secret = "s3cret-Pa55";
    let s = vm(mock());
    block_on(s.start(false, Some(config()), None, || {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: secret.into(),
        })
    }));
    let access = s.connection().expect("connected");
    let synced = swiftly_sync::SettingsSync::seerr_fields(Some(&access), 1.0);
    for text in [
        format!("{:?}", s.info()),
        format!("{access:?}"),
        serde_json::to_string(&access).unwrap(),
        format!("{synced:?}"),
    ] {
        assert!(!text.contains(secret), "leaked: {text}");
    }
}

#[test]
fn a_jellyfin_account_without_a_password_signs_in_with_the_name_alone() {
    let s = vm(mock());
    block_on(s.start(false, Some(config()), None, || None));
    let rows = s.info().methods;
    let by = |m: M| {
        rows.iter()
            .find(|r| r.method == m)
            .unwrap()
            .password_required
    };
    // The name alone is enough for Jellyfin; the e-mail way still needs its password.
    assert!(!by(M::Jellyfin) && by(M::Local));
    block_on(s.sign_in(
        "",
        &[],
        SignInKind::Jellyfin {
            user: "lena".into(),
            password: String::new(),
        },
    ));
    assert_eq!(s.info().phase, SetupPhase::Connected);
}

// ---- The settings page: mode, finding Seerr by itself, the status row ----

mod linked {
    use super::*;
    use swiftly_seerr::SeerrMode;
    use swiftly_vm::LinkState;

    const MEDIA: &str = "http://192.168.1.5:8096";

    fn seerr_there() -> MockTransport {
        let ok = HttpResponse::new(200, r#"{"displayName":"Lena"}"#)
            .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
        MockTransport::new()
            .route("api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route_response("auth/jellyfin", ok.clone())
            .route_response("auth/local", ok)
            .route_method(
                swiftly_net::Method::Get,
                "auth/me",
                200,
                r#"{"displayName":"Lena"}"#,
            )
    }

    fn account() -> Option<SignInKind> {
        Some(SignInKind::Jellyfin {
            user: "lena".into(),
            password: "geheim".into(),
        })
    }

    #[test]
    fn automatic_finds_seerr_next_to_the_media_server_and_signs_in_without_input() {
        let s = vm(seerr_there());
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, account));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::SignedIn);
        assert_eq!(link.status, "Angemeldet als Lena");
        assert_eq!(link.user.as_deref(), Some("Lena"));
        // Not the admin, yet the derived address is kept for the server (no typing happened).
        let stored =
            SeerrServerConfig::from_json(s.info().server_config.unwrap().as_bytes()).unwrap();
        assert_eq!(stored.address, "http://192.168.1.5:5055");
    }

    #[test]
    fn automatic_without_a_seerr_says_not_signed_in_and_why() {
        let none = MockTransport::new().route("api/v1/status", 404, "");
        let s = vm(none);
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), true, None, None, account));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::NeedsAddress);
        assert_eq!(link.status, "Seerr nicht gefunden");
        assert!(link.detail.unwrap().contains("kein Seerr gefunden"));
        // A stored password exists: only the address is asked for.
        assert!((link.asks_address, link.asks_password) == (true, false));
    }

    #[test]
    fn no_seerr_found_asks_every_user_for_the_address_and_signs_in_with_the_account() {
        // Not the admin; no password stored: both fields. Then the typed address and the password sign in.
        let ok = HttpResponse::new(200, r#"{"displayName":"Lena"}"#)
            .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
        let t = MockTransport::new()
            .route("api/v1/status", 404, "")
            .route_response("auth/jellyfin", ok)
            .route_method(
                swiftly_net::Method::Get,
                "auth/me",
                200,
                r#"{"displayName":"Lena"}"#,
            );
        let s = vm(t);
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, || None));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::NeedsAddress);
        assert!((link.asks_address, link.asks_password) == (true, true));
        block_on(s.sign_in(
            "seerr.example.de",
            &[],
            SignInKind::Jellyfin {
                user: "lena".into(),
                password: "geheim".into(),
            },
        ));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::SignedIn);
        assert!((link.asks_address, link.asks_password) == (false, false));
        // The address is kept for the server (synced, so every device of the profile finds it).
        assert!(
            s.info()
                .server_config
                .is_some_and(|c| c.contains("seerr.example.de"))
        );
    }

    #[test]
    fn a_wrong_typed_address_keeps_asking_for_the_address() {
        let t =
            MockTransport::new()
                .route("api/v1/status", 404, "")
                .route("auth/jellyfin", 404, "");
        let s = vm(t);
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, account));
        block_on(s.sign_in(
            "seerr.example.de",
            &[],
            SignInKind::Jellyfin {
                user: "lena".into(),
                password: "geheim".into(),
            },
        ));
        let link = s.link_info();
        assert_ne!(link.state, LinkState::SignedIn);
        assert!(link.asks_address);
    }

    #[test]
    fn automatic_without_a_stored_password_asks_for_the_manual_way() {
        let s = vm(seerr_there());
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, || None));
        let link = s.link_info();
        assert_eq!(
            (link.state, link.status.as_str()),
            (LinkState::NeedsPassword, "Passwort nötig")
        );
        assert!(
            link.detail
                .unwrap()
                .contains("einmal dein Jellyfin-Passwort")
        );
    }

    #[test]
    fn the_password_asked_for_on_the_page_signs_in_and_ends_signed_in() {
        let s = vm(seerr_there());
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, || None));
        assert_eq!(s.link_info().state, LinkState::NeedsPassword);
        // The page's field: the typed address is ignored (the found address is known), the name is the media server's.
        block_on(s.sign_in(
            "",
            &[],
            SignInKind::Jellyfin {
                user: "lena".into(),
                password: "geheim".into(),
            },
        ));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::SignedIn);
        assert_eq!(link.status, "Angemeldet als Lena");
    }

    #[test]
    fn automatic_with_a_refused_account_shows_the_reason() {
        let refuse = MockTransport::new()
            .route("api/v1/status", 200, r#"{"version":"2.0.0"}"#)
            .route("auth/jellyfin", 401, "{}");
        let s = vm(refuse);
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, account));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::Failed);
        assert!(
            link.detail
                .unwrap()
                .contains("Seerr kennt dein Jellyfin-Konto nicht")
        );
    }

    #[test]
    fn a_known_seerr_that_does_not_answer_is_unreachable() {
        let down = MockTransport::new().route("auth/jellyfin", 503, "");
        let s = vm(down);
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(MEDIA),
            false,
            Some(config()),
            None,
            account,
        ));
        let link = s.link_info();
        assert_eq!(link.state, LinkState::Unreachable);
        assert_eq!(link.status, "Seerr antwortet nicht");
        assert!(link.detail.is_none());
    }

    /// What a real device got: a Seerr address and session of a test run (this device only) in the synced settings.
    fn leftover() -> (SeerrServerConfig, SeerrAccess) {
        let json = r#"{"address":"http://127.0.0.1:18970","headers":[]}"#;
        (
            SeerrServerConfig::from_json(json.as_bytes()).unwrap(),
            SeerrAccess::new("http://127.0.0.1:18970", "connect.sid=fixture", &[]),
        )
    }

    #[test]
    fn a_leftover_of_a_test_run_in_the_sync_is_replaced_by_what_the_search_finds() {
        let s = vm(seerr_there());
        let (config, stored) = leftover();
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(MEDIA),
            false,
            Some(config),
            Some(stored),
            account,
        ));
        let info = s.info();
        // The found address overwrites the stray value (so the sync is cleaned), the old session goes, and it signs in.
        assert!(
            info.server_config
                .as_deref()
                .is_some_and(|c| c.contains("192.168.1.5:5055") && c.contains("found"))
        );
        assert!(info.forget_session);
        assert!(!info.forget_server_config);
        let link = s.link_info();
        assert_eq!(link.state, LinkState::SignedIn);
        assert!(
            link.address
                .as_deref()
                .is_some_and(|a| !a.contains("127.0.0.1"))
        );
    }

    #[test]
    fn a_leftover_with_no_seerr_found_is_forgotten_and_the_address_is_asked() {
        let none = MockTransport::new().route("api/v1/status", 404, "");
        let s = vm(none);
        let (config, stored) = leftover();
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(MEDIA),
            false,
            Some(config),
            Some(stored),
            account,
        ));
        let info = s.info();
        assert!(info.forget_server_config && info.forget_session);
        let link = s.link_info();
        assert_eq!(link.state, LinkState::NeedsAddress);
        assert!(link.address.is_none());
    }

    #[test]
    fn manual_keeps_what_is_stored() {
        let s = vm(seerr_there());
        let (config, stored) = leftover();
        block_on(s.start_linked(
            SeerrMode::Manual,
            Some(MEDIA),
            false,
            Some(config),
            Some(stored),
            || None,
        ));
        assert!(!s.info().forget_server_config && !s.info().forget_session);
    }

    /// Seerr knows neither the session nor asks for anything but a sign-in; the sign-in with the account would work.
    fn ended() -> MockTransport {
        MockTransport::new()
            .route_response(
                "auth/jellyfin",
                HttpResponse::new(200, "{}")
                    .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/"),
            )
            .route("auth/me", 401, "{}")
    }

    #[test]
    fn an_ended_session_of_a_seerr_account_waits_for_a_sign_in_by_hand() {
        for mode in [SeerrMode::Auto, SeerrMode::Manual] {
            let s = vm(ended());
            s.set_own_account(true);
            let stored = SeerrAccess::new(ADDRESS, "connect.sid=alt", &[]);
            block_on(s.start_linked(
                mode,
                Some(MEDIA),
                false,
                Some(config()),
                Some(stored),
                || panic!("the password is not even read"),
            ));
            let (link, info) = (s.link_info(), s.info());
            assert_eq!(link.state, LinkState::Manual);
            assert_eq!(link.status, "Nicht angemeldet");
            assert_eq!(link.detail, None);
            assert_eq!(info.phase, SetupPhase::NotConnected);
            assert_eq!(info.address.as_deref(), Some(ADDRESS));
            assert!(info.methods.iter().any(|m| m.method == M::Local));
            assert!(!info.forget_server_config);
            assert!(s.connection().is_none());
        }
    }

    /// The media server account came by itself before, or the way is not known: it still does.
    #[test]
    fn an_ended_session_of_the_account_is_renewed_as_ever() {
        let s = vm(ended());
        let stored = SeerrAccess::new(ADDRESS, "connect.sid=alt", &[]);
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(MEDIA),
            false,
            Some(config()),
            Some(stored),
            account,
        ));
        assert_eq!(s.connection().unwrap().cookie, "connect.sid=s%3Aneu");
    }

    #[test]
    fn a_stored_session_is_checked_and_named() {
        let s = vm(seerr_there());
        let stored = SeerrAccess::new(ADDRESS, "connect.sid=alt", &[]);
        block_on(s.start_linked(
            SeerrMode::Auto,
            Some(MEDIA),
            false,
            Some(config()),
            Some(stored),
            || None,
        ));
        let link = s.link_info();
        assert_eq!(link.status, "Angemeldet als Lena");
        assert_eq!(link.address.as_deref(), Some(ADDRESS));
    }

    #[test]
    fn manual_lets_everyone_type_the_address_and_signs_in() {
        let s = vm(seerr_there());
        block_on(s.start_linked(SeerrMode::Manual, Some(MEDIA), false, None, None, account));
        // Nothing was looked for and nobody signed in by itself.
        assert_eq!(s.info().entry, SetupEntry::AskAddress);
        let link = s.link_info();
        assert_eq!(
            (link.state, link.status.as_str()),
            (LinkState::Manual, "Nicht angemeldet")
        );
        block_on(s.sign_in("seerr.example.de", &[], local()));
        assert_eq!(s.link_info().status, "Angemeldet als Lena");
        assert!(s.disconnect());
        assert_eq!(s.link_info().state, LinkState::Manual);
    }

    #[test]
    fn disconnecting_in_automatic_says_so() {
        let s = vm(seerr_there());
        block_on(s.start_linked(SeerrMode::Auto, Some(MEDIA), false, None, None, account));
        assert!(s.disconnect());
        let link = s.link_info();
        assert_eq!(link.state, LinkState::Failed);
        assert!(link.detail.unwrap().contains("getrennt"));
    }
}

/// The page of an account on a Swiftly Engine, in the manual mode: the Engine answers the requests with the account's own access.
fn at_engine(sign_in: u16) -> SeerrSetupVm<MockTransport, NoCookies> {
    let answer = HttpResponse::new(sign_in, r#"{"message":"Access denied."}"#)
        .with_header("Set-Cookie", "connect.sid=s%3Aneu; Path=/");
    let s = vm(MockTransport::new()
        .route_response("auth/local", answer)
        .route("auth/me", 200, r#"{"id":1,"displayName":"Lena"}"#));
    s.set_engine(true);
    let own = SeerrAccess::new("https://media.example.de", "connect.sid=token", &[]);
    block_on(s.start_linked(
        SeerrMode::Manual,
        Some("https://media.example.de"),
        false,
        None,
        Some(own),
        || None,
    ));
    assert_eq!(s.info().phase, SetupPhase::Connected);
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    s
}

/// "Adresse ändern" next to a session that works asks for an address, whoever the person is, and ends nothing.
#[test]
fn the_form_next_to_a_session_that_works_disconnects_nothing() {
    let s = at_engine(200);
    assert!(s.edit_address());
    let info = s.info();
    assert_eq!(
        (info.phase, info.entry),
        (SetupPhase::NotConnected, SetupEntry::AskAddress)
    );
    assert_eq!(info.methods.len(), 3);
    assert!(!info.forget_session && !info.forget_server_config);
    assert_eq!(info.server_config, None);
    assert_eq!(s.link_info().state, LinkState::SignedIn);
}

/// Red: `perl -pi -e 's/if failed && self\.lock\(\)\.standing/if false/' crates/swiftly-vm/src/seerr_setup.rs`
#[test]
fn a_failed_sign_in_next_to_it_leaves_the_status_alone() {
    let s = at_engine(403);
    assert!(s.edit_address());
    for typed in ["seerr.example.de", "http://"] {
        block_on(s.sign_in(typed, &[], local()));
        let info = s.info();
        assert_eq!(info.phase, SetupPhase::Failed, "{typed}");
        assert!(info.error.is_some(), "{typed}");
        assert_eq!(info.entry, SetupEntry::AskAddress, "{typed}");
        assert_eq!(info.server_config, None, "{typed}");
        assert_eq!(s.link_info().state, LinkState::SignedIn, "{typed}");
    }
}

#[test]
fn a_sign_in_next_to_it_takes_over_until_it_is_disconnected() {
    let s = at_engine(200);
    assert!(s.edit_address());
    block_on(s.sign_in("seerr.example.de", &[], local()));
    assert_eq!(s.connection().unwrap().address, ADDRESS);
    let stored = s.info().server_config.unwrap();
    let stored = SeerrServerConfig::from_json(stored.as_bytes()).unwrap();
    assert!(stored.is_typed() && stored.address == ADDRESS);
    assert_eq!(s.link_info().state, LinkState::SignedIn);
    assert!(s.disconnect());
    assert_eq!(s.link_info().state, LinkState::Manual);
    // From here on it is the usual form again: a failure shows in the status.
    assert_eq!(s.info().entry, SetupEntry::KnownAddress);
}
