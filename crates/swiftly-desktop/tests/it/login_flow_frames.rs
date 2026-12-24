//! The desktop sign-in over the core's flow: every step of `LoginFlowState` is reached through intents (no network) and
//! drawn; the texts on the page are the core's. `LOGIN_PROOF_DIR=<dir>` also writes one PNG per step.

use swiftly_desktop::login_screen::LoginScreen;
use swiftly_jellyfin::ServerKind;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_uniffi::{
    LoginFlowCertificate as Cert, LoginFlowEntry, LoginFlowError as Err, LoginFlowIntent as I,
    LoginFlowStep as S, LoginPlexAnswer, LoginPlexProfile, LoginPlexServer, ServerCardInfo,
    WhoUserInfo,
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
                row_key: String::new(),
            },
            WhoUserInfo {
                id: "2".into(),
                name: "Mama".into(),
                image: None,
                passwordless: false,
                row_key: String::new(),
            },
        ],
    });
    s.flow_send(I::QuickOffered { offered: true });
    shot(&mut s, "04-found", S::Found, &mut now);
    // The found card stands 0.7 s, as on the Mac (`LoginFoundPage`), then the page moves on by itself.
    for _ in 0..10 {
        now += 16.0;
        let _ = s.frame(now);
    }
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

/// F-263: "Mit Quick Connect anmelden" stood on both pages although the server has Quick Connect switched off, and did nothing.
#[test]
fn quick_connect_is_offered_only_where_the_server_has_it_on() {
    for on in [false, true] {
        let mut s = fresh(LoginFlowEntry::FirstRun);
        s.flow_side_code(false);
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
                row_key: String::new(),
            }],
        });
        s.flow_send(I::QuickOffered { offered: on });
        let mut now = 0.0;
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
        }
        assert_eq!(s.flow_state().map(|x| x.step), Some(S::Who));
        assert_eq!(s.frame_of("quick").is_some(), on, "who, on: {on}");
        s.flow_send(I::PickUser { id: "1".into() });
        for _ in 0..80 {
            now += 16.0;
            let _ = s.frame(now);
        }
        assert_eq!(s.flow_state().map(|x| x.step), Some(S::Password));
        assert_eq!(s.frame_of("quick").is_some(), on, "password, on: {on}");
        assert!(s.frame_of("signin").is_some(), "name and password stay");
    }
}

/// The certificate and unreachable screens offer "Erneut versuchen" (not "Noch mal versuchen") next to "Andere Adresse".
#[test]
fn certificate_and_unreachable_retry_is_worded_erneut_versuchen() {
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
            labels.iter().any(|l| l == "Erneut versuchen"),
            "{step:?}: {labels:?}"
        );
        assert!(
            !labels.iter().any(|l| l == "Noch mal versuchen"),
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
            row_key: String::new(),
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
    // `SwiftlyFieldIconStyle`: the target of the eye ends where the field does (`Field.swift`).
    let [fx, _, fw, _] = s.frame_of("field:pass").expect("field frame");
    assert!((x + w - fx - fw).abs() < 0.5, "the eye ends at {}", x + w);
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
            row_key: String::new(),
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
            row_key: String::new(),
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

/// The labels on the page that say `text`.
fn said(s: &LoginScreen, text: &str) -> usize {
    s.a11y_nodes()
        .iter()
        .filter(|n| n.label.contains(text))
        .count()
}

/// A Plex account without a server: no empty list, but the core's title, its sentence once on the card, and two ways on.
/// `LOGIN_PROOF_DIR` writes both Plex problem pages.
#[test]
fn a_plex_account_without_a_server_gets_a_problem_page() {
    let mut now = 0.0;
    let mut s = fresh(LoginFlowEntry::FirstRun);
    let empty = || I::PlexAnswered {
        answer: LoginPlexAnswer::Servers {
            account: Some("konto@example.com".into()),
            servers: Vec::new(),
        },
    };
    s.flow_send(I::PickKind {
        kind: ServerKind::Plex,
    });
    s.flow_send(empty());
    shot(&mut s, "14-plex-no-server", S::PlexServers, &mut now);
    let state = s.flow_state().expect("the flow");
    let (title, line) = (state.title.clone(), state.line.clone().expect("a sentence"));
    assert_eq!((said(&s, &title), said(&s, &line)), (1, 1));
    for label in ["Noch mal suchen", "Anderes Plex-Konto"] {
        assert_eq!(said(&s, label), 1, "{label}");
    }

    s.press("plexagain");
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::PlexLoading));
    s.flow_send(empty());
    s.press("plexother");
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::PlexOpening));
}

