//! u7-2b: a public IP typed WITHOUT a scheme must never see a credential over plain http unless
//! the user said yes to the `InsecureServer` question. Walks the sign-in VM the way a shell does
//! and records every address an effect would reach.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use swiftly_l10n::Locale;
use swiftly_model::PublicSystemInfo;
use swiftly_net::{CertificateReason, ErrorKind, url_error};
use swiftly_settings::MemoryStore;
use swiftly_vm::{LoginEffect, LoginIntent, LoginScreen, LoginVm};

const PASSWORD: &str = "u7-2b-fixture-password";

const PUBLIC: &[&str] = &[
    "8.8.8.8",
    "203.0.113.5:8096",
    "1.2.3.4/jellyfin",
    "172.32.0.1:8096",
    "100.128.0.1",
    "169.253.0.1",
    "192.169.0.1:8920",
    "134744072",
    "2001:db8::1",
    "[2001:db8::1]:8096",
    "[::ffff:8.8.8.8]:8096",
    "media.example.com:8096",
];

const LOCAL: &[&str] = &[
    "192.168.1.20:8096",
    "10.0.0.2",
    "172.16.0.1:8096",
    "127.0.0.1:8096",
    "169.254.10.1",
    "100.64.0.1:8096",
    "[fd00::5]:8096",
    "fe80::1",
    "nas.local",
    "box.lan:8096",
    "nas",
];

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

/// What the "transport" would have seen over plain http.
fn http_traffic(effects: &[LoginEffect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            LoginEffect::CheckAddress { url, .. } | LoginEffect::Authenticate { url, .. }
                if url.starts_with("http://") =>
            {
                Some(url.clone())
            }
            _ => None,
        })
        .collect()
}

fn connect(vm: &mut LoginVm<MemoryStore>, typed: &str) -> Vec<LoginEffect> {
    vm.handle(LoginIntent::EditAddress(typed.into()));
    vm.handle(LoginIntent::Connect)
}

fn answer(
    vm: &mut LoginVm<MemoryStore>,
    effects: &[LoginEffect],
    result: Result<PublicSystemInfo, ErrorKind>,
) -> Vec<LoginEffect> {
    let Some(LoginEffect::CheckAddress { mark, .. }) = effects.first() else {
        panic!("no check to answer: {effects:?}")
    };
    vm.handle(LoginIntent::AddressChecked {
        mark: mark.clone(),
        result,
    })
}

fn sign_in(vm: &mut LoginVm<MemoryStore>) -> Vec<LoginEffect> {
    vm.handle(LoginIntent::EditUser("anna".into()));
    vm.handle(LoginIntent::EditPassword(PASSWORD.into()));
    vm.handle(LoginIntent::SignIn)
}

