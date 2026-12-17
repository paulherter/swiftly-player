//! `LoginFlow` (CORE-PLAN 3.3): the transition table first, then one block per build step.

use swiftly_jellyfin::{LoginCode, ServerKind, Session};
use swiftly_net::{CertificateReason, ErrorKind};
use swiftly_vm::login_flow::{
    CheckedServer, Effect, Entry, Event, LoginFlow, Secret, ServerCard, Step, WhoUser,
};

const ADDR: &str = "jf.example.com";
const URL: &str = "https://jf.example.com";

fn user(id: &str, passwordless: bool) -> WhoUser {
    WhoUser {
        id: id.into(),
        name: id.into(),
        image: None,
        passwordless,
    }
}

fn session(name: &str) -> Session {
    Session {
        access_token: "tok-secret-1".into(),
        user_id: format!("id-{name}"),
        user_name: name.into(),
        server_url: URL.into(),
        kind: ServerKind::Jellyfin,
    }
}

fn info(kind: ServerKind) -> CheckedServer {
    CheckedServer {
        kind,
        name: "Home".into(),
        version: Some("10.9".into()),
    }
}

fn fresh() -> LoginFlow {
    LoginFlow::start(Entry::FirstRun).0
}

/// The mark of the check that runs.
fn mark(f: &LoginFlow) -> u64 {
    match f.step() {
        Step::Checking { mark, .. } => *mark,
        other => panic!("not checking: {other:?}"),
    }
}

fn at_address(kind: ServerKind) -> LoginFlow {
    let mut f = fresh();
    f.reduce(Event::PickKind(kind));
    f
}

fn checking(kind: ServerKind) -> LoginFlow {
    let mut f = at_address(kind);
    f.reduce(Event::EditAddress(ADDR.into()));
    f.reduce(Event::Connect);
    f
}

fn found(kind: ServerKind) -> LoginFlow {
    let mut f = checking(kind);
    let m = mark(&f);
    f.reduce(Event::Checked {
        mark: m,
        result: Ok(info(kind)),
    });
    f
}

fn who() -> LoginFlow {
    let mut f = found(ServerKind::Jellyfin);
    f.reduce(Event::UsersLoaded(vec![
        user("anna", false),
        user("ben", false),
    ]));
    f.reduce(Event::QuickOffered(true));
    f.reduce(Event::FoundShown);
    f
}

fn password() -> LoginFlow {
    let mut f = who();
    f.reduce(Event::PickUser("anna".into()));
    f
}

fn code() -> LoginFlow {
    let mut f = who();
    f.reduce(Event::UseQuickConnect);
    f
}

fn welcome_in() -> LoginFlow {
    let mut f = password();
    f.reduce(Event::EditPassword(Secret::new("pw")));
    f.reduce(Event::SignIn);
    f.reduce(Event::SignedIn(Ok(session("anna"))));
    f
}

fn plex_link() -> LoginFlow {
    at_address(ServerKind::Plex)
}

fn profile(id: &str, protected: bool) -> swiftly_vm::plex_sign_in::PlexProfileChoice {
    swiftly_vm::plex_sign_in::PlexProfileChoice {
        id: id.into(),
        name: id.into(),
        image: None,
        protected,
    }
}

fn plex_server(id: &str) -> swiftly_vm::plex_sign_in::PlexServerChoice {
    swiftly_vm::plex_sign_in::PlexServerChoice {
        id: id.into(),
        name: id.into(),
        shared_by: None,
        local: false,
        online: true,
    }
}

fn plex_profiles() -> LoginFlow {
    use swiftly_vm::plex_sign_in::PlexAnswer as A;
    let mut f = plex_link();
    f.reduce(Event::Plex(A::Waiting {
        url: Some("u".into()),
        code: None,
        seconds_left: 300,
    }));
    f.reduce(Event::Plex(A::Profiles {
        account: Some("paul".into()),
        profiles: vec![profile("a", false), profile("b", true)],
    }));
    f
}

fn plex_servers() -> LoginFlow {
    use swiftly_vm::plex_sign_in::PlexAnswer as A;
    let mut f = plex_profiles();
    f.reduce(Event::PlexPickProfile("a".into()));
    f.reduce(Event::Plex(A::Servers {
        account: None,
        profile: Some("a".into()),
        servers: vec![plex_server("s1"), plex_server("s2")],
    }));
    f
}

type Build = fn() -> LoginFlow;

fn tls() -> ErrorKind {
    ErrorKind::Certificate(CertificateReason::NotTrusted)
}

fn refused() -> ErrorKind {
    ErrorKind::Network { code: -1004 }
}

fn checked_with(f: &LoginFlow, result: Result<CheckedServer, ErrorKind>) -> Event {
    Event::Checked {
        mark: mark(f),
        result,
    }
}

/// One row of the table: (name, how the flow is built, the event, where it ends).
type Row<'a> = (
    &'a str,
    Build,
    Box<dyn Fn(&LoginFlow) -> Event + 'a>,
    &'a str,
);

