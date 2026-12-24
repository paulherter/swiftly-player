//! u7-5b: the first 401 on the active account's token puts that server into "Neu anmelden nötig" (the state of
//! u7-1b), without a second sign-in variant and without touching the other account.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::MockTransport;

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
fn the_first_401_on_the_active_token_leads_into_sign_in_again() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-u7-5b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                &swiftly_test_support::test_name(
                    module_path!(),
                    "the_first_401_on_the_active_token_leads_into_sign_in_again",
                ),
                "--nocapture",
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
    let core =
        Core::open_with(Some(MockTransport::new().route("Users/ben", 401, "{}"))).expect("core");
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    save_bundles(&*core.secrets, &all);

    let acc = core.account().expect("active account");
    let client = core.client_for(&acc).expect("client");
    let applies = core
        .runtime_handle()
        .block_on(client.session_applies_still());
    assert!(!applies);

    assert_eq!(core.needs_sign_in(), vec![ServerKind::Emby]);
    assert!(core.take_revoked(), "the shell is told once");
    assert!(!core.take_revoked());
    let notice = core.unreadable_notice().expect("a notice");
    assert!(notice.contains("Die Anmeldung gilt nicht mehr"), "{notice}");
    assert_eq!(core.accounts_list().len(), 1, "anna stays signed in");
}
