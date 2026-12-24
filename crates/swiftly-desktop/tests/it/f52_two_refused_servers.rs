//! F-52, through the real app shell: two Jellyfin servers have refused their accounts. The first page has a row for each,
//! told apart by the address, and each row opens the sign-in of its own server. Runs in a child process with a temporary
//! `SWIFTLY_CONFIG_DIR` (file secrets). Software only, no window, nothing listens at the addresses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use swiftly_accounts::{
    Account, ServerBundles, add_account, load_bundles, save_bundles, sign_out_revoked,
};
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const TEST: &str = "each_refused_server_has_its_own_way_back";
const STEP: f64 = 1000.0 / 60.0;
const SERVERS: [&str; 2] = ["http://127.0.0.1:1", "http://127.0.0.1:2"];

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn says(s: &mut Suite, text: &str) -> bool {
    let (_, nodes) = s.a11y_nodes();
    swiftly_desktop::a11y_bridge::build("", &nodes, 1.0)
        .update
        .nodes
        .iter()
        .filter_map(|(_, x)| x.label().or(x.value()))
        .any(|t| t.contains(text))
}

#[test]
fn each_refused_server_has_its_own_way_back() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-f52-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                &swiftly_test_support::test_name(module_path!(), TEST),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let core = Arc::new(Core::open().expect("core"));
    let mut all = ServerBundles::default();
    // The last one is in use and refused first, so the rows come in the order of `SERVERS`.
    for url in SERVERS.iter().rev() {
        add_account(
            &mut all,
            Account::new(Session {
                access_token: format!("t-{url}"),
                user_id: "anna".into(),
                user_name: "anna".into(),
                server_url: (*url).into(),
                kind: ServerKind::Jellyfin,
            }),
        );
    }
    for _ in SERVERS {
        let key = all.active().expect("an account").active_id().to_owned();
        assert!(sign_out_revoked(&mut all, &key).is_some());
    }
    save_bundles(&*core.secrets, &all);

    let mut s = Suite::new_live(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        Arc::clone(&core),
    );
    let mut now = 0.0;
    run_for(&mut s, &mut now, 2000.0);
    for (i, url) in SERVERS.iter().enumerate() {
        let row = format!("needs:{}", core.sign_in_rows()[i].row_key());
        let f = s.top_frame_of(&row).expect("a row each");
        assert!(says(&mut s, url), "the row names {url}");
        let (x, y) = (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5);
        s.pointer_move(x, y, now);
        s.touch_down(x, y, now);
        now += 60.0;
        s.touch_up(x, y, now);
        run_for(&mut s, &mut now, 1500.0);
        let again = s.top_frame_of("again").expect("the sign-in is open");
        let middle = again[0] + again[2] * 0.5;
        assert!(
            (middle - 640.0).abs() < 1.0,
            "the page is as wide as the window, its middle is at {middle}"
        );
        assert!(says(&mut s, url), "row {i} opens {url}");
        assert!(!says(&mut s, SERVERS[1 - i]), "and no other server");
        assert!(says(&mut s, "anna"), "and says whose account it is");
        assert!(s.back(now));
        run_for(&mut s, &mut now, 1500.0);
    }

    // Signed in at the second one: only the first still waits, beside the account.
    let mut all = load_bundles(&*core.secrets);
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "new".into(),
            user_id: "anna".into(),
            user_name: "anna".into(),
            server_url: SERVERS[1].into(),
            kind: ServerKind::Jellyfin,
        }),
    );
    save_bundles(&*core.secrets, &all);
    let left: Vec<_> = core
        .sign_in_rows()
        .into_iter()
        .filter_map(|r| r.hint.map(|h| h.server_url))
        .collect();
    assert_eq!(left, [SERVERS[0]]);
    // The start says nothing about it, the accounts page does.
    assert_eq!(core.unreadable_notice(), None);
    assert!(core.sign_in_notice().is_some());
}