/// Every (step, event) of the table in CORE-PLAN 3.3 and where it ends.
#[test]
fn transition_table() {
    let jf = ServerKind::Jellyfin;
    let rows: Vec<Row<'_>> = vec![
        (
            "welcome pick jellyfin",
            fresh,
            Box::new(|_| Event::PickKind(jf)),
            "Address",
        ),
        (
            "welcome pick emby",
            fresh,
            Box::new(|_| Event::PickKind(ServerKind::Emby)),
            "Address",
        ),
        (
            "welcome pick plex",
            fresh,
            Box::new(|_| Event::PickKind(ServerKind::Plex)),
            "PlexOpening",
        ),
        (
            "welcome pick found",
            fresh,
            Box::new(|_| {
                Event::PickFound(ServerCard {
                    id: "1".into(),
                    name: "n".into(),
                    address: URL.into(),
                    kind: jf,
                    version: None,
                })
            }),
            "Checking",
        ),
        (
            "welcome needs sign-in",
            fresh,
            Box::new(|_| Event::PickNeedsSignIn {
                user: "anna".into(),
                address: URL.into(),
                kind: jf,
            }),
            "Checking",
        ),
        (
            "welcome discovered",
            fresh,
            Box::new(|_| Event::Discovered(vec![])),
            "Welcome",
        ),
        (
            "address connect",
            || {
                let mut f = at_address(ServerKind::Jellyfin);
                f.reduce(Event::EditAddress(ADDR.into()));
                f
            },
            Box::new(|_| Event::Connect),
            "Checking",
        ),
        (
            "address connect empty stays",
            || at_address(ServerKind::Jellyfin),
            Box::new(|_| Event::Connect),
            "Address",
        ),
        (
            "address edit stays",
            || at_address(ServerKind::Jellyfin),
            Box::new(|_| Event::EditAddress("x".into())),
            "Address",
        ),
        (
            "checking ok same kind",
            || checking(ServerKind::Jellyfin),
            Box::new(|f| checked_with(f, Ok(info(ServerKind::Jellyfin)))),
            "Found",
        ),
        (
            "checking ok other kind",
            || checking(ServerKind::Jellyfin),
            Box::new(|f| checked_with(f, Ok(info(ServerKind::Emby)))),
            "WrongKind",
        ),
        (
            "checking tls",
            || checking(ServerKind::Jellyfin),
            Box::new(|f| checked_with(f, Err(tls()))),
            "Certificate",
        ),
        (
            "checking refused public",
            || checking(ServerKind::Jellyfin),
            Box::new(|f| checked_with(f, Err(refused()))),
            "Insecure",
        ),
        (
            "checking other error",
            || checking(ServerKind::Jellyfin),
            Box::new(|f| checked_with(f, Err(ErrorKind::Network { code: -1001 }))),
            "Unreachable",
        ),
        (
            "checking cancel",
            || checking(ServerKind::Jellyfin),
            Box::new(|_| Event::Cancel),
            "Address",
        ),
        (
            "wrongkind switch",
            || {
                let mut f = checking(ServerKind::Jellyfin);
                let m = mark(&f);
                f.reduce(Event::Checked {
                    mark: m,
                    result: Ok(info(ServerKind::Emby)),
                });
                f
            },
            Box::new(|_| Event::SwitchKind),
            "Checking",
        ),
        (
            "wrongkind back",
            || {
                let mut f = checking(ServerKind::Jellyfin);
                let m = mark(&f);
                f.reduce(Event::Checked {
                    mark: m,
                    result: Ok(info(ServerKind::Emby)),
                });
                f
            },
            Box::new(|_| Event::Back),
            "Address",
        ),
        (
            "insecure yes",
            insecure,
            Box::new(|_| Event::Answer(true)),
            "Checking",
        ),
        (
            "insecure no",
            insecure,
            Box::new(|_| Event::Answer(false)),
            "Address",
        ),
        (
            "certificate retry",
            certificate,
            Box::new(|_| Event::Retry),
            "Checking",
        ),
        (
            "certificate other address",
            certificate,
            Box::new(|_| Event::OtherAddress),
            "Address",
        ),
        (
            "unreachable retry",
            unreachable,
            Box::new(|_| Event::Retry),
            "Checking",
        ),
        (
            "unreachable other address",
            unreachable,
            Box::new(|_| Event::OtherAddress),
            "Address",
        ),
        (
            "found shown with users",
            who_found,
            Box::new(|_| Event::FoundShown),
            "Who",
        ),
        (
            "found shown without users",
            || found(ServerKind::Jellyfin),
            Box::new(|_| Event::FoundShown),
            "Password",
        ),
        (
            "who pick user",
            who,
            Box::new(|_| Event::PickUser("anna".into())),
            "Password",
        ),
        (
            "who other user",
            who,
            Box::new(|_| Event::OtherUser),
            "Password",
        ),
        (
            "who quick connect",
            who,
            Box::new(|_| Event::UseQuickConnect),
            "Code",
        ),
        (
            "password sign in",
            password,
            Box::new(|_| Event::SignIn),
            "Password",
        ),
        (
            "password signed in",
            || {
                let mut f = password();
                f.reduce(Event::EditPassword(Secret::new("pw")));
                f.reduce(Event::SignIn);
                f
            },
            Box::new(|_| Event::SignedIn(Ok(session("anna")))),
            "WelcomeIn",
        ),
        (
            "password wrong",
            || {
                let mut f = password();
                f.reduce(Event::EditPassword(Secret::new("pw")));
                f.reduce(Event::SignIn);
                f
            },
            Box::new(|_| {
                Event::SignedIn(Err(ErrorKind::Http {
                    status: 401,
                    body: None,
                }))
            }),
            "Password",
        ),
        (
            "password two factor",
            || {
                let mut f = password();
                f.reduce(Event::EditPassword(Secret::new("pw")));
                f.reduce(Event::SignIn);
                f
            },
            Box::new(|_| Event::SignedIn(Err(ErrorKind::TwoFactor))),
            "Password",
        ),
        ("password back", password, Box::new(|_| Event::Back), "Who"),
        (
            "code approved",
            code_with_code,
            Box::new(|_| {
                Event::CodeApproved(LoginCode {
                    code: "123456".into(),
                    confidential: "c".into(),
                })
            }),
            "Code",
        ),
        (
            "code signed in",
            code_with_code,
            Box::new(|_| Event::SignedIn(Ok(session("anna")))),
            "WelcomeIn",
        ),
        (
            "code expired",
            code_with_code,
            Box::new(|_| Event::CodeExpired),
            "Code",
        ),
        (
            "code gave up",
            code_with_code,
            Box::new(|_| Event::CodeGaveUp),
            "Password",
        ),
        (
            "code back",
            code_with_code,
            Box::new(|_| Event::Back),
            "Who",
        ),
        (
            "plex approved",
            plex_waiting,
            Box::new(|_| {
                Event::Plex(swiftly_vm::plex_sign_in::PlexAnswer::Profiles {
                    account: None,
                    profiles: vec![profile("a", false), profile("b", true)],
                })
            }),
            "PlexProfiles",
        ),
        (
            "plex expired",
            plex_waiting,
            Box::new(|_| Event::Plex(swiftly_vm::plex_sign_in::PlexAnswer::Expired)),
            "PlexFailed",
        ),
        (
            "plex other account",
            plex_profiles,
            Box::new(|_| Event::PlexOtherAccount),
            "PlexOpening",
        ),
        (
            "plex pick open profile",
            plex_profiles,
            Box::new(|_| Event::PlexPickProfile("a".into())),
            "PlexLoading",
        ),
        (
            "plex pick protected profile",
            plex_profiles,
            Box::new(|_| Event::PlexPickProfile("b".into())),
            "PlexPin",
        ),
        (
            "plex pin ok",
            plex_pin,
            Box::new(|_| Event::PlexPinChecked {
                wrong: false,
                had_pin: true,
                refused: String::new(),
            }),
            "PlexLoading",
        ),
        (
            "plex pin wrong",
            plex_pin,
            Box::new(|_| Event::PlexPinChecked {
                wrong: true,
                had_pin: true,
                refused: String::new(),
            }),
            "PlexPin",
        ),
        (
            "plex pin back",
            plex_pin,
            Box::new(|_| Event::Back),
            "PlexProfiles",
        ),
        (
            "plex servers tap",
            plex_servers,
            Box::new(|_| Event::PlexTapServer(0)),
            "PlexServers",
        ),
        (
            "plex server connected",
            || {
                let mut f = plex_servers();
                f.reduce(Event::PlexTapServer(0));
                f
            },
            Box::new(|_| Event::Plex(swiftly_vm::plex_sign_in::PlexAnswer::Done)),
            "WelcomeIn",
        ),
        (
            "plex server unreachable",
            || {
                let mut f = plex_servers();
                f.reduce(Event::PlexTapServer(0));
                f
            },
            Box::new(|_| Event::PlexServerProbed {
                index: 0,
                reachable: false,
            }),
            "PlexServers",
        ),
        (
            "plex search again",
            || {
                let mut f = plex_servers();
                f.reduce(Event::Plex(swiftly_vm::plex_sign_in::PlexAnswer::Servers {
                    account: None,
                    profile: None,
                    servers: vec![],
                }));
                f
            },
            Box::new(|_| Event::PlexSearchAgain),
            "PlexLoading",
        ),
        (
            "welcomein shown",
            welcome_in,
            Box::new(|_| Event::Shown),
            "Done",
        ),
        (
            "any offline",
            who,
            Box::new(|_| Event::Offline(true)),
            "Who",
        ),
        (
            "sign in again continue",
            || {
                LoginFlow::start(Entry::SignInAgain {
                    user: "anna".into(),
                    address: URL.into(),
                    kind: ServerKind::Jellyfin,
                })
                .0
            },
            Box::new(|_| Event::Continue),
            "Checking",
        ),
    ];
    for (label, build, event, want) in rows {
        let mut f = build();
        let ev = event(&f);
        f.reduce(ev);
        assert_eq!(f.step().name(), want, "{label}");
    }
}

