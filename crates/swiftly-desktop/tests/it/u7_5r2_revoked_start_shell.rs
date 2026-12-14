//! u7-5 round 2, through the real app shell (`Suite::new_live`, the same object the window runs): the server refuses
//! the token of the only account. The shell must land on the accounts page with the notice and the greyed row (not on
//! the first-run "Was läuft bei dir?" page), the row is a real control that opens that server's sign-in, and a restart
//! (a new core and shell over the same store) lands on the same page. Runs in a child process with a temporary
//! `SWIFTLY_CONFIG_DIR` (file secrets). Software only, no window.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::MockTransport;
use swiftly_ui::{Cx, Env, Idiom};

const TEST: &str = "a_refused_token_lands_on_the_accounts_page_with_a_tappable_row";
const STEP: f64 = 1000.0 / 60.0;

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn labels(s: &mut Suite) -> Vec<String> {
    let (_, nodes) = s.a11y_nodes();
    let built = swiftly_desktop::a11y_bridge::build("", &nodes, 1.0);
    built
        .update
        .nodes
        .iter()
        .filter_map(|(_, x)| x.label().map(str::to_owned))
        .collect()
}

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop)
}

#[test]
fn a_refused_token_lands_on_the_accounts_page_with_a_tappable_row() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-u7-5r2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args(["--exact", TEST, "--nocapture", "--test-threads=1"])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{text}");
        return;
    }
    let core = Arc::new(
        Core::open_with(Some(MockTransport::new().route("Users/ben", 401, "{}"))).expect("core"),
    );
    let mut all = ServerBundles::default();
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "t-ben".into(),
            user_id: "ben".into(),
            user_name: "ben".into(),
            server_url: "http://127.0.0.1:1".into(),
            kind: ServerKind::Emby,
        }),
    );
    save_bundles(&*core.secrets, &all);

    // The start: the stored token is refused by the session check.
    let mut s = Suite::new_live(env(), Cx::deterministic(), Arc::clone(&core));
    let mut now = 0.0;
    run_for(&mut s, &mut now, 3000.0);
    let seen = labels(&mut s);
    let said = |l: &[String], t: &str| l.iter().any(|x| x.contains(t));
    let notice = s.login_notice().unwrap_or_default();
    assert!(
        notice.contains("Die Anmeldung gilt nicht mehr"),
        "notice missing: {notice:?} {seen:?}"
    );
    assert!(said(&seen, "Emby"), "row missing: {seen:?}");
    assert!(
        !said(&seen, "Was läuft bei dir"),
        "first-run page shown: {seen:?}"
    );

    // A restart over the same store lands on the same page.
    drop(s);
    let core2 = Arc::new(Core::open().expect("core"));
    let mut s = Suite::new_live(env(), Cx::deterministic(), core2);
    let mut now = 0.0;
    run_for(&mut s, &mut now, 2000.0);
    let seen = labels(&mut s);
    let notice = s.login_notice().unwrap_or_default();
    assert!(
        notice.contains("Die Anmeldung gilt nicht mehr"),
        "after restart: {notice:?} {seen:?}"
    );
    assert!(said(&seen, "Emby"), "after restart: {seen:?}");
    assert!(!said(&seen, "Was läuft bei dir"), "after restart: {seen:?}");

    // The row is a control: a tap opens the Emby sign-in (the Emby address step, not the kind picker). Since the u7-5 prefill the field already carries the revoked
    // server's address from the core, so the page is recognised by that address, not by the empty-field placeholder.
    let f = s
        .top_frame_of("needs:0")
        .unwrap_or_else(|| panic!("the row has no control key; page shows {seen:?}"));
    let (x, y) = (f[0] + f[2] * 0.5, f[1] + f[3] * 0.5);
    s.pointer_move(x, y, now);
    s.touch_down(x, y, now);
    now += 60.0;
    s.touch_up(x, y, now);
    run_for(&mut s, &mut now, 1500.0);
    let after = labels(&mut s);
    assert!(
        s.form_open() == Some("login")
            && said(&after, "http://127.0.0.1:1")
            && !said(&after, "emby.beispiel.de")
            && !said(&after, "Plex (Beta)"),
        "the tap did not open the Emby address step: {after:?}"
    );
}
