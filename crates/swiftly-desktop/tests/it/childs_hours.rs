//! The Swiftly Engine answers 403 to everything outside a child's hours. Neither a page nor the check at the start may drop
//! the account; the same token works again when the hours begin. A 401 still ends in "sign in again" (`u7_5b_*`).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, load_bundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{HttpRequest, HttpTransport, Method, MockTransport};

#[test]
fn a_403_after_the_childs_hours_keeps_account_and_token() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-hours-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                // With the module: `--exact` on the bare name runs no test and still ends well.
                "childs_hours::a_403_after_the_childs_hours_keeps_account_and_token",
                "--nocapture",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        let ran = String::from_utf8_lossy(&out.stdout).contains("1 passed");
        assert!(
            out.status.success() && ran,
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let core = Core::open_with(Some(
        MockTransport::new()
            .route("Users/ben", 403, "{}")
            .route("/Items/evening", 403, "{}")
            .route("/Items/morning", 200, "{}"),
    ))
    .expect("core");
    let mut all = ServerBundles::default();
    add_account(
        &mut all,
        Account::new(Session {
            access_token: "t-ben".into(),
            user_id: "ben".into(),
            user_name: "ben".into(),
            server_url: "http://127.0.0.1:1".into(),
            kind: ServerKind::Jellyfin,
        }),
    );
    save_bundles(&*core.secrets, &all);
    let token = || {
        load_bundles(&*core.secrets)
            .active()
            .map(|b| b.active().session.access_token.clone())
    };
    let rt = core.runtime_handle();
    let ask = |name: &str| {
        let url = format!("http://127.0.0.1:1/Items/{name}");
        let mut r = HttpRequest::new(Method::Get, url.parse().expect("url"));
        r.set_header("X-Emby-Token", &token().expect("still signed in"));
        rt.block_on(core.net.send(r)).expect("answered").status
    };
    assert_eq!(ask("evening"), 403);
    core.check_session();
    for _ in 0..20 {
        assert!(!core.take_revoked(), "a 403 dropped the account");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(core.needs_sign_in().is_empty());
    assert_eq!(token().as_deref(), Some("t-ben"));
    assert_eq!(ask("morning"), 200, "goes on with the token it had");
}