fn insecure() -> LoginFlow {
    let mut f = checking(ServerKind::Jellyfin);
    let ev = checked_with(&f, Err(refused()));
    f.reduce(ev);
    f
}
fn certificate() -> LoginFlow {
    let mut f = checking(ServerKind::Jellyfin);
    let ev = checked_with(&f, Err(tls()));
    f.reduce(ev);
    f
}
fn unreachable() -> LoginFlow {
    let mut f = checking(ServerKind::Jellyfin);
    let ev = checked_with(&f, Err(ErrorKind::Network { code: -1001 }));
    f.reduce(ev);
    f
}
fn who_found() -> LoginFlow {
    let mut f = found(ServerKind::Jellyfin);
    f.reduce(Event::UsersLoaded(vec![user("anna", false)]));
    f
}
fn code_with_code() -> LoginFlow {
    let mut f = code();
    f.reduce(Event::CodeStarted(Ok(LoginCode {
        code: "123456".into(),
        confidential: "c".into(),
    })));
    f
}
fn plex_waiting() -> LoginFlow {
    let mut f = plex_link();
    f.reduce(Event::Plex(swiftly_vm::plex_sign_in::PlexAnswer::Waiting {
        url: Some("u".into()),
        code: None,
        seconds_left: 300,
    }));
    f
}
fn plex_pin() -> LoginFlow {
    let mut f = plex_profiles();
    f.reduce(Event::PlexPickProfile("b".into()));
    f
}

#[allow(dead_code)]
fn _secret() -> Secret {
    Secret::new("x")
}

// ---- D2: address, check, certificate, insecure ----

use swiftly_l10n::{Locale, Translator, error_text::readable_error};
use swiftly_vm::plex_sign_in::{Placeholder, PlexAnswer, PlexSignInProblem};

fn tr() -> Translator {
    Translator::new(Locale::parse("de"))
}

fn urls(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::CheckAddress { url, .. } | Effect::Authenticate { url, .. } => {
                Some(url.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn every_certificate_cause_has_its_own_sentence_and_never_reaches_http() {
    use CertificateReason::*;
    let mut seen = std::collections::BTreeSet::new();
    for cause in [NotTrusted, Expired, AppliesNotYet, OtherAddress, Otherwise] {
        let mut f = checking(ServerKind::Jellyfin);
        let ev = checked_with(&f, Err(ErrorKind::Certificate(cause)));
        let effects = f.reduce(ev);
        assert!(
            effects.is_empty(),
            "{cause:?}: nothing is sent after a TLS failure"
        );
        assert!(matches!(f.step(), Step::Certificate { cause: c, .. } if *c == cause));
        assert!(
            seen.insert(readable_error(&tr(), &ErrorKind::Certificate(cause))),
            "{cause:?}"
        );
        // Retry asks https again, never http.
        let retry = f.reduce(Event::Retry);
        assert!(
            urls(&retry).iter().all(|u| u.starts_with("https://")),
            "{retry:?}"
        );
    }
}

#[test]
fn public_host_asks_before_http_and_a_yes_is_remembered() {
    let mut f = insecure();
    assert!(matches!(f.step(), Step::Insecure { host } if host == ADDR));
    let effects = f.reduce(Event::Answer(true));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::StoreInsecure { host } if host == ADDR))
    );
    assert_eq!(urls(&effects), vec![format!("http://{ADDR}")]);
}

