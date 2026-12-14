//! u7-9: a sign-in over plain http to a host outside the local network needs the user's answer
//! first. Without a stored answer no credential byte may reach an http transport: the VM must not
//! even ask an http address, let alone hand a user name and password to one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use swiftly_l10n::Locale;
use swiftly_model::PublicSystemInfo;
use swiftly_net::{CertificateReason, ErrorKind, url_error};
use swiftly_settings::MemoryStore;
use swiftly_vm::{LoginEffect, LoginIntent, LoginScreen, LoginVm};

const PASSWORD: &str = "u7-9-fixture-password";

fn vm() -> LoginVm<MemoryStore> {
    LoginVm::new(MemoryStore::new(), Locale::parse("de"))
}

fn refused() -> ErrorKind {
    ErrorKind::Network {
        code: url_error::CANNOT_CONNECT_TO_HOST,
    }
}

fn info() -> PublicSystemInfo {
    serde_json::from_str(r#"{"ServerName":"Wohnzimmer","Version":"10.9.0"}"#).expect("info")
}

/// Every effect of a run, so the end of the test can say what the "transport" would have seen.
#[derive(Default)]
struct Wire {
    http_checks: Vec<String>,
    http_credentials: Vec<String>,
    https_checks: usize,
}

impl Wire {
    fn take(&mut self, effects: &[LoginEffect]) {
        for e in effects {
            match e {
                LoginEffect::CheckAddress { url, .. } if url.starts_with("http://") => {
                    self.http_checks.push(url.clone())
                }
                LoginEffect::CheckAddress { .. } => self.https_checks += 1,
                LoginEffect::Authenticate {
                    url,
                    user,
                    password,
                } if url.starts_with("http://") => {
                    self.http_credentials.push(format!("{user}:{password}"))
                }
                _ => {}
            }
        }
    }
}

fn first_check(vm: &mut LoginVm<MemoryStore>, wire: &mut Wire, typed: &str) -> LoginEffect {
    vm.handle(LoginIntent::EditAddress(typed.into()));
    let effects = vm.handle(LoginIntent::Connect);
    wire.take(&effects);
    effects.into_iter().next().expect("a check")
}

fn fail_first(
    vm: &mut LoginVm<MemoryStore>,
    wire: &mut Wire,
    e: &LoginEffect,
    err: ErrorKind,
) -> Vec<LoginEffect> {
    let LoginEffect::CheckAddress { mark, .. } = e else {
        panic!("not a check")
    };
    let out = vm.handle(LoginIntent::AddressChecked {
        mark: mark.clone(),
        result: Err(err),
    });
    wire.take(&out);
    out
}

#[test]
fn public_host_without_a_choice_asks_and_sends_nothing_over_http() {
    let (mut vm, mut wire) = (vm(), Wire::default());
    let check = first_check(&mut vm, &mut wire, "media.example.com");
    assert!(matches!(&check, LoginEffect::CheckAddress { url, .. } if url.starts_with("https://")));
    let out = fail_first(&mut vm, &mut wire, &check, refused());
    assert!(out.is_empty(), "no http check before the answer: {out:?}");
    assert_eq!(vm.part().screen, LoginScreen::InsecureServer);
    let prompt = vm
        .part()
        .insecure
        .clone()
        .expect("the prompt is core state");
    assert_eq!(prompt.host, "media.example.com");
    assert!(!prompt.question.is_empty() && !prompt.detail.contains("%@"));

    // Whatever the shell does while the question stands, credentials go nowhere.
    for intent in [
        LoginIntent::EditUser("anna".into()),
        LoginIntent::EditPassword(PASSWORD.into()),
        LoginIntent::SignIn,
        LoginIntent::Connect,
        LoginIntent::UseQuickConnect,
    ] {
        let out = vm.handle(intent);
        wire.take(&out);
        assert!(
            !out.iter()
                .any(|e| matches!(e, LoginEffect::Authenticate { .. })),
            "sign-in effect while the question stands: {out:?}"
        );
    }
    assert!(
        wire.http_checks.is_empty() && wire.http_credentials.is_empty(),
        "{:?}",
        wire.http_checks
    );
}

#[test]
fn allowing_tries_http_once_and_is_remembered_for_the_server() {
    let (mut vm, mut wire) = (vm(), Wire::default());
    let check = first_check(&mut vm, &mut wire, "media.example.com");
    fail_first(&mut vm, &mut wire, &check, refused());
    let out = vm.handle(LoginIntent::AnswerInsecure(true));
    wire.take(&out);
    assert_eq!(
        wire.http_checks,
        vec!["http://media.example.com".to_string()]
    );
    let Some(LoginEffect::CheckAddress { mark, .. }) = out.into_iter().next() else {
        panic!("no check")
    };
    vm.handle(LoginIntent::AddressChecked {
        mark,
        result: Ok(info()),
    });
    assert_eq!(vm.part().screen, LoginScreen::Credentials);

    // Next time: straight to http after the refused https, no question.
    vm.handle(LoginIntent::Back);
    let check = first_check(&mut vm, &mut wire, "media.example.com");
    let out = fail_first(&mut vm, &mut wire, &check, refused());
    assert_eq!(out.len(), 1);
    assert!(
        matches!(&out[0], LoginEffect::CheckAddress { url, .. } if url == "http://media.example.com"),
        "the effect is an http check of the same host: {out:?}"
    );
    assert_eq!(
        wire.http_checks.len(),
        2,
        "one http check per allowed try, no more"
    );
    assert_eq!(vm.part().screen, LoginScreen::Address);
}

#[test]
fn tls_and_certificate_errors_never_ask_and_never_reach_http() {
    for err in [
        ErrorKind::Certificate(CertificateReason::NotTrusted),
        ErrorKind::Network { code: -1200 },
        ErrorKind::Network {
            code: url_error::TIMED_OUT,
        },
    ] {
        let (mut vm, mut wire) = (vm(), Wire::default());
        let check = first_check(&mut vm, &mut wire, "media.example.com");
        let out = fail_first(&mut vm, &mut wire, &check, err);
        assert!(out.is_empty());
        assert_eq!(vm.part().screen, LoginScreen::Address);
        assert!(wire.http_checks.is_empty());
    }
}

/// Cancel is not an answer: it must never be stored, so the same address asks again. A cancel also
/// withdraws anything stored for that server (a stored `allow` is removed, see `choice_put`).
/// (The Linux proof found a permanent "decline" nobody can undo.)
#[test]
fn cancel_is_never_remembered_and_the_next_connect_asks_again() {
    let (mut vm, mut wire) = (vm(), Wire::default());
    let check = first_check(&mut vm, &mut wire, "media.example.com");
    fail_first(&mut vm, &mut wire, &check, refused());
    assert!(vm.handle(LoginIntent::AnswerInsecure(false)).is_empty());
    assert_eq!(vm.part().screen, LoginScreen::Address);
    assert!(
        vm.part().insecure.is_none(),
        "the prompt is cleared after a cancel"
    );
    assert!(
        vm.part().error.is_some(),
        "the connection error is shown after a cancel"
    );

    let check = first_check(&mut vm, &mut wire, "media.example.com");
    let out = fail_first(&mut vm, &mut wire, &check, refused());
    assert!(out.is_empty(), "no http check before an answer: {out:?}");
    assert_eq!(
        vm.part().screen,
        LoginScreen::InsecureServer,
        "asked again after a cancel"
    );
    assert!(wire.http_checks.is_empty());
}

#[test]
fn choice_store_keeps_no_decline() {
    use swiftly_net::InsecureChoice;
    let raw = swiftly_vm::choice_put("", "https://a.example.com", InsecureChoice::Allow);
    let raw = swiftly_vm::choice_put(&raw, "https://a.example.com", InsecureChoice::Decline);
    assert_eq!(
        swiftly_vm::choice_get(&raw, "https://a.example.com"),
        None,
        "a cancel also withdraws nothing stored as decline"
    );
    let raw = swiftly_vm::choice_put("", "https://b.example.com", InsecureChoice::Decline);
    assert_eq!(swiftly_vm::choice_get(&raw, "https://b.example.com"), None);
    assert_eq!(
        swiftly_vm::choice_get(r#"{"b.example.com":"decline"}"#, "https://b.example.com"),
        None,
        "an old stored decline is ignored"
    );
}

/// The stored JSON itself (not what `choice_get` makes of it) never holds "decline", whatever
/// sequence of answers went in; a cancel on an empty store leaves it `{}`.
#[test]
fn raw_store_never_contains_decline() {
    use swiftly_net::InsecureChoice::{Allow, Decline};
    let urls = [
        "https://a.example.com",
        "https://b.example.com:8096",
        "http://a.example.com",
    ];
    let answers = [Allow, Decline];
    for first in answers {
        for second in answers {
            for third in answers {
                let mut raw = String::new();
                for (url, choice) in urls.iter().zip([first, second, third]) {
                    raw = swiftly_vm::choice_put(&raw, url, choice);
                    assert!(
                        !raw.contains("decline"),
                        "stored decline after {choice:?} on {url}: {raw}"
                    );
                }
            }
        }
    }
    assert_eq!(
        swiftly_vm::choice_put("", "https://b.example.com", Decline),
        "{}",
        "a cancel on an empty store stores nothing"
    );
}

/// A cancel for server B must leave server A's stored `allow` untouched.
#[test]
fn cancel_on_server_b_leaves_the_allow_of_server_a() {
    use swiftly_net::InsecureChoice::{Allow, Decline};
    let raw = swiftly_vm::choice_put("", "https://a.example.com", Allow);
    let raw = swiftly_vm::choice_put(&raw, "https://b.example.com", Decline);
    assert_eq!(
        swiftly_vm::choice_get(&raw, "https://a.example.com"),
        Some(Allow),
        "{raw}"
    );
    assert!(raw.contains("a.example.com"), "{raw}");
}

/// A server is host AND port: the same port on another host, and the same host on another port, are other servers.
#[test]
fn same_port_on_another_host_is_another_server() {
    use swiftly_net::InsecureChoice::Allow;
    let raw = swiftly_vm::choice_put("", "http://a.example.com:8096", Allow);
    assert_eq!(
        swiftly_vm::choice_get(&raw, "http://a.example.com:8096/x"),
        Some(Allow)
    );
    assert_eq!(
        swiftly_vm::choice_get(&raw, "http://b.example.com:8096"),
        None,
        "other host, same port"
    );
    assert_eq!(
        swiftly_vm::choice_get(&raw, "http://a.example.com:9"),
        None,
        "same host, other port"
    );
}

/// A "decline" stored by an older version is ignored by the login itself: the question is asked
/// again and nothing goes over http.
#[test]
fn an_old_stored_decline_in_the_settings_still_asks() {
    use swiftly_settings::{KeyValueStore, Value};
    let store = MemoryStore::new();
    store
        .set(
            "unsichereServer",
            Value::Str(r#"{"media.example.com":"decline"}"#.to_owned()),
        )
        .unwrap();
    let (mut vm, mut wire) = (LoginVm::new(store, Locale::parse("de")), Wire::default());
    let check = first_check(&mut vm, &mut wire, "media.example.com");
    let out = fail_first(&mut vm, &mut wire, &check, refused());
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(
        vm.part().screen,
        LoginScreen::InsecureServer,
        "an old decline does not end the check"
    );
    assert!(wire.http_checks.is_empty());
}

/// A local-network host (no TLS listener expected) is checked over http at once: no https try, no
/// question, and a refusal there ends the check with the error (nowhere further to go).
#[test]
fn local_host_without_a_tls_listener_goes_to_http_at_once() {
    let (mut vm, mut wire) = (vm(), Wire::default());
    let check = first_check(&mut vm, &mut wire, "192.168.1.5:8096");
    assert_eq!(
        wire.http_checks,
        vec!["http://192.168.1.5:8096".to_string()]
    );
    assert_eq!(wire.https_checks, 0, "no https try on the local network");
    assert_eq!(vm.part().screen, LoginScreen::Address);
    assert!(
        vm.part().insecure.is_none(),
        "no question on the local network"
    );
    let out = fail_first(&mut vm, &mut wire, &check, refused());
    assert!(out.is_empty(), "{out:?}");
    assert!(vm.part().insecure.is_none() && vm.part().error.is_some() && !vm.part().working);
}

/// A TLS or certificate error on a local-network host never falls back to http either: the user
/// typed https, and a failed certificate is not "no TLS listener".
#[test]
fn local_host_with_a_tls_error_never_falls_back_to_http() {
    for typed in ["https://192.168.1.5:8920", "192.168.1.5:8920"] {
        for err in [
            ErrorKind::Certificate(CertificateReason::NotTrusted),
            ErrorKind::Network { code: -1200 },
        ] {
            let (mut vm, mut wire) = (vm(), Wire::default());
            let check = first_check(&mut vm, &mut wire, typed);
            let first_was_http = !wire.http_checks.is_empty();
            let out = fail_first(&mut vm, &mut wire, &check, err);
            assert!(out.is_empty(), "{typed}: {out:?}");
            assert_eq!(vm.part().screen, LoginScreen::Address);
            assert!(vm.part().insecure.is_none() && vm.part().error.is_some());
            // Only the first, typed-scheme check may exist; no second one over http.
            assert_eq!(
                wire.http_checks.len(),
                usize::from(first_was_http),
                "{typed}"
            );
        }
    }
}

/// Through the VM: a cancel on server B leaves the stored `allow` of server A (A still goes to http
/// without a question, B asks again).
#[test]
fn vm_cancel_on_server_b_keeps_the_allow_of_server_a() {
    let (mut vm, mut wire) = (vm(), Wire::default());
    let a = first_check(&mut vm, &mut wire, "a.example.com");
    fail_first(&mut vm, &mut wire, &a, refused());
    let out = vm.handle(LoginIntent::AnswerInsecure(true));
    assert_eq!(out.len(), 1, "the allow checks http: {out:?}");
    vm.handle(LoginIntent::Back);

    let b = first_check(&mut vm, &mut wire, "b.example.com");
    fail_first(&mut vm, &mut wire, &b, refused());
    assert_eq!(vm.part().screen, LoginScreen::InsecureServer);
    assert!(vm.handle(LoginIntent::AnswerInsecure(false)).is_empty());

    let a = first_check(&mut vm, &mut wire, "a.example.com");
    let out = fail_first(&mut vm, &mut wire, &a, refused());
    assert!(
        matches!(&out[..], [LoginEffect::CheckAddress { url, .. }] if url == "http://a.example.com"),
        "A is still allowed after B was cancelled: {out:?}"
    );
    let b = first_check(&mut vm, &mut wire, "b.example.com");
    assert!(fail_first(&mut vm, &mut wire, &b, refused()).is_empty());
    assert_eq!(
        vm.part().screen,
        LoginScreen::InsecureServer,
        "B asks again"
    );
}
