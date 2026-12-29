//! "Qualität" in the settings offers what the server can do, as on the phone: only "Original" with Plex and with an
//! account that may not have video converted. The stored choice stays.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::MockTransport;
use swiftly_settings::{KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::settings_tree::{PageId, RowControl, TreeInput};

/// The app's core with one account whose stored limit is 8.
fn signed_in(tag: &str, kind: ServerKind) -> Core {
    let dir = std::env::temp_dir().join(format!("settings-quality-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = swiftly_desktop::store::open_in_config_dir(&dir, || {
        Core::open_with(Some(MockTransport::new()))
    })
    .unwrap();
    let mut account = Account::new(Session {
        access_token: "tok".into(),
        user_id: "u1".into(),
        user_name: "demo".into(),
        server_url: "http://home.test:8096".into(),
        kind,
    });
    if kind == ServerKind::Plex {
        account.plex = Some(
            serde_json::from_value(serde_json::json!({ "machineIdentifier": "machine-1", "serverName": "Home", "accountToken": "tok" }))
                .unwrap(),
        );
    }
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(vec![(kind, AccountBundle::new(account))], kind),
    );
    core.settings
        .set("immerDirectPlay", Value::Bool(false))
        .unwrap();
    core.settings.set("bitratenGrenze", Value::Int(8)).unwrap();
    core
}

const DESKTOP: Size = Size::new(1280.0, 800.0);

/// The chosen and the offered qualities of an account whose stored limit is 8; `right`: the server's answer.
fn quality(tag: &str, kind: ServerKind, right: Option<bool>) -> (String, Vec<String>) {
    let core = signed_in(tag, kind);
    let env = Env::new(DESKTOP, 1.0, Idiom::Desktop);
    let page =
        SettingsScreen::live(env, Cx::deterministic(), &core, true).with_convert_right(right);
    offered(&core, &page)
}

fn offered(core: &Core, page: &SettingsScreen) -> (String, Vec<String>) {
    let tree = page
        .vm()
        .tree_page(PageId::Playback, TreeInput::default())
        .unwrap();
    let row = tree
        .sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .find(|r| r.key == "quality")
        .unwrap();
    let RowControl::Choice {
        selected, options, ..
    } = &row.control
    else {
        panic!("no choice: {:?}", row.control);
    };
    assert_eq!(
        core.settings.get("bitratenGrenze"),
        Some(Value::Int(8)),
        "the stored limit stays"
    );
    assert_eq!(
        core.settings.get("immerDirectPlay"),
        Some(Value::Bool(false))
    );
    (
        selected.clone(),
        options.iter().map(|o| o.value.clone()).collect(),
    )
}

#[test]
fn plex_offers_only_the_original() {
    let original = ("original".to_owned(), vec!["original".to_owned()]);
    assert_eq!(quality("plex", ServerKind::Plex, None), original);
    assert_eq!(
        quality("plex-asked", ServerKind::Plex, Some(false)),
        original
    );
}

#[test]
fn an_account_without_the_right_offers_only_the_original() {
    assert_eq!(
        quality("no-right", ServerKind::Jellyfin, Some(false)),
        ("original".to_owned(), vec!["original".to_owned()])
    );
}

#[test]
fn an_account_with_the_right_or_without_an_answer_offers_every_quality() {
    let (chosen, all) = quality("right", ServerKind::Jellyfin, Some(true));
    assert_eq!(chosen, "8");
    assert!(all.len() > 2 && all.contains(&"auto".to_owned()), "{all:?}");
    assert_eq!(
        quality("unknown", ServerKind::Jellyfin, None),
        (chosen, all)
    );
}

/// The page the app opens knows what the server said about the account.
#[test]
fn the_settings_of_the_app_follow_the_right_of_the_account() {
    let core = Arc::new(signed_in("app", ServerKind::Jellyfin));
    let key = core.account().unwrap().key();
    let env = Env::new(DESKTOP, 1.0, Idiom::Desktop);
    let open = |right: bool| {
        let mut app = Suite::new_live(env, Cx::deterministic(), Arc::clone(&core));
        core.convert_rights.learn(&key, Some(right));
        assert!(app.open_settings(0.0));
        offered(&core, app.settings().unwrap()).1
    };
    assert_eq!(open(false), ["original"]);
    assert!(open(true).len() > 2);
}
