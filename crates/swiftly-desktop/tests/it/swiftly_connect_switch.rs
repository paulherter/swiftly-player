//! The switch Swiftly Connect on this device: off, the server hears it with the next word, no other device is asked for or shown;
//! on again, everything is back without a restart. A scripted network.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::AppTransport;
use swiftly_desktop::together::Hub;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::MockTransport;
use swiftly_settings::{KeyValueStore, Value};

const HOME: &str = "https://tv.example.de";
const TV: &str = r#"[{"Id":"s1","UserId":"u1","DeviceId":"tv","DeviceName":"Fernseher","Client":"Swiftly",
    "SupportsRemoteControl":true,"PlayableMediaTypes":["Video","Audio"]}]"#;

/// Runs `name` again as a child with a settings folder of its own; `true` in the parent, which has nothing more to do.
fn ran_as_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args([
            "--exact",
            &format!("swiftly_connect_switch::{name}"),
            "--nocapture",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .expect("child");
    let _ = std::fs::remove_dir_all(&dir);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    true
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let since = Instant::now();
    while !done() {
        assert!(
            since.elapsed() < Duration::from_secs(20),
            "never came: {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn mock(core: &Core) -> &MockTransport {
    let mut net = &*core.net;
    while let AppTransport::Watched(inner, _) = net {
        net = inner;
    }
    let AppTransport::Mock(mock) = net else {
        panic!("not the scripted network")
    };
    mock
}

/// How often the server was asked for the sessions, and what the last report said about being controlled.
fn asked_and_said(core: &Core) -> (usize, Option<bool>) {
    let all = mock(core).requests();
    let asked = all
        .iter()
        .filter(|r| r.url.path().ends_with("/Sessions"))
        .count();
    let said = all
        .iter()
        .rev()
        .find(|r| r.url.path().ends_with("/Capabilities/Full"))
        .and_then(|r| serde_json::from_slice::<serde_json::Value>(r.body.as_deref()?).ok())
        .and_then(|v| v["SupportsMediaControl"].as_bool());
    (asked, said)
}

/// A signed-in core on the scripted network: a server with one television.
fn signed_in() -> Arc<Core> {
    let net = MockTransport::new()
        .route("/Capabilities/Full", 204, "")
        .route("/Sessions", 200, TV);
    let core = Core::open_with(Some(net)).expect("core");
    let mut all = ServerBundles::default();
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "token-1".into(),
            user_id: "u1".into(),
            user_name: "tester".into(),
            server_url: HOME.into(),
            kind: ServerKind::Jellyfin,
        }),
    );
    save_bundles(&*core.secrets, &all);
    let core = Arc::new(core);
    until("the account", || core.account().is_some());
    core
}

#[test]
fn off_is_told_at_once_and_hides_the_other_devices() {
    if ran_as_child("off_is_told_at_once_and_hides_the_other_devices") {
        return;
    }
    let core = signed_in();
    let account = core.account().unwrap();
    let hub = Hub::new(&core, &account, None).expect("hub");
    hub.start();
    until("the television", || {
        hub.play_targets() == [("tv".to_owned(), "Fernseher".to_owned())]
    });

    core.settings
        .set("swiftlyConnect", Value::Bool(false))
        .expect("stored");
    until("no other device", || hub.play_targets().is_empty());
    let (asked, said) = asked_and_said(&core);
    assert_eq!(said, Some(false), "the server heard it");
    std::thread::sleep(Duration::from_millis(1500));
    hub.poll_now();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(
        asked_and_said(&core).0,
        asked,
        "nobody is asked for any more"
    );
    assert!(hub.play_targets().is_empty() && hub.elsewhere().is_empty());

    core.settings
        .set("swiftlyConnect", Value::Bool(true))
        .expect("stored");
    until("the television again", || !hub.play_targets().is_empty());
    assert_eq!(asked_and_said(&core).1, Some(true));
    hub.stop();
}

#[test]
fn off_from_the_last_run_is_the_first_word_to_the_server() {
    if ran_as_child("off_from_the_last_run_is_the_first_word_to_the_server") {
        return;
    }
    let core = signed_in();
    core.settings
        .set("swiftlyConnect", Value::Bool(false))
        .expect("stored");
    let account = core.account().unwrap();
    let hub = Hub::new(&core, &account, None).expect("hub");
    hub.start();
    until("the first report", || asked_and_said(&core).1.is_some());
    assert_eq!(asked_and_said(&core).1, Some(false));
    std::thread::sleep(Duration::from_millis(700));
    assert!(hub.play_targets().is_empty(), "no other device is shown");
    // A film reports again before it starts; it says the same.
    let client = core.client_for(&account).expect("client");
    futures_executor::block_on(client.report_capabilities()).expect("told");
    assert_eq!(asked_and_said(&core).1, Some(false));
    hub.stop();
}