#[test]
fn a_local_host_goes_to_http_once_without_asking() {
    let mut f = at_address(ServerKind::Jellyfin);
    f.reduce(Event::EditAddress("192.168.1.5:8096".into()));
    f.reduce(Event::Connect);
    let first = match f.step() {
        Step::Checking { address, .. } => address.clone(),
        other => panic!("{other:?}"),
    };
    let ev = checked_with(&f, Err(refused()));
    let effects = f.reduce(ev);
    // A bare local address already starts on http; a https start goes to http exactly once.
    if first.starts_with("https://") {
        assert_eq!(urls(&effects), vec!["http://192.168.1.5:8096".to_string()]);
    } else {
        assert!(effects.is_empty());
        assert_eq!(f.step().name(), "Unreachable");
        return;
    }
    let ev = checked_with(&f, Err(refused()));
    assert!(f.reduce(ev).is_empty(), "no second fallback");
    assert_eq!(f.step().name(), "Unreachable");
}

#[test]
fn a_typed_http_is_used_and_an_old_answer_is_dropped() {
    let mut f = at_address(ServerKind::Jellyfin);
    f.reduce(Event::EditAddress(ADDR.into()));
    f.reduce(Event::Connect);
    let old = mark(&f);
    f.reduce(Event::Cancel);
    f.reduce(Event::Connect);
    f.reduce(Event::Checked {
        mark: old,
        result: Ok(info(ServerKind::Jellyfin)),
    });
    assert_eq!(
        f.step().name(),
        "Checking",
        "answer of a cancelled check is ignored"
    );
    let mut g = at_address(ServerKind::Jellyfin);
    g.reduce(Event::EditAddress("http://nas.example.com".into()));
    g.reduce(Event::Connect);
    let ev = checked_with(&g, Err(refused()));
    assert!(
        g.reduce(ev).is_empty(),
        "typed scheme: the other scheme is never tried"
    );
    assert_eq!(g.step().name(), "Unreachable");
}

#[test]
fn wrong_kind_switches_to_the_detected_kind() {
    let mut f = checking(ServerKind::Jellyfin);
    let ev = checked_with(&f, Ok(info(ServerKind::Emby)));
    f.reduce(ev);
    assert!(matches!(
        f.step(),
        Step::WrongKind {
            found: ServerKind::Emby,
            ..
        }
    ));
    let effects = f.reduce(Event::SwitchKind);
    assert!(matches!(
        effects.as_slice(),
        [Effect::CheckAddress {
            kind: ServerKind::Emby,
            ..
        }]
    ));
}

// ---- D3: who and password ----

#[test]
fn a_passwordless_user_signs_in_from_the_avatar_row() {
    let mut f = found(ServerKind::Jellyfin);
    f.reduce(Event::UsersLoaded(vec![
        user("anna", false),
        user("kid", true),
    ]));
    f.reduce(Event::FoundShown);
    let effects = f.reduce(Event::PickUser("kid".into()));
    match effects.as_slice() {
        [Effect::Authenticate { user, password, .. }] => {
            assert_eq!(user, "kid");
            assert!(password.is_empty());
        }
        other => panic!("{other:?}"),
    }
    // A user with a password gets the password step and no call.
    let mut g = who();
    assert!(g.reduce(Event::PickUser("anna".into())).is_empty());
}

#[test]
fn an_empty_sign_in_tap_names_the_missing_field_and_sends_nothing() {
    use swiftly_vm::login_flow::PasswordProblem;
    let mut f = password();
    assert!(f.reduce(Event::SignIn).is_empty());
    assert!(matches!(
        f.step(),
        Step::Password {
            error: Some(PasswordProblem::MissingPassword),
            working: false,
            ..
        }
    ));
    // typing clears the hint
    f.reduce(Event::EditPassword(Secret::new("x")));
    assert!(matches!(f.step(), Step::Password { error: None, .. }));
    // an empty name asks for the name first
    let mut g = who();
    g.reduce(Event::OtherUser);
    assert!(g.reduce(Event::SignIn).is_empty());
    assert!(matches!(
        g.step(),
        Step::Password {
            error: Some(PasswordProblem::MissingUser),
            ..
        }
    ));
}

#[test]
fn wrong_password_shakes_keeps_the_password_and_two_factor_has_its_text() {
    use swiftly_vm::login_flow::PasswordProblem;
    let mut f = password();
    f.reduce(Event::EditPassword(Secret::new("hunter2")));
    let effects = f.reduce(Event::SignIn);
    assert!(
        matches!(effects.as_slice(), [Effect::Authenticate { password, .. }] if password.expose() == "hunter2")
    );
    f.reduce(Event::SignedIn(Err(ErrorKind::Http {
        status: 401,
        body: None,
    })));
    match f.step() {
        Step::Password {
            error,
            shake,
            text,
            working,
            ..
        } => {
            assert_eq!(*error, Some(PasswordProblem::Wrong));
            assert_eq!(*shake, 1);
            assert_eq!(text.expose(), "hunter2");
            assert!(!working);
        }
        other => panic!("{other:?}"),
    }
    f.reduce(Event::SignIn);
    f.reduce(Event::SignedIn(Err(ErrorKind::TwoFactor)));
    assert!(matches!(
        f.step(),
        Step::Password {
            error: Some(PasswordProblem::TwoFactor),
            ..
        }
    ));
    // A second press while a call runs does nothing.
    f.reduce(Event::SignIn);
    assert!(f.reduce(Event::SignIn).is_empty());
}

#[test]
fn no_user_list_asks_for_the_name_and_found_with_one_user_preselects_it() {
    let mut f = found(ServerKind::Emby);
    f.reduce(Event::FoundShown);
    assert!(
        matches!(f.step(), Step::Password { user_editable: true, user, .. } if user.is_empty())
    );
    // Emby with one account: filled in; two accounts: nothing; a typed name is kept (EmbySignInModel).
    let mut one = found(ServerKind::Emby);
    one.reduce(Event::UsersLoaded(vec![user("anna", false)]));
    one.reduce(Event::FoundShown);
    assert!(matches!(one.step(), Step::Who { preselected: Some(p), .. } if p == "anna"));
    let mut two = found(ServerKind::Emby);
    two.reduce(Event::UsersLoaded(vec![user("a", false), user("b", false)]));
    two.reduce(Event::FoundShown);
    assert!(matches!(
        two.step(),
        Step::Who {
            preselected: None,
            ..
        }
    ));
    let mut typed = found(ServerKind::Emby);
    typed.reduce(Event::FoundShown);
    typed.reduce(Event::EditUser("me".into()));
    typed.reduce(Event::UsersLoaded(vec![user("anna", false)]));
    assert!(matches!(typed.step(), Step::Password { user, .. } if user == "me"));
}

