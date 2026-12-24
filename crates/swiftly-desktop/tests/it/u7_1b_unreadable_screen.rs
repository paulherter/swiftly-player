//! u7-1b: saved accounts that could not be read are told to the user on the accounts page the app opens at the start:
//! the notice names the server, the account stays listed as "Neu anmelden nötig". The page is rendered by the software
//! renderer; `U7B_SHOT=<file.png>` also writes the picture (proof run).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, bundle_storage_key, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::login_screen::{LoginScreen, SignInLine};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

fn account(kind: ServerKind, user: &str) -> Account {
    Account::new(Session {
        access_token: "t".into(),
        user_id: user.into(),
        user_name: user.into(),
        server_url: "http://127.0.0.1:1".into(),
        kind,
    })
}

#[test]
fn a_broken_emby_bundle_is_told_and_listed() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-u7-1b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                &swiftly_test_support::test_name(
                    module_path!(),
                    "a_broken_emby_bundle_is_told_and_listed",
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
    let core = Core::open().expect("core");
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    add_account(&mut all, account(ServerKind::Emby, "ben"));
    save_bundles(&*core.secrets, &all);
    core.secrets
        .set(bundle_storage_key(ServerKind::Emby), "{ half a bundle");

    // The start: Jellyfin is shown, Emby is named, nothing was switched silently.
    assert_eq!(core.needs_sign_in(), vec![ServerKind::Emby]);
    let notice = core.unreadable_notice().expect("a notice");
    assert!(notice.contains("Emby"), "{notice}");
    assert_eq!(
        core.accounts_list().len(),
        1,
        "only the readable account is switchable"
    );

    let env = Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop);
    let mut page = LoginScreen::with_accounts(
        env,
        Cx::deterministic(),
        vec![("anna".into(), "Jellyfin · http://127.0.0.1:1".into())],
        0,
    )
    .with_unreadable(
        vec![SignInLine {
            key: "emby".into(),
            name: "Emby".into(),
            under: "Neu anmelden nötig".into(),
        }],
        Some(notice.clone()),
    );
    let mut now = 0.0;
    for _ in 0..30 {
        now += 1000.0 / 60.0;
        let _ = page.frame(now);
    }
    let (list, _) = page.frame(now);
    let img = page.render_software(&list);
    if let Some(path) = std::env::var_os("U7B_SHOT") {
        img.write_png(std::path::Path::new(&path)).expect("png");
    }
    assert!(img.width > 0);
}
