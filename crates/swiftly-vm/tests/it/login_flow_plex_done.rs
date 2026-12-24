//! Plex and Emby through the login flow: the session reaches `Effect::Done`, Emby names its kind.

use swiftly_jellyfin::{ServerKind, Session};
use swiftly_vm::login_flow::{
    CheckedServer, Effect, Entry, Event, LoginFlow, Secret, Step, WhoUser,
};
use swiftly_vm::plex_sign_in::{PlexAnswer, PlexProfileChoice, PlexServerChoice};

fn plex_session() -> Session {
    Session {
        access_token: "plex-token".into(),
        user_id: "42".into(),
        user_name: "paul".into(),
        server_url: "https://plex.example:32400".into(),
        kind: ServerKind::Plex,
    }
}

#[test]
fn picking_plex_starts_the_pin_and_a_connected_server_ends_in_done_with_the_session() {
    let (mut f, _) = LoginFlow::start(Entry::FirstRun);
    let effects = f.reduce(Event::PickKind(ServerKind::Plex));
    assert!(matches!(effects.as_slice(), [Effect::StartPlexPin]));
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: Some("AB12".into()),
        seconds_left: 300,
    }));
    assert_eq!(f.step().name(), "PlexLink");
    f.reduce(Event::Plex(PlexAnswer::Profiles {
        account: Some("paul".into()),
        profiles: vec![PlexProfileChoice {
            id: "a".into(),
            name: "a".into(),
            image: None,
            protected: false,
        }],
    }));
    f.reduce(Event::PlexPickProfile("a".into()));
    f.reduce(Event::Plex(PlexAnswer::Servers {
        account: None,
        profile: None,
        servers: vec![PlexServerChoice {
            id: "s".into(),
            name: "s".into(),
            shared_by: None,
            local: true,
            online: true,
        }],
    }));
    let effects = f.reduce(Event::PlexTapServer(0));
    assert!(matches!(
        effects.as_slice(),
        [Effect::ConnectPlexServer { index: 0 }]
    ));
    f.reduce(Event::PlexSignedIn(plex_session()));
    assert_eq!(f.step().name(), "WelcomeIn");
    let done = f.reduce(Event::Shown);
    assert!(matches!(done.as_slice(), [Effect::Done(s)]
        if s.access_token == "plex-token" && s.user_id == "42" && s.kind == ServerKind::Plex));
    assert!(matches!(f.step(), Step::Done));
}

#[test]
fn a_plex_session_outside_the_plex_pages_is_ignored() {
    let (mut f, _) = LoginFlow::start(Entry::FirstRun);
    f.reduce(Event::PlexSignedIn(plex_session()));
    assert_eq!(f.step().name(), "Welcome");
    assert!(f.reduce(Event::Shown).is_empty());
}

#[test]
fn emby_authenticate_carries_its_kind() {
    let (mut f, _) = LoginFlow::start(Entry::FirstRun);
    f.reduce(Event::PickKind(ServerKind::Emby));
    f.reduce(Event::EditAddress("https://emby.example".into()));
    f.reduce(Event::Connect);
    let mark = match f.step() {
        Step::Checking { mark, .. } => *mark,
        other => panic!("{other:?}"),
    };
    f.reduce(Event::Checked {
        mark,
        result: Ok(CheckedServer {
            kind: ServerKind::Emby,
            name: "E".into(),
            version: None,
        }),
    });
    f.reduce(Event::UsersLoaded(vec![WhoUser {
        id: "u".into(),
        name: "u".into(),
        image: None,
        passwordless: false,
    }]));
    f.reduce(Event::FoundShown);
    f.reduce(Event::PickUser("u".into()));
    f.reduce(Event::EditPassword(Secret::new("pw")));
    let effects = f.reduce(Event::SignIn);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Authenticate {
            kind: ServerKind::Emby,
            ..
        }]
    ));
}

/// Signs in to an account with the profiles "Paul" and "Mama" (PIN) and picks them in order; returns the greeted name.
fn greeted_after_picking(picks: &[&str]) -> String {
    let profile = |name: &str, protected| PlexProfileChoice {
        id: name.into(),
        name: name.into(),
        image: None,
        protected,
    };
    let (mut f, _) = LoginFlow::start(Entry::FirstRun);
    f.reduce(Event::PickKind(ServerKind::Plex));
    f.reduce(Event::Plex(PlexAnswer::Profiles {
        account: Some("owner@plex.test".into()),
        profiles: vec![profile("Paul", false), profile("Mama", true)],
    }));
    for (i, pick) in picks.iter().enumerate() {
        if i > 0 {
            f.reduce(Event::Back);
            assert_eq!(f.step().name(), "PlexProfiles");
        }
        f.reduce(Event::PlexPickProfile((*pick).into()));
        if f.step().name() == "PlexPin" {
            f.reduce(Event::PlexSubmitPin);
            f.reduce(Event::PlexPinChecked {
                wrong: false,
                had_pin: true,
                refused: String::new(),
            });
        }
        f.reduce(Event::Plex(PlexAnswer::Servers {
            account: Some("owner@plex.test".into()),
            profile: None,
            servers: vec![PlexServerChoice {
                id: "s".into(),
                name: "s".into(),
                shared_by: None,
                local: true,
                online: true,
            }],
        }));
    }
    f.reduce(Event::PlexTapServer(0));
    f.reduce(Event::PlexSignedIn(plex_session()));
    match f.step() {
        Step::WelcomeIn { name } => name.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_welcome_greets_the_chosen_plex_profile_and_not_the_account() {
    assert_eq!(greeted_after_picking(&["Paul"]), "Paul");
    assert_eq!(greeted_after_picking(&["Mama"]), "Mama");
    assert_eq!(greeted_after_picking(&["Mama", "Paul"]), "Paul");
}