/// The core gives the cause of a failed Plex sign-in as `line` and as `error`: the page says it once. "Erneut versuchen" gets a
/// new code before anybody is signed in (there are no servers to search yet), and searches the servers again after that.
#[test]
fn a_failed_plex_sign_in_says_its_cause_once() {
    let mut now = 0.0;
    let mut s = fresh(LoginFlowEntry::FirstRun);
    s.flow_send(I::PickKind {
        kind: ServerKind::Plex,
    });
    s.flow_send(I::PlexAnswered {
        answer: LoginPlexAnswer::Unreachable,
    });
    shot(&mut s, "15-plex-failed", S::PlexFailed, &mut now);
    let state = s.flow_state().expect("the flow");
    let cause = state.error.clone().expect("a cause");
    assert_eq!(state.line.as_ref(), Some(&cause));
    assert_eq!(said(&s, &cause), 1);
    s.press("retry");
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::PlexOpening));

    s.flow_send(I::PlexAnswered {
        answer: LoginPlexAnswer::Servers {
            account: Some("konto@example.com".into()),
            servers: Vec::new(),
        },
    });
    s.press("plexagain");
    s.flow_send(I::PlexAnswered {
        answer: LoginPlexAnswer::Unreachable,
    });
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::PlexFailed));
    s.press("retry");
    assert_eq!(s.flow_state().map(|x| x.step), Some(S::PlexLoading));
}

/// "Welcher Server?": the card stands as far under the account as on the Mac (`LoginPages.swift`, `SettingGroup(title: "")`):
/// `Gap.block` 32, `Spacing.groupTop` 28, the 15 of the empty heading's line and the 12 under it.
#[test]
fn the_plex_servers_stand_under_the_account_as_on_the_mac() {
    let mut now = 0.0;
    let mut s = fresh(LoginFlowEntry::FirstRun);
    s.flow_send(I::PickKind {
        kind: ServerKind::Plex,
    });
    s.flow_send(I::PlexAnswered {
        answer: LoginPlexAnswer::Servers {
            account: Some("konto@example.com".into()),
            servers: ["Wohnzimmer", "Kino"]
                .map(|name| LoginPlexServer {
                    id: name.into(),
                    name: name.into(),
                    shared_by: None,
                    local: true,
                    online: true,
                    row_key: String::new(),
                    connecting: false,
                    unreachable: false,
                })
                .into(),
        },
    });
    shot(&mut s, "16-plex-servers", S::PlexServers, &mut now);
    fn bounds(nodes: &[swiftly_ui::a11y::A11yNode], label: &str) -> Option<[f32; 4]> {
        nodes.iter().find_map(|n| {
            (n.label == label)
                .then_some(n.bounds)
                .flatten()
                .or_else(|| bounds(&n.children, label))
        })
    }
    let account = bounds(&s.a11y_nodes(), "konto@example.com").expect("the account");
    let row = s.frame_of("server:Wohnzimmer").expect("the first server");
    let gap = row[1] - (account[1] + account[3]);
    assert!((gap - 87.0).abs() <= 1.5, "the card stands {gap} under it");
}

/// A click of the mouse in the middle of the control, on the page as it stands after it came in.
fn click(s: &mut LoginScreen, key: &str, now: &mut f64) {
    for _ in 0..40 {
        *now += 16.0;
        let _ = s.frame(*now);
    }
    let [x, y, w, h] = s
        .frame_of(key)
        .unwrap_or_else(|| panic!("no control {key}"));
    let (x, y) = (x + w * 0.5, y + h * 0.5);
    s.pointer_move(x, y, *now);
    s.touch_down(x, y, *now);
    *now += 60.0;
    s.touch_up(x, y, *now);
    *now += 16.0;
    let _ = s.frame(*now);
}