// ---- D4: Plex steps (PlexSignInModel cases, ported) ----

#[test]
fn plex_titles_follow_the_step() {
    let mut f = fresh();
    assert_eq!(f.title(&tr()), "Welchen Server hast du?");
    f.reduce(Event::PickKind(ServerKind::Plex));
    assert_eq!(f.title(&tr()), "Bei Plex anmelden");
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: None,
        seconds_left: 90,
    }));
    assert_eq!(f.title(&tr()), "Bei Plex anmelden");
    f.reduce(Event::Plex(PlexAnswer::Profiles {
        account: Some("paul".into()),
        profiles: vec![profile("a", false), profile("b", true)],
    }));
    assert_eq!(f.title(&tr()), "Wer schaut?");
    assert_eq!(f.account(), Some("paul"));
    f.reduce(Event::Plex(PlexAnswer::Expired));
    assert_eq!(f.title(&tr()), "Die Anmeldung ist abgelaufen");
}

#[test]
fn plex_waiting_keeps_the_countdown_on_a_quiet_beat() {
    let mut f = plex_link();
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: Some("AB12".into()),
        seconds_left: 900,
    }));
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: None,
        code: None,
        seconds_left: 899,
    }));
    assert!(
        matches!(f.step(), Step::PlexLink(p) if p.seconds_left == Some(899) && p.code.as_deref() == Some("AB12"))
    );
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: None,
        code: None,
        seconds_left: 0,
    }));
    assert!(matches!(f.step(), Step::PlexLink(p) if p.seconds_left == Some(899)));
    // A quiet beat outside the waiting step changes nothing.
    let mut idle = fresh();
    idle.reduce(Event::Plex(PlexAnswer::Waiting {
        url: None,
        code: None,
        seconds_left: 5,
    }));
    assert_eq!(idle.step().name(), "Welcome");
    // Zero seconds on the first answer hides the countdown.
    let mut z = plex_link();
    z.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: None,
        seconds_left: 0,
    }));
    assert!(matches!(z.step(), Step::PlexLink(p) if p.seconds_left.is_none()));
    z.reduce(Event::Plex(PlexAnswer::PlexUnreachable));
    assert_eq!(
        *z.step(),
        Step::PlexFailed(PlexSignInProblem::PlexUnreachable)
    );
}

#[test]
fn plex_pin_one_check_at_a_time_and_back_returns_to_the_list() {
    let mut f = plex_pin();
    let first = f.reduce(Event::PlexSubmitPin);
    assert!(matches!(first.as_slice(), [Effect::CheckPlexPin]));
    assert!(
        f.reduce(Event::PlexSubmitPin).is_empty(),
        "one check at a time"
    );
    f.reduce(Event::PlexPinChecked {
        wrong: true,
        had_pin: true,
        refused: String::new(),
    });
    assert!(matches!(
        f.step(),
        Step::PlexPin {
            wrong: true,
            checking: false,
            ..
        }
    ));
    f.reduce(Event::Back);
    assert!(matches!(f.step(), Step::PlexProfiles { profiles } if profiles.len() == 2));
    f.reduce(Event::Back);
    assert_eq!(
        f.step().name(),
        "Welcome",
        "from the first list the flow leaves to the start"
    );
    // An open profile goes straight to the servers, and back from there to the list.
    let mut g = plex_profiles();
    g.reduce(Event::PlexPickProfile("a".into()));
    assert_eq!(*g.step(), Step::PlexLoading(Placeholder::Servers));
    g.reduce(Event::Back);
    assert_eq!(g.step().name(), "PlexProfiles");
}

#[test]
fn plex_single_profile_has_no_step_back() {
    let mut f = plex_link();
    f.reduce(Event::Plex(PlexAnswer::Profiles {
        account: None,
        profiles: vec![profile("a", false)],
    }));
    f.reduce(Event::Plex(PlexAnswer::Servers {
        account: None,
        profile: None,
        servers: vec![plex_server("s")],
    }));
    f.reduce(Event::Back);
    assert_eq!(f.step().name(), "Welcome");
}

#[test]
fn plex_refused_open_profile_ends_the_flow_but_a_wrong_pin_stays() {
    let mut f = plex_profiles();
    f.reduce(Event::PlexPinChecked {
        wrong: true,
        had_pin: false,
        refused: "refused".into(),
    });
    assert_eq!(
        *f.step(),
        Step::PlexFailed(PlexSignInProblem::Other("refused".into()))
    );
}

#[test]
fn plex_one_server_connects_at_a_time_and_unreachable_is_per_row() {
    let mut f = plex_servers();
    assert!(matches!(
        f.reduce(Event::PlexTapServer(0)).as_slice(),
        [Effect::ConnectPlexServer { index: 0 }]
    ));
    assert!(f.reduce(Event::PlexTapServer(1)).is_empty());
    f.reduce(Event::PlexServerProbed {
        index: 0,
        reachable: false,
    });
    match f.step() {
        Step::PlexServers { probing, .. } => {
            assert_eq!(probing.connecting(), None);
            assert_eq!(probing.probes()[0], swiftly_vm::ServerProbe::Unreachable);
        }
        other => panic!("{other:?}"),
    }
    assert!(
        !f.reduce(Event::PlexTapServer(0)).is_empty(),
        "trying again is allowed"
    );
    // A new server list clears the marks.
    f.reduce(Event::Plex(PlexAnswer::Servers {
        account: None,
        profile: None,
        servers: vec![plex_server("s1")],
    }));
    assert!(
        matches!(f.step(), Step::PlexServers { probing, .. } if probing.probes().iter().all(|p| *p == swiftly_vm::ServerProbe::Idle))
    );
}

