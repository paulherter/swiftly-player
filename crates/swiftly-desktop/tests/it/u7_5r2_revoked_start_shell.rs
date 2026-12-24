//! u7-5 round 2, through the real app shell (`Suite::new_live`, the same object the window runs): the server refuses
//! the token of the only account. The shell must say so: the welcome page carries the notice and a row for that server above
//! the choice of a server, as on the Mac (`FirstStartView`), the row is a real control that opens that server's sign-in and
//! back leads to the page again, and a restart (a new core and shell over the same store) lands on the same page. Runs in a child process with a temporary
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
        // A static text is the value of its node, a control's name its label.
        .filter_map(|(_, x)| x.label().or(x.value()).map(str::to_owned))
        .collect()
}

fn env() -> Env {
    Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop)
}

/// Runs `name` again in a child process with a store of its own. `true` in the parent (the child did the work).
fn in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-u7-5r2-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().expect("exe"))
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), name),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .expect("child");
    let _ = std::fs::remove_dir_all(&dir);
    swiftly_test_support::assert_one_test_ran(&out);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    true
}

fn account(kind: ServerKind, user: &str) -> Account {
    Account::new(Session {
        access_token: format!("t-{user}"),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "http://127.0.0.1:1".into(),
        kind,
    })
}

#[test]
fn a_refused_token_is_told_with_a_tappable_row() {
    if in_child("a_refused_token_is_told_with_a_tappable_row") {
        return;
    }
    let core = Arc::new(
        Core::open_with(Some(MockTransport::new().route("Users/ben", 401, "{}"))).expect("core"),
    );
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Emby, "ben"));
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
        s.top_frame_of("kind:0").is_some(),
        "the choice of a server is missing: {seen:?}"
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
    assert!(
        s.top_frame_of("kind:0").is_some(),
        "after restart: {seen:?}"
    );

    // The row is a control: a tap opens the Emby sign-in (the Emby address step, not the kind picker). Since the u7-5 prefill the field already carries the revoked
    // server's address from the core, so the page is recognised by that address, not by the empty-field placeholder.
    let row = format!("needs:{}", core.sign_in_rows()[0].row_key());
    let f = s
        .top_frame_of(&row)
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

    // Back leads to the page with the row, not to an empty window.
    assert!(s.back(now));
    run_for(&mut s, &mut now, 1500.0);
    let again = labels(&mut s);
    assert!(
        s.top_frame_of(&row).is_some() && s.top_frame_of("kind:0").is_some(),
        "back did not lead to the welcome page: {again:?}"
    );
}

/// F-52: the server refuses the account in use and another one takes over. The profile opens with "Konto", with a row for
/// the refused server and the sentence that says what happened, not the old accounts page over the whole window.
#[test]
fn a_refused_token_with_another_account_opens_the_profile() {
    if in_child("a_refused_token_with_another_account_opens_the_profile") {
        return;
    }
    let core = Arc::new(
        Core::open_with(Some(MockTransport::new().route("Users/ben", 401, "{}"))).expect("core"),
    );
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    save_bundles(&*core.secrets, &all);
    // Two people: "Wer schaut?" would stand over the page.
    let _ = swiftly_settings::Settings::new(swiftly_desktop::settings_screen::Mem::shared(Arc::<
        swiftly_settings::JsonFileStore,
    >::clone(
        &core.settings,
    )))
    .set(&swiftly_settings::keys::ASK_PROFILE_AT_LAUNCH, false);

    let mut s = Suite::new_live(env(), Cx::deterministic(), Arc::clone(&core));
    let mut now = 0.0;
    run_for(&mut s, &mut now, 3000.0);
    let seen = labels(&mut s);
    assert_eq!(core.accounts_list().len(), 1, "anna stays signed in");
    assert_eq!(s.form_open(), Some("settings"), "{seen:?}");
    assert!(
        s.top_frame_of("go:account-add").is_some(),
        "Konto: {seen:?}"
    );
    let row = format!("needs:{}", core.sign_in_rows()[0].row_key());
    assert!(s.top_frame_of(&row).is_some(), "row missing: {seen:?}");
    assert!(
        seen.iter()
            .any(|l| l.contains("Die Anmeldung gilt nicht mehr")),
        "notice missing: {seen:?}"
    );
    assert!(s.back(now));
    run_for(&mut s, &mut now, 1500.0);
    assert_eq!(s.form_open(), None, "back leads to Start");
}
