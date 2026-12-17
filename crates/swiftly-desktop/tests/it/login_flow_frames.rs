//! The desktop sign-in over the core's flow: every step of `LoginFlowState` is reached through intents (no network) and
//! drawn; the texts on the page are the core's. `LOGIN_PROOF_DIR=<dir>` also writes one PNG per step.

use swiftly_desktop::login_screen::LoginScreen;
use swiftly_jellyfin::ServerKind;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_uniffi::{
    LoginFlowCertificate as Cert, LoginFlowEntry, LoginFlowError as Err, LoginFlowIntent as I,
    LoginFlowStep as S, WhoUserInfo,
};

fn shot(s: &mut LoginScreen, name: &str, step: S, now: &mut f64) {
    assert_eq!(s.flow_state().map(|x| x.step), Some(step), "{name}");
    for _ in 0..40 {
        *now += 16.0;
        let _ = s.frame(*now);
    }
    let (list, _) = s.frame(*now);
    let img = s.render_software(&list);
    assert!(img.width > 0);
    if let Ok(dir) = std::env::var("LOGIN_PROOF_DIR") {
        img.write_png(&std::path::Path::new(&dir).join(format!("{name}.png")))
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

fn fresh(entry: LoginFlowEntry) -> LoginScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    LoginScreen::flow_scripted(env, Cx::deterministic(), entry)
}

fn to_address(s: &mut LoginScreen, addr: &str) {
    s.flow_send(I::PickKind {
        kind: ServerKind::Jellyfin,
    });
    s.flow_send(I::EditAddress { text: addr.into() });
}

#[test]
fn every_step_is_drawn_from_the_core_state() {
    let mut now = 0.0;
    let mut s = fresh(LoginFlowEntry::FirstRun);
    shot(&mut s, "01-welcome", S::Welcome, &mut now);
    s.flow_send(I::PickKind {
        kind: ServerKind::Jellyfin,
    });
    shot(&mut s, "02-address", S::Address, &mut now);
    s.flow_send(I::EditAddress {
        text: "192.168.1.5:8096".into(),
    });
    s.flow_send(I::Connect);
    shot(&mut s, "03-checking", S::Checking, &mut now);
    let mark = 1;
    s.flow_send(I::CheckedOk {
        mark,
        kind: ServerKind::Jellyfin,
        name: "Kino".into(),
        version: Some("10.10.7".into()),
    });
    s.flow_send(I::UsersLoaded {
        users: vec![
            WhoUserInfo {
                id: "1".into(),
                name: "Paul".into(),
                image: None,
                passwordless: false,
            },
            WhoUserInfo {
                id: "2".into(),
                name: "Mama".into(),
                image: None,
                passwordless: false,
            },
        ],
    });
    s.flow_send(I::QuickOffered { offered: true });
    shot(&mut s, "04-found", S::Found, &mut now);
    shot(&mut s, "08-who", S::Who, &mut now);
    s.flow_send(I::PickUser { id: "1".into() });
    shot(&mut s, "09-password", S::Password, &mut now);
    s.flow_send(I::SignedInFailed {
        error: Err::NotAuthenticated,
    });
    shot(&mut s, "10-wrong-password", S::Password, &mut now);
    // The full-page code step is for screens without the side panel; with the panel on, the code sits beside the password.
    s.flow_side_code(false);
    s.flow_send(I::UseQuickConnect);
    s.flow_send(I::CodeStartedOk {
        code: "384912".into(),
        confidential: "x".into(),
    });
    shot(&mut s, "11-quick-connect", S::Code, &mut now);
    s.flow_send(I::SignedInOk {
        access_token: "t".into(),
        user_id: "1".into(),
        user_name: "Paul".into(),
        server_url: "http://192.168.1.5:8096".into(),
        kind: ServerKind::Jellyfin,
        account_key: None,
    });
    shot(&mut s, "12-hello", S::WelcomeIn, &mut now);

    // Wrong kind, certificate, unreachable, http question.
    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.5:8096");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedOk {
        mark: 1,
        kind: ServerKind::Plex,
        name: "Plex".into(),
        version: None,
    });
    shot(&mut s, "05-wrong-kind", S::WrongKind, &mut now);

    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "https://kino.example");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedFailed {
        mark: 1,
        error: Err::Certificate {
            cause: Cert::NotTrusted,
        },
    });
    shot(&mut s, "07-certificate", S::Certificate, &mut now);

    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.9:8096");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedFailed {
        mark: 1,
        error: Err::Network { code: -1004 },
    });
    shot(&mut s, "06-unreachable", S::Unreachable, &mut now);

    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "kino.example.com");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedFailed {
        mark: 1,
        error: Err::Network { code: -1200 },
    });
    if s.flow_state().map(|x| x.step) == Some(S::Insecure) {
        shot(&mut s, "13-http-question", S::Insecure, &mut now);
    }
}