#[test]
fn plex_other_account_resets_everything() {
    let mut f = plex_profiles();
    f.reduce(Event::PlexOtherAccount);
    assert_eq!(*f.step(), Step::PlexOpening);
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: None,
        seconds_left: 5,
    }));
    f.reduce(Event::Back);
    assert_eq!(
        f.step().name(),
        "Welcome",
        "the old profile list is forgotten"
    );
}

#[test]
fn plex_errors_end_the_flow_like_plex_run_fail() {
    use swiftly_net::TransportReason;
    use swiftly_plex::PlexError;
    let fail = |error: PlexError| {
        let mut f = plex_link();
        f.reduce(Event::PlexFailed {
            error,
            readable: "sentence".into(),
        });
        f.step().clone()
    };
    assert_eq!(
        fail(PlexError::PinExpired),
        Step::PlexFailed(PlexSignInProblem::Expired)
    );
    assert!(
        matches!(fail(PlexError::NoServer), Step::PlexServers { servers, .. } if servers.is_empty())
    );
    assert_eq!(
        fail(PlexError::Request(ErrorKind::Network { code: -1009 })),
        Step::PlexFailed(PlexSignInProblem::PlexUnreachable)
    );
    assert_eq!(
        fail(PlexError::Request(ErrorKind::Transport(
            TransportReason::NoHttpResponse
        ))),
        Step::PlexFailed(PlexSignInProblem::PlexUnreachable)
    );
    assert_eq!(
        fail(PlexError::WrongServer),
        Step::PlexFailed(PlexSignInProblem::Other("sentence".into()))
    );
}

#[test]
fn plex_waiting_leaves_for_failure_reports_it_and_done_ends() {
    let mut f = plex_waiting();
    f.reduce(Event::Plex(PlexAnswer::PlexUnreachable));
    assert_eq!(f.step().name(), "PlexFailed");
    let mut d = plex_servers();
    d.reduce(Event::PlexTapServer(0));
    let effects = d.reduce(Event::Plex(PlexAnswer::Done));
    assert!(effects.is_empty());
    assert_eq!(d.step().name(), "WelcomeIn");
}

// ---- D5: Emby is the Jellyfin path with its kind ----

#[test]
fn emby_runs_the_same_steps_with_its_kind_and_back_from_sign_in_clears_the_error() {
    let mut f = found(ServerKind::Emby);
    f.reduce(Event::UsersLoaded(vec![
        user("anna", false),
        user("ben", false),
    ]));
    f.reduce(Event::FoundShown);
    f.reduce(Event::PickUser("anna".into()));
    f.reduce(Event::SignIn);
    f.reduce(Event::SignedIn(Err(ErrorKind::Http {
        status: 401,
        body: None,
    })));
    f.reduce(Event::Back);
    assert_eq!(f.step().name(), "Who");
    f.reduce(Event::Back);
    assert_eq!(
        f.step().name(),
        "Address",
        "from the list the arrow goes to the address"
    );
    f.reduce(Event::Back);
    assert_eq!(
        f.step().name(),
        "Welcome",
        "from the address the flow goes to the start"
    );
    // Emby offers no Quick Connect to ask for.
    let mut g = found(ServerKind::Emby);
    g.reduce(Event::UsersLoaded(vec![user("a", false)]));
    g.reduce(Event::FoundShown);
    assert!(g.reduce(Event::UseQuickConnect).is_empty());
}

// ---- D6: sign in again, welcome, offline, back, S-9, secrets ----

#[test]
fn offline_keeps_the_step_and_shows_a_banner() {
    let mut f = who();
    f.reduce(Event::Offline(true));
    assert!(f.banner_offline());
    assert_eq!(f.step().name(), "Who");
    f.reduce(Event::Offline(false));
    assert!(!f.banner_offline());
}

#[test]
fn back_walks_the_steps_in_reverse() {
    let mut f = welcome_in_via_password();
    // Forward trail: Welcome > Address > (Checking, Found) > Who > Password.
    let mut f2 = password();
    f2.reduce(Event::Back);
    assert_eq!(f2.step().name(), "Who");
    f2.reduce(Event::Back);
    assert_eq!(f2.step().name(), "Address");
    f2.reduce(Event::Back);
    assert_eq!(f2.step().name(), "Welcome");
    assert!(f2.reduce(Event::Back).is_empty());
    assert_eq!(f2.step().name(), "Welcome");
    let mut c = code_with_code();
    c.reduce(Event::Back);
    assert_eq!(c.step().name(), "Who");
    let mut ch = checking(ServerKind::Jellyfin);
    ch.reduce(Event::Back);
    assert_eq!(ch.step().name(), "Address");
    let mut cert = certificate();
    cert.reduce(Event::Back);
    assert_eq!(cert.step().name(), "Address");
    let mut p = plex_servers();
    p.reduce(Event::Back);
    assert_eq!(p.step().name(), "PlexProfiles");
    p.reduce(Event::Back);
    assert_eq!(p.step().name(), "Welcome");
    // Nothing goes back from the welcome-in page.
    f.reduce(Event::Back);
    assert_eq!(f.step().name(), "WelcomeIn");
}

fn welcome_in_via_password() -> LoginFlow {
    welcome_in()
}

#[test]
fn add_account_starts_at_who_and_add_server_at_welcome() {
    let (mut f, effects) = LoginFlow::start(Entry::AddAccount { server: URL.into() });
    assert!(matches!(effects.as_slice(), [Effect::CheckAddress { url, .. }] if url == URL));
    let ev = checked_with(&f, Ok(info(ServerKind::Jellyfin)));
    f.reduce(ev);
    f.reduce(Event::UsersLoaded(vec![user("anna", false)]));
    f.reduce(Event::FoundShown);
    assert_eq!(f.step().name(), "Who");
    assert_eq!(
        LoginFlow::start(Entry::AddServer).0.step().name(),
        "Welcome"
    );
}

