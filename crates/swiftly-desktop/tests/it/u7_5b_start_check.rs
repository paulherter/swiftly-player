//! u7-5b: the session check at the start: a refused token of the active account leads into the same state.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::MockTransport;

#[test]
fn the_start_check_drops_a_refused_token_into_sign_in_again() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-u7-5b-s-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                &swiftly_test_support::test_name(
                    module_path!(),
                    "the_start_check_drops_a_refused_token_into_sign_in_again",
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
    core.check_session();
    for _ in 0..100 {
        if core.take_revoked() {
            assert_eq!(core.needs_sign_in(), vec![ServerKind::Emby]);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("the start check never told the shell");
}