#[test]
fn a_public_address_without_a_scheme_never_reaches_http_before_the_answer() {
    for typed in PUBLIC {
        // 1) https answers: the credentials go to https.
        let mut vm = vm();
        let first = connect(&mut vm, typed);
        assert!(
            http_traffic(&first).is_empty(),
            "{typed}: first check over http: {first:?}"
        );
        assert!(
            matches!(first.first(), Some(LoginEffect::CheckAddress { url, .. }) if url.starts_with("https://")),
            "{typed}: {first:?}"
        );
        let after = answer(&mut vm, &first, Ok(info()));
        assert!(http_traffic(&after).is_empty(), "{typed}");
        let auth = sign_in(&mut vm);
        assert!(
            auth.iter().any(|e| matches!(e, LoginEffect::Authenticate { url, .. } if url.starts_with("https://"))),
            "{typed}: credentials did not go to https: {auth:?}"
        );
        assert!(
            http_traffic(&auth).is_empty(),
            "{typed}: credentials over http"
        );

        // 2) nothing listens on https: the question, and nothing over http whatever the shell sends.
        let mut vm = self::vm();
        let first = connect(&mut vm, typed);
        let after = answer(&mut vm, &first, Err(refused()));
        assert!(
            after.is_empty(),
            "{typed}: an effect before the answer: {after:?}"
        );
        assert_eq!(vm.part().screen, LoginScreen::InsecureServer, "{typed}");
        let mut seen = sign_in(&mut vm);
        seen.extend(vm.handle(LoginIntent::Connect));
        assert!(
            http_traffic(&seen).is_empty()
                && !seen
                    .iter()
                    .any(|e| matches!(e, LoginEffect::Authenticate { .. })),
            "{typed}: traffic while the question stands: {seen:?}"
        );
        // Cancel: still nothing.
        let cancelled = vm.handle(LoginIntent::AnswerInsecure(false));
        assert!(
            http_traffic(&cancelled).is_empty(),
            "{typed}: http after a cancel"
        );

        // 3) a certificate failure never leads to http at all.
        let mut vm = self::vm();
        let first = connect(&mut vm, typed);
        let after = answer(
            &mut vm,
            &first,
            Err(ErrorKind::Certificate(CertificateReason::NotTrusted)),
        );
        assert!(after.is_empty(), "{typed}: {after:?}");
        assert_ne!(vm.part().screen, LoginScreen::InsecureServer, "{typed}");
        assert!(
            vm.part().error.is_some(),
            "{typed}: a certificate failure shows its reason"
        );
    }
}

#[test]
fn only_the_allow_opens_http_for_a_public_address() {
    for typed in PUBLIC {
        let mut vm = vm();
        let first = connect(&mut vm, typed);
        answer(&mut vm, &first, Err(refused()));
        let allowed = vm.handle(LoginIntent::AnswerInsecure(true));
        assert_eq!(
            http_traffic(&allowed).len(),
            1,
            "{typed}: the allow starts one http check: {allowed:?}"
        );
    }
}

#[test]
fn a_local_address_without_a_scheme_still_signs_in_over_http_unasked() {
    for typed in LOCAL {
        let mut vm = vm();
        let first = connect(&mut vm, typed);
        assert_eq!(
            http_traffic(&first).len(),
            1,
            "{typed}: local starts on http: {first:?}"
        );
        answer(&mut vm, &first, Ok(info()));
        assert_ne!(vm.part().screen, LoginScreen::InsecureServer, "{typed}");
        let auth = sign_in(&mut vm);
        assert_eq!(http_traffic(&auth).len(), 1, "{typed}: {auth:?}");
    }
}

/// A server of the local network says its own address: a public one over http is asked about like a typed one.
#[test]
fn a_found_server_with_a_public_http_address_waits_for_the_answer() {
    let found = |address: &str| {
        let mut vm = vm();
        vm.handle(LoginIntent::Discovered(vec![
            swiftly_jellyfin::discovery::FoundServer {
                id: "a1".into(),
                name: "Wohnzimmer".into(),
                address: address.into(),
            },
        ]));
        let effects = vm.handle(LoginIntent::PickServer("a1".into()));
        (vm, effects)
    };
    let (mut vm, effects) = found("http://8.8.8.8:8096");
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(vm.part().screen, LoginScreen::InsecureServer);
    let mut yes = vm.handle(LoginIntent::AnswerInsecure(true));
    assert_eq!(http_traffic(&yes).len(), 1, "{yes:?}");
    yes = answer(&mut vm, &yes, Ok(info()));
    assert!(yes.is_empty());
    assert_eq!(vm.part().screen, LoginScreen::Credentials);

    let (mut vm, _) = found("http://8.8.8.8:8096");
    vm.handle(LoginIntent::AnswerInsecure(false));
    assert_eq!(vm.part().screen, LoginScreen::Address);
    let again = vm.handle(LoginIntent::Connect);
    assert!(http_traffic(&again).is_empty(), "after a no: {again:?}");

    let (vm, effects) = found("http://192.168.1.20:8096");
    assert_eq!(http_traffic(&effects).len(), 1, "{effects:?}");
    assert_ne!(vm.part().screen, LoginScreen::InsecureServer);
}
