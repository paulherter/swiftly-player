//! A server that says it is starting: the words in the place of "Server ist abgetaucht", the pace of the next try, and the
//! sign-in. Every server has a name of its own here, because its word is kept for the whole process.

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::{Locale, Translator};
use swiftly_net::{ErrorKind, HttpResponse, Url, note_start, url_error};
use swiftly_vm::login_flow::{Entry, Event, LoginFlow, Step};
use swiftly_vm::{FailKind, LoadFailure, server_retry_after};

const CODE: &str = r#"{"code":"starting","message":"Der Server startet gerade.","requestId":""}"#;

fn starts(host: &str, wait: &str) {
    let answer = HttpResponse::new(503, CODE).with_header("Retry-After", wait);
    note_start(&at(host), &Ok(answer));
}

fn at(host: &str) -> Url {
    match Url::parse(&format!("https://{host}:8096")) {
        Ok(url) => url,
        Err(e) => panic!("{host}: {e}"),
    }
}

#[test]
fn the_page_says_that_the_server_starts_and_keeps_its_pace() {
    let host = "page-starts.test";
    let silent = [LoadFailure::Offline, LoadFailure::Failed(FailKind::Server)];
    let gone = swiftly_l10n::tr("Server ist abgetaucht");
    let starting = swiftly_l10n::tr("Der Server startet gerade");
    let address = format!("https://{host}:8096");
    let words = |f: LoadFailure| f.copy_at(host, Some(&address)).0;
    for f in silent {
        assert_eq!(words(f), gone);
    }
    assert!((server_retry_after(4, Some(&address)) - 30.0).abs() < f64::EPSILON);

    starts(host, "12");
    for f in silent {
        assert_eq!(words(f), starting);
        // Another server on the same machine, and a page that does not know the address.
        assert_eq!(
            f.copy_at(host, Some(&format!("https://{host}:8097"))).0,
            gone
        );
        assert_eq!(f.copy_at(host, None).0, gone);
    }
    for kind in [FailKind::Denied, FailKind::Unreadable, FailKind::Forbidden] {
        assert_ne!(words(LoadFailure::Failed(kind)), starting, "{kind:?}");
    }
    // The server's wait, not the schedule, however often it was asked.
    for tries in [0, 4, 100] {
        assert!((server_retry_after(tries, Some(&address)) - 12.0).abs() < f64::EPSILON);
    }
    // A page of another server, or of one it does not know, keeps the schedule.
    for page in [Some("https://other.test:8096"), None] {
        assert!((server_retry_after(0, page) - 3.0).abs() < f64::EPSILON);
    }

    // A request that runs into its time limit does not change the words.
    let silent = ErrorKind::Network {
        code: url_error::TIMED_OUT,
    };
    note_start(&at(host), &Err(silent));
    assert_eq!(words(LoadFailure::Offline), starting);
    // An answer ends them.
    note_start(&at(host), &Ok(HttpResponse::new(200, "{}")));
    assert_eq!(words(LoadFailure::Offline), gone);
    assert!((server_retry_after(0, Some(&address)) - 3.0).abs() < f64::EPSILON);

    the_address_page_says_it_too();
}

/// The shells hand the sign-in the status alone.
fn the_address_page_says_it_too() {
    let tr = Translator::new(Locale::parse("de"));
    let page = |address: &str| {
        let mut f = LoginFlow::start(Entry::FirstRun).0;
        f.reduce(Event::PickKind(ServerKind::Jellyfin));
        f.reduce(Event::EditAddress(address.to_owned()));
        f.reduce(Event::Connect);
        let Step::Checking { mark, .. } = f.step() else {
            panic!("not checking: {:?}", f.step());
        };
        let mark = *mark;
        f.reduce(Event::Checked {
            mark,
            result: Err(ErrorKind::Http {
                status: 503,
                body: None,
            }),
        });
        assert_eq!(f.step().name(), "Unreachable");
        (f.title(&tr), f.line(&tr))
    };
    let host = "sign-in-starts.test";
    let address = format!("https://{host}:8096");
    let refused = tr.t("Der Server hat die Anfrage abgelehnt");
    assert_eq!(page(&address).0, refused);
    starts(host, "5");
    assert_eq!(
        page(&format!("https://{host}:8097")).0,
        refused,
        "another server there"
    );
    assert_eq!(
        page(&address),
        (
            tr.t("Der Server startet gerade"),
            Some(tr.t("Versuch es gleich nochmal."))
        )
    );
    note_start(&at(host), &Ok(HttpResponse::new(200, "{}")));

    let body = Some(CODE.to_owned());
    assert_eq!(
        swiftly_l10n::error_text::readable_error(&tr, &ErrorKind::Http { status: 503, body }),
        tr.t("Der Server startet gerade")
    );
}
