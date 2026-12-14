//! u7-9: the desktop sign-in and the "connect over http anyway?" question. A cancel goes back to the address with the
//! reason of the first try (it never asks again), and it never touches the stored answer of another server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};
use std::time::Duration;
use swiftly_desktop::live::Core;
use swiftly_desktop::login_screen::Pending;
use swiftly_net::{ErrorKind, MockTransport, url_error};
use swiftly_settings::{KeyValueStore, Value};

/// One test at a time: the config directory override is process-wide.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const KEY: &str = "unsichereServer";

fn core(tag: &str) -> Arc<Core> {
    let dir = std::env::temp_dir().join(format!("swiftly-u7-9-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mock = MockTransport::new().route_error(
        "System/Info/Public",
        ErrorKind::Network {
            code: url_error::CANNOT_CONNECT_TO_HOST,
        },
    );
    let core = swiftly_desktop::store::open_in_config_dir(&dir, || Core::open_with(Some(mock)));
    Arc::new(core.expect("core"))
}

fn answer<T>(p: Pending<T>) -> T {
    p.0.recv_timeout(Duration::from_secs(10)).expect("answer")
}

fn stored(core: &Core) -> String {
    match core.settings.get(KEY) {
        Some(Value::Str(s)) => s,
        _ => String::new(),
    }
}

#[test]
fn cancel_goes_back_with_the_first_reason_and_does_not_ask_again() {
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let core = core("cancel");
    let backend = core.sign_in_backend();
    let first = answer(backend.connect("media.example.com")).expect_err("refused");
    assert!(
        backend.take_insecure().is_some(),
        "a public host asks first"
    );

    let after = answer(backend.insecure_answer("media.example.com", false))
        .expect_err("cancel shows the error");
    assert_eq!(after, first, "the reason of the first try is shown");
    assert!(
        backend.take_insecure().is_none(),
        "a cancel does not ask again"
    );
    assert!(
        !stored(&core).contains("media.example.com"),
        "a cancel is never stored: {}",
        stored(&core)
    );
}

/// A cancel for server B leaves the stored `allow` of server A (the desktop path of `insecure_answer`).
#[test]
fn cancel_on_server_b_keeps_the_allow_of_server_a() {
    use swiftly_net::InsecureChoice::Allow;
    let _one = ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let core = core("keep-a");
    let raw = swiftly_vm::choice_put("", "http://a.example.com", Allow);
    core.settings.set(KEY, Value::Str(raw)).expect("seed");
    let backend = core.sign_in_backend();
    answer(backend.connect("b.example.com")).expect_err("refused");
    assert!(backend.take_insecure().is_some());
    answer(backend.insecure_answer("b.example.com", false)).expect_err("cancel");
    let raw = stored(&core);
    assert_eq!(
        swiftly_vm::choice_get(&raw, "http://a.example.com"),
        Some(Allow),
        "{raw}"
    );
    assert_eq!(
        swiftly_vm::choice_get(&raw, "http://b.example.com"),
        None,
        "{raw}"
    );
}