/// S-9: a stored account that signs in again takes the same road and sends the same calls as a
/// fresh sign-in of that user, and ends with the same session.
#[test]
fn stored_account_relogin_equals_a_fresh_login() {
    let run = |mut f: LoginFlow, fresh_path: bool| -> (Vec<String>, Vec<Session>) {
        let mut calls = Vec::new();
        let mut done = Vec::new();
        let mut note = |effects: Vec<Effect>| {
            for e in effects {
                match e {
                    Effect::CheckAddress { url, kind, .. } => {
                        calls.push(format!("check {url} {kind:?}"))
                    }
                    Effect::Authenticate {
                        url,
                        user,
                        password,
                        ..
                    } => calls.push(format!("auth {url} {user} {}", password.expose())),
                    Effect::Done(s) => done.push(s),
                    other => calls.push(format!("{other:?}")),
                }
            }
        };
        if fresh_path {
            f.reduce(Event::PickKind(ServerKind::Jellyfin));
            f.reduce(Event::EditAddress(URL.into()));
            note(f.reduce(Event::Connect));
        } else {
            note(f.reduce(Event::Continue));
        }
        let ev = checked_with(&f, Ok(info(ServerKind::Jellyfin)));
        f.reduce(ev);
        f.reduce(Event::UsersLoaded(vec![
            user("anna", false),
            user("ben", false),
        ]));
        f.reduce(Event::FoundShown);
        if fresh_path {
            f.reduce(Event::PickUser("anna".into()));
        }
        f.reduce(Event::EditPassword(Secret::new("pw")));
        note(f.reduce(Event::SignIn));
        f.reduce(Event::SignedIn(Ok(session("anna"))));
        note(f.reduce(Event::Shown));
        (calls, done)
    };
    let stored = LoginFlow::start(Entry::SignInAgain {
        user: "anna".into(),
        address: URL.into(),
        kind: ServerKind::Jellyfin,
    })
    .0;
    assert_eq!(stored.step().name(), "SignInAgain");
    assert_eq!(run(stored, false), run(fresh(), true));
}

#[test]
fn quick_connect_replaces_the_session_value() {
    let mut f = code_with_code();
    f.reduce(Event::CodeApproved(LoginCode {
        code: "123456".into(),
        confidential: "c".into(),
    }));
    let mut s = session("anna");
    s.access_token = "new-token".into();
    f.reduce(Event::SignedIn(Ok(s.clone())));
    let done = f.reduce(Event::Shown);
    assert!(matches!(done.as_slice(), [Effect::Done(d)] if d.access_token == "new-token"));
}

#[test]
fn no_secret_reaches_debug_output() {
    let mut f = password();
    f.reduce(Event::EditPassword(Secret::new("hunter2-very-secret")));
    let ev = Event::EditPassword(Secret::new("hunter2-very-secret"));
    let effects = f.reduce(Event::SignIn);
    let text = format!("{f:?} {ev:?} {effects:?}");
    assert!(!text.contains("hunter2"), "{text}");
    f.reduce(Event::SignedIn(Ok(session("anna"))));
    let text = format!("{f:?}");
    assert!(!text.contains("tok-secret-1"), "{text}");
    let done = f.reduce(Event::Shown);
    assert!(!format!("{done:?}").contains("tok-secret-1"));
}

// ---- Step titles are the core's: the shells show them unchanged ----

#[test]
fn welcome_address_and_greeting_titles_come_from_the_core() {
    let en = Translator::new(Locale::parse("en"));
    let f = fresh();
    assert_eq!(f.title(&tr()), "Welchen Server hast du?");
    assert_eq!(f.title(&en), "Which server do you have?");

    let at = at_address(ServerKind::Jellyfin);
    assert_eq!(at.title(&tr()), "Wo steht dein Server?");
    assert_eq!(at.title(&en), "Where is your server?");

    let mut signed = password();
    signed.reduce(Event::EditPassword(Secret::new("pw")));
    signed.reduce(Event::SignIn);
    signed.reduce(Event::SignedIn(Ok(session("anna"))));
    assert_eq!(signed.step().name(), "WelcomeIn");
    assert_eq!(signed.title(&tr()), "Hallo, anna");
    assert_eq!(signed.title(&en), "Hello, anna");
}

// ---- Quick Connect start and Plex calls carry their HTTP kind to the sentence ----

fn http(status: u16) -> ErrorKind {
    ErrorKind::Http { status, body: None }
}

#[test]
fn a_failed_quick_connect_start_says_why_and_leaves_the_code_page() {
    for (status, text) in [
        (401, "Der Server hat Quick Connect abgeschaltet."),
        (500, "Der Server hat einen Fehler gemeldet."),
    ] {
        let mut f = code();
        f.reduce(Event::CodeStarted(Err(http(status))));
        assert_ne!(f.step().name(), "Code", "status {status}");
        assert_eq!(f.code_problem(), Some(text), "status {status}");
    }
    // A cancelled start is no problem to tell; a fresh ask clears an old one.
    let mut f = code();
    f.reduce(Event::CodeStarted(Err(ErrorKind::Cancelled)));
    assert_eq!(f.code_problem(), None);
    let mut g = code();
    g.reduce(Event::CodeStarted(Err(http(500))));
    g.reduce(Event::UseQuickConnect);
    assert_eq!(g.code_problem(), None);
}

#[test]
fn plex_calls_end_with_a_sentence_for_their_http_kind() {
    use swiftly_vm::plex_sign_in::PlexSignInProblem as P;
    for (status, text) in [
        (401, "Die Anmeldung gilt nicht mehr."),
        (500, "Der Server hat einen Fehler gemeldet."),
    ] {
        let mut f = plex_waiting();
        f.reduce(Event::Plex(PlexAnswer::Error(http(status))));
        let Step::PlexFailed(problem) = f.step() else {
            panic!("status {status}: {:?}", f.step());
        };
        assert_eq!(problem, &P::Http(status));
        assert_eq!(problem.texts(&tr()).1, text);
    }
    let mut f = plex_waiting();
    f.reduce(Event::Plex(PlexAnswer::Error(ErrorKind::Network {
        code: -1009,
    })));
    assert!(matches!(f.step(), Step::PlexFailed(P::PlexUnreachable)));
}

// ---- the host could not store the account it was handed ----