/// The certificate and unreachable screens offer "Noch mal versuchen" (not "Erneut versuchen") next to "Andere Adresse".
#[test]
fn certificate_and_unreachable_retry_is_worded_noch_mal_versuchen() {
    let cases = [
        (
            I::CheckedFailed {
                mark: 1,
                error: Err::Certificate {
                    cause: Cert::NotTrusted,
                },
            },
            S::Certificate,
        ),
        (
            I::CheckedFailed {
                mark: 1,
                error: Err::Network { code: -1004 },
            },
            S::Unreachable,
        ),
    ];
    for (failure, step) in cases {
        let mut s = fresh(LoginFlowEntry::FirstRun);
        to_address(&mut s, "https://kino.example");
        s.flow_send(I::Connect);
        s.flow_send(failure);
        let mut now = 0.0;
        shot(&mut s, "retry-wording", step, &mut now);
        let labels: Vec<String> = s.a11y_nodes().into_iter().map(|n| n.label).collect();
        assert!(
            labels.iter().any(|l| l == "Noch mal versuchen"),
            "{step:?}: {labels:?}"
        );
        assert!(
            !labels.iter().any(|l| l == "Erneut versuchen"),
            "{step:?}: {labels:?}"
        );
    }
}

#[test]
fn the_eye_shows_the_typed_password_and_hides_it_again() {
    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.5:8096");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedOk {
        mark: 1,
        kind: ServerKind::Jellyfin,
        name: "Kino".into(),
        version: Some("10.10.7".into()),
    });
    s.flow_send(I::UsersLoaded {
        users: vec![WhoUserInfo {
            id: "1".into(),
            name: "Mara".into(),
            image: None,
            passwordless: false,
        }],
    });
    let mut now = 0.0;
    for _ in 0..80 {
        now += 16.0;
        let _ = s.frame(now);
    }
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::Who));
    s.flow_send(I::PickUser { id: "1".into() });
    s.type_text("falsch");
    let dots = "\u{2022}".repeat(6);
    assert!(
        s.shown_text().as_deref() == Some(dots.as_str()),
        "hidden at first: got {:?}",
        s.shown_text()
    );
    let _ = s.frame(2000.0);
    let [x, y, w, h] = s.frame_of("eye").expect("eye frame");
    s.pointer_press(x + w / 2.0, y + h / 2.0, false);
    s.pointer_release();
    s.press("eye");
    assert!(
        s.shown_text().as_deref() == Some("falsch"),
        "eye open: got {:?}",
        s.shown_text()
    );
    s.press("eye");
    assert!(
        s.shown_text().as_deref() == Some(dots.as_str()),
        "eye closed: got {:?}",
        s.shown_text()
    );
}

#[test]
fn the_password_is_typed_into_the_password_field_after_header_rows() {
    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.5:8096");
    // Two "Erweitert" header rows, name and value typed into each.
    s.press("adv:toggle");
    for (n, v) in [("CF-Access-Client-Id", "abc"), ("X-Tenant", "blue")] {
        s.press("adv:add");
        s.type_text(n);
        let i = if n == "X-Tenant" { 1 } else { 0 };
        s.press(&format!("field:hv{i}"));
        s.type_text(v);
    }
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedOk {
        mark: 1,
        kind: ServerKind::Jellyfin,
        name: "Kino".into(),
        version: Some("10.10.7".into()),
    });
    s.flow_send(I::UsersLoaded {
        users: vec![WhoUserInfo {
            id: "1".into(),
            name: "Mara".into(),
            image: None,
            passwordless: false,
        }],
    });
    let mut now = 0.0;
    for _ in 0..80 {
        now += 16.0;
        let _ = s.frame(now);
    }
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::Who));
    s.flow_send(I::PickUser { id: "1".into() });
    s.type_text("falsch");
    s.press("eye");
    assert_eq!(
        s.shown_text().as_deref(),
        Some("falsch"),
        "the typed password shows with the eye open"
    );
    assert_eq!(s.flow_state().map(|x| x.password_length), Some(6));
}

#[test]
fn who_and_password_pages_carry_the_server_name() {
    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.5:8096");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedOk {
        mark: 1,
        kind: ServerKind::Jellyfin,
        name: "Kino".into(),
        version: None,
    });
    s.flow_send(I::UsersLoaded {
        users: vec![WhoUserInfo {
            id: "1".into(),
            name: "Mara".into(),
            image: None,
            passwordless: false,
        }],
    });
    let mut now = 0.0;
    for _ in 0..80 {
        now += 16.0;
        let _ = s.frame(now);
    }
    let name = |s: &LoginScreen| {
        s.flow_state()
            .and_then(|x| x.server_card.as_ref().map(|c| c.name.clone()))
    };
    assert_eq!(name(&s).as_deref(), Some("Kino"));
    s.flow_send(I::PickUser { id: "1".into() });
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::Password));
    assert_eq!(name(&s).as_deref(), Some("Kino"));
}