/// Every list of the sign-in goes on when its row is clicked. The rows carry the ids of the server, not their place: a click
/// that only knew places left "Wer schaut?" standing on Windows and Linux.
#[test]
fn a_click_on_a_row_of_every_list_goes_on() {
    let mut now = 0.0;
    let step = |s: &LoginScreen| s.flow_state().map(|x| x.step);

    // A server found in the network.
    let mut s = fresh(LoginFlowEntry::FirstRun);
    s.flow_send(I::Discovered {
        servers: vec![ServerCardInfo {
            id: "kino-id".into(),
            name: "Kino".into(),
            address: "http://192.168.1.5:8096".into(),
            kind: ServerKind::Jellyfin,
            version: Some("10.10.7".into()),
            reached_local: true,
            https: false,
            insecure_badge: false,
            row_key: String::new(),
        }],
    });
    click(&mut s, "found:kino-id", &mut now);
    assert_eq!(step(&s), Some(S::Checking), "a found server");

    // A person of the server.
    let mut s = fresh(LoginFlowEntry::FirstRun);
    to_address(&mut s, "192.168.1.5:8096");
    s.flow_send(I::Connect);
    s.flow_send(I::CheckedOk {
        mark: 1,
        kind: ServerKind::Jellyfin,
        name: "Kino".into(),
        version: None,
    });
    let user = |id: &str, name: &str| WhoUserInfo {
        id: id.into(),
        name: name.into(),
        image: None,
        passwordless: false,
        row_key: String::new(),
    };
    s.flow_send(I::UsersLoaded {
        users: vec![user("id-mara", "Mara"), user("id-ben", "Ben")],
    });
    for _ in 0..80 {
        now += 16.0;
        let _ = s.frame(now);
    }
    assert_eq!(step(&s), Some(S::Who));
    click(&mut s, "user:id-ben", &mut now);
    assert_eq!(step(&s), Some(S::Password), "a person");
    assert_eq!(s.flow_state().map(|x| x.user.as_str()), Some("Ben"));

    // A Plex profile, without and with a PIN, then a server of the account.
    let profile = |id: &str, name: &str, protected: bool| LoginPlexProfile {
        id: id.into(),
        name: name.into(),
        image: None,
        protected,
        row_key: String::new(),
    };
    for (key, then) in [
        ("profile:id-papa", S::PlexLoading),
        ("profile:id-mama", S::PlexPin),
    ] {
        let mut s = fresh(LoginFlowEntry::FirstRun);
        s.flow_send(I::PickKind {
            kind: ServerKind::Plex,
        });
        s.flow_send(I::PlexAnswered {
            answer: LoginPlexAnswer::Profiles {
                account: Some("konto@example.com".into()),
                profiles: vec![
                    profile("id-papa", "Papa", false),
                    profile("id-mama", "Mama", true),
                ],
            },
        });
        assert_eq!(step(&s), Some(S::PlexProfiles));
        click(&mut s, key, &mut now);
        assert_eq!(step(&s), Some(then), "{key}");
        if then != S::PlexLoading {
            continue;
        }
        let server = |id: &str, name: &str| LoginPlexServer {
            id: id.into(),
            name: name.into(),
            shared_by: None,
            local: true,
            online: true,
            row_key: String::new(),
            connecting: false,
            unreachable: false,
        };
        s.flow_send(I::PlexAnswered {
            answer: LoginPlexAnswer::Servers {
                account: None,
                servers: vec![
                    server("id-wohnzimmer", "Wohnzimmer"),
                    server("id-keller", "Keller"),
                ],
            },
        });
        click(&mut s, "server:id-keller", &mut now);
        let tried: Vec<bool> = s
            .flow_state()
            .expect("the flow")
            .servers
            .iter()
            .map(|x| x.connecting)
            .collect();
        assert_eq!(tried, [false, true], "a Plex server");
    }
}
