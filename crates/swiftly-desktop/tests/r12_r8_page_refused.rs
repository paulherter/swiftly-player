//! r12-r8: a refused token on a page names its own cause on the desktop. The transport keeps why the last page request
//! failed (`net::page_failure`), so the pages say "Anmeldung abgelehnt" instead of "Server ist abgetaucht"; a 401 also leads
//! into the u7-5b sign-in-again route, a 403 only names the cause; a good answer clears it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::{page_failure, trouble_words};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{HttpRequest, HttpTransport, Method, MockTransport};
use swiftly_vm::{FailKind, LoadFailure};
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
fn a_refused_token_on_a_page_reads_as_refused_and_a_401_leads_into_sign_in() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-r12-r8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                "a_refused_token_on_a_page_reads_as_refused_and_a_401_leads_into_sign_in",
                "--nocapture",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    let core = Core::open_with(Some(
        MockTransport::new()
            .route("/Items/ok", 200, "{}")
            .route("/Items/gone", 403, "{}")
            .route("/Items/revoked", 401, "{}")
            .route("/Items/down", 502, "{}"),
    ))
    .expect("core");
    let mut all = ServerBundles::default();
    add_account(&mut all, account(ServerKind::Jellyfin, "anna"));
    save_bundles(&*core.secrets, &all);
    let rt = core.runtime_handle();
    let ask = |name: &str| {
        let mut r = HttpRequest::new(
            Method::Get,
            format!("http://127.0.0.1:1/Items/{name}")
                .parse()
                .expect("url"),
        );
        r.set_header("X-Emby-Token", "t-anna");
        rt.block_on(core.net.send(r)).expect("answered");
    };
    let denied = LoadFailure::Failed(FailKind::Denied);

    ask("ok");
    assert_eq!(page_failure(), LoadFailure::Offline, "nothing failed yet");
    ask("down");
    assert_eq!(page_failure(), LoadFailure::Failed(FailKind::Server));
    ask("gone");
    assert_eq!(
        page_failure(),
        denied,
        "403 is a refusal, not a dead server"
    );
    assert!(!core.take_revoked(), "a 403 does not drop the account");
    let (title, _) = trouble_words(page_failure(), "", "Server");
    assert_eq!(title, "Anmeldung abgelehnt");
    ask("ok");
    assert_eq!(
        page_failure(),
        LoadFailure::Offline,
        "a good answer clears it"
    );
    ask("revoked");
    assert_eq!(page_failure(), denied);
    assert!(
        core.take_revoked(),
        "a 401 opens the u7-5b sign-in-again route"
    );
}
