//! r12-r8: a refused token on a page names its own cause on the desktop. The transport keeps why the last page request
//! failed (`net::page_failure`), so the pages say "Anmeldung abgelehnt" instead of "Server ist abgetaucht"; a 401 also leads
//! into the u7-5b sign-in-again route. A 403 is no refused token: the page quotes the server's sentence and only retries; a good answer clears it.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::net::{page_failure, trouble_words};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_net::{HttpRequest, HttpResponse, HttpTransport, Method, MockTransport};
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
                &swiftly_test_support::test_name(
                    module_path!(),
                    "a_refused_token_on_a_page_reads_as_refused_and_a_401_leads_into_sign_in",
                ),
                "--nocapture",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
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
            .route(
                "/Items/hours",
                403,
                "User is not allowed access at this time.",
            )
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
    // The same page, while the server says that it is starting.
    let own = "Die Titel kommen gerade nicht an.";
    let words = || trouble_words(page_failure(), own, "127.0.0.1").0;
    assert_eq!(words(), "Server ist abgetaucht");
    // The page shows the account's server; the other one on the same machine is not meant.
    swiftly_desktop::desk::set_card(swiftly_desktop::desk::Card::account(
        "anna",
        "http://127.0.0.1:1",
    ));
    let server = "http://127.0.0.1:1".parse().expect("url");
    let other = "http://127.0.0.1:2".parse().expect("url");
    let answer = |status, body: &str| Ok(HttpResponse::new(status, body));
    swiftly_net::note_start(&other, &answer(503, r#"{"code":"starting"}"#));
    assert_eq!(words(), "Server ist abgetaucht");
    swiftly_net::note_start(&server, &answer(503, r#"{"code":"starting"}"#));
    assert_eq!(words(), "Der Server startet gerade");
    swiftly_net::note_start(&server, &answer(200, "{}"));
    assert_eq!(words(), "Server ist abgetaucht");
    ask("gone");
    assert_eq!(
        page_failure(),
        LoadFailure::Failed(FailKind::Forbidden),
        "403 is neither a dead server nor a refused sign-in"
    );
    assert_eq!(
        trouble_words(page_failure(), "", "Server"),
        (
            "Nicht verfügbar".to_owned(),
            "Das hat nicht geklappt.".to_owned()
        )
    );
    ask("hours");
    assert_eq!(
        trouble_words(page_failure(), "", "Server").1,
        "Zu dieser Zeit darfst du nicht auf Swiftly zugreifen."
    );
    assert!(!core.take_revoked(), "a 403 does not drop the account");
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