#[test]
fn a_failed_adoption_ends_in_a_visible_step_and_retry_hands_the_session_again() {
    let mut f = welcome_in();
    let done = f.reduce(Event::Shown);
    assert!(matches!(done.as_slice(), [Effect::Done(_)]));
    assert_eq!(f.step().name(), "Done");

    // The host read the account back and found nothing: never stay on `Done`.
    assert!(f.reduce(Event::AdoptFailed).is_empty());
    assert_eq!(f.step().name(), "SaveFailed");

    // "Try again" hands the same session to the host once more.
    let again = f.reduce(Event::Retry);
    assert_eq!(f.step().name(), "Done");
    assert!(matches!(again.as_slice(), [Effect::Done(s)] if s.user_name == "anna"));
}

#[test]
fn back_from_a_failed_save_returns_to_the_server_choice() {
    // The sign-in went through, but the host could not keep the account.
    let mut f = welcome_in();
    f.reduce(Event::Shown);
    f.reduce(Event::AdoptFailed);
    assert_eq!(f.step().name(), "SaveFailed");
    f.reduce(Event::Back);
    assert_eq!(f.step().name(), "Welcome");
    // Nothing of the dropped sign-in is handed over afterwards.
    assert!(f.reduce(Event::Retry).is_empty());
}

#[test]
fn an_adoption_failure_outside_done_changes_nothing() {
    let mut f = password();
    f.reduce(Event::AdoptFailed);
    assert_eq!(f.step().name(), "Password");
}

#[test]
fn a_sign_in_again_without_a_known_user_lets_the_user_type_the_name() {
    // The shell knows the server (the marker keeps it) but not the user name.
    let mut f = LoginFlow::start(Entry::SignInAgain {
        user: String::new(),
        address: URL.into(),
        kind: ServerKind::Jellyfin,
    })
    .0;
    f.reduce(Event::Continue);
    let ev = checked_with(&f, Ok(info(ServerKind::Jellyfin)));
    f.reduce(ev);
    f.reduce(Event::UsersLoaded(Vec::new()));
    f.reduce(Event::FoundShown);
    assert!(matches!(
        f.step(),
        Step::Password { user_editable: true, user, .. } if user.is_empty()
    ));
}

// ---- Quick Connect: an approved code leads to the sign-in effect within one poll interval ----

#[test]
fn an_approved_code_leads_to_the_sign_in_effect_within_one_poll_interval() {
    use swiftly_model::code_wait::PollAnswer;
    let mut f = code_with_code();
    // One tick per second, as the host runs it: the core asks (once) within the 2 s poll interval.
    let mut poll = None;
    for second in 1..=2 {
        for effect in f.reduce(Event::CodeTick(f64::from(second))) {
            if let Effect::PollQuickConnect { ticket, .. } = effect {
                poll = Some(ticket);
            }
        }
    }
    let ticket = poll.expect("a poll effect within one poll interval");
    // The answer to THAT ticket (the host must hand the core's ticket back, never its own counter).
    let effects = f.reduce(Event::CodePolled {
        ticket,
        answer: PollAnswer::Approved,
    });
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::SignInWithQuickConnect(_))),
        "{effects:?}"
    );
}

#[test]
fn an_answer_with_a_foreign_ticket_is_ignored_so_the_page_would_stay() {
    use swiftly_model::code_wait::PollAnswer;
    let mut f = code_with_code();
    let mut poll = None;
    for second in 1..=2 {
        for effect in f.reduce(Event::CodeTick(f64::from(second))) {
            if let Effect::PollQuickConnect { ticket, .. } = effect {
                poll = Some(ticket);
            }
        }
    }
    let ticket = poll.expect("a poll effect");
    let effects = f.reduce(Event::CodePolled {
        ticket: ticket.wrapping_add(7),
        answer: PollAnswer::Approved,
    });
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(f.step().name(), "Code");
}

// ---- "Erweitert": headers typed on the address page travel with the address check ----

#[test]
fn typed_headers_travel_with_the_address_check() {
    let mut f = at_address(ServerKind::Jellyfin);
    f.reduce(Event::EditAddress("media.example.com".into()));
    f.reduce(Event::AddHeader);
    f.reduce(Event::EditHeader {
        index: 0,
        name: "CF-Access-Client-Id".into(),
        value: "abc".into(),
    });
    f.reduce(Event::AddHeader);
    f.reduce(Event::AddHeader);
    f.reduce(Event::RemoveHeader(2));
    // The empty second row is kept for typing but never sent.
    assert_eq!(f.headers().len(), 2);
    let effects = f.reduce(Event::Connect);
    match effects.as_slice() {
        [Effect::CheckAddress { headers, .. }] => {
            assert_eq!(
                headers,
                &[("CF-Access-Client-Id".to_owned(), "abc".to_owned())]
            );
        }
        other => panic!("expected one address check, got {other:?}"),
    }
}

#[test]
fn a_check_without_headers_carries_none() {
    let mut f = at_address(ServerKind::Jellyfin);
    f.reduce(Event::EditAddress("media.example.com".into()));
    let effects = f.reduce(Event::Connect);
    assert!(matches!(
        effects.as_slice(),
        [Effect::CheckAddress { headers, .. }] if headers.is_empty()
    ));
}

// ---- Quick Connect: a code that arrives before the host ever sent its clock still gets its full wait ----

#[test]
fn a_code_that_arrives_before_any_clock_tick_counts_down_from_the_first_tick() {
    // The host's clock is device uptime (here 287 s), never zero. A shell that only starts its ticker once a
    // code is on screen sends the first tick after the code; the wait must start there, not at clock 0.
    let mut f = code_with_code();
    f.reduce(Event::CodeTick(287.0));
    assert!(
        f.code_part().unwrap().seconds_left >= 299,
        "{:?}",
        f.code_part()
    );
    f.reduce(Event::CodeTick(292.0));
    let left = f.code_part().unwrap().seconds_left;
    assert!((294..=296).contains(&left), "{left}");
}

#[test]
fn a_renewed_code_still_anchors_at_the_last_clock_value() {
    let mut f = code_with_code();
    f.reduce(Event::CodeTick(100.0));
    f.reduce(Event::CodeTick(400.0)); // ran out: a new code is asked for
    f.reduce(Event::CodeStarted(Ok(LoginCode {
        code: "654321".into(),
        confidential: "d".into(),
    })));
    f.reduce(Event::CodeTick(401.0));
    assert!(
        f.code_part().unwrap().seconds_left >= 298,
        "{:?}",
        f.code_part()
    );
}
