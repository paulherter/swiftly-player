//! u6b-4 round 7: through the real shell (`Suite::new_live`, a stored Plex account, the xtask fixture with its plex.tv
//! "down" switch) a failed refresh of the Merkliste shows a notice and keeps the old list, the notice withdraws itself,
//! and a failed Merken on a title page shows the error text. Needs `target/debug/xtask` (`cargo build -p xtask`);
//! without it the test says so and passes. Runs in a child process with a temporary `SWIFTLY_CONFIG_DIR`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::a11y_bridge;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const TEST: &str = "a_failed_merken_and_a_failed_list_refresh_say_so_on_the_desktop";
const STEP: f64 = 1000.0 / 60.0;

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn post(addr: &str, path: &str) {
    let host = addr.trim_start_matches("http://");
    let mut s = std::net::TcpStream::connect(host).expect("fixture");
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut sink = String::new();
    let _ = s.read_to_string(&mut sink);
}

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn labels(s: &Suite) -> Vec<String> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    built
        .update
        .nodes
        .iter()
        .filter_map(|(_, x)| x.label().map(str::to_owned))
        .collect()
}

fn has(s: &Suite, part: &str) -> bool {
    labels(s).iter().any(|l| l.contains(part))
}

fn tap_matching(s: &mut Suite, now: &mut f64, part: &str) -> bool {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label().is_some_and(|l| l.contains(part)))
        .map(|(i, _)| i.0);
    let Some(&(x, y)) = id.and_then(|i| built.centres.get(&i)) else {
        return false;
    };
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 80.0;
    true
}

/// The plex.tv redirect to the fixture server exists only in builds with debug assertions (`test_hook_release_guard`): in a
/// release build this test would ask the real plex.tv.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the plex.tv redirect is not in release builds: run without --release"
)]
fn a_failed_merken_and_a_failed_list_refresh_say_so_on_the_desktop() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        // The profile folder of this very test binary (`<target>/debug/deps/<exe>`): works with any CARGO_TARGET_DIR.
        let xtask = std::env::current_exe()
            .unwrap()
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap()
            .join("xtask");
        if !xtask.exists() {
            // Same rule as the other live tests: a missing fixture server is "not checked", which fails under
            // SWIFTLY_REQUIRE=1 (CI), instead of a panic that reads like a broken feature.
            swiftly_test_support::skip!(format!(
                "build xtask first (cargo build -p xtask): {xtask:?}"
            ));
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let addr = format!("http://127.0.0.1:{port}");
        let _fx = Fixture(
            Command::new(&xtask)
                .args(["fixture-server", "--port", &port.to_string()])
                .env("SWIFTLY_FIXTURE_ID", "fx-r7")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("fixture"),
        );
        std::thread::sleep(std::time::Duration::from_millis(800));
        let dir = std::env::temp_dir().join(format!("swiftly-u6b4-r7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &swiftly_test_support::test_name(module_path!(), TEST),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .env("SWIFTLY_PLEX_FIXTURE", &addr)
            .env("SWIFTLY_R7_ADDR", &addr)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        println!("{text}");
        assert!(out.status.success(), "{text}");
        return;
    }
    let addr = std::env::var("SWIFTLY_R7_ADDR").unwrap();
    post(&addr, "/__plextv/reset");
    let core = Arc::new(Core::open().unwrap());
    let mut account = Account::new(Session {
        access_token: "SERVER-TOKEN".into(),
        user_id: "u1".into(),
        user_name: "Paul".into(),
        server_url: addr.clone(),
        kind: ServerKind::Plex,
    });
    account.plex = Some(
        serde_json::from_value(serde_json::json!({
            "machineIdentifier": "plexfx", "serverName": "Wohnzimmer", "accountToken": "acct-token"
        }))
        .unwrap(),
    );
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(
            vec![(ServerKind::Plex, AccountBundle::new(account))],
            ServerKind::Plex,
        ),
    );
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = Suite::new_live(env, Cx::deterministic(), core);
    let mut now = 0.0;
    run_for(&mut s, &mut now, 3000.0);

    // 1. The Merkliste loads (plex.tv up): the seed has "Plex Drei" and "Plex Zwei" of this server.
    assert!(s.goto_tab(4, now));
    run_for(&mut s, &mut now, 3000.0);
    assert!(
        has(&s, "Plex Drei"),
        "the Merkliste did not load: {:?}",
        labels(&s)
    );

    // 2. plex.tv goes down, the list reloads: the old list stays and a notice says so ...
    post(&addr, "/__plextv/down");
    s.watch().vm().send(swiftly_vm::LibraryIntent::Load);
    run_for(&mut s, &mut now, 1500.0);
    assert!(
        has(&s, "Plex Drei"),
        "the old list must stay: {:?}",
        labels(&s)
    );
    assert!(
        has(&s, "Keine Verbindung"),
        "no notice for the failed refresh: {:?}",
        labels(&s)
    );
    // The refusal is said once: the strip under the pills, not also the hint strip at the bottom (r12 `told_toggle` + r8).
    assert_eq!(
        labels(&s)
            .iter()
            .filter(|l| l.contains("Keine Verbindung"))
            .count(),
        1,
        "the notice is told twice: {:?}",
        labels(&s)
    );
    // ... and withdraws itself after about three seconds.
    run_for(&mut s, &mut now, 3500.0);
    assert!(
        !has(&s, "Keine Verbindung"),
        "the notice stayed: {:?}",
        labels(&s)
    );
    assert!(s.watch().vm().status().toggle_error.is_none());
    post(&addr, "/__plextv/up");

    // 3. Filme: open "Plex Eins" (not on the watchlist), plex.tv down, press Merken: the title page says why not.
    assert!(s.goto_tab(1, now));
    run_for(&mut s, &mut now, 2500.0);
    assert!(
        tap_matching(&mut s, &mut now, "Plex Eins"),
        "{:?}",
        labels(&s)
    );
    run_for(&mut s, &mut now, 2000.0);
    assert!(s.title_open());
    post(&addr, "/__plextv/down");
    let before = labels(&s);
    assert!(tap_matching(&mut s, &mut now, "Merken"), "{before:?}");
    run_for(&mut s, &mut now, 2000.0);
    let after = labels(&s);
    let fresh: Vec<&String> = after.iter().filter(|l| !before.contains(l)).collect();
    assert!(
        fresh.iter().any(|l| l.contains("Der Server hat")),
        "a failed Merken shows no error text; new labels: {fresh:?}"
    );
}
