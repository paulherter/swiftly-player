//! Every step of the sign-in flow carries the title and lines of the approved Login design
//! (`Design-Arbeit/login/iphone-login.html`, screens LG-01..LG-11): the shell draws them and holds no text.

use swiftly_jellyfin::{LoginCode, ServerKind, Session};
use swiftly_l10n::{Locale, Translator};
use swiftly_net::{CertificateReason, ErrorKind};
use swiftly_vm::login_flow::{CheckedServer, Entry, Event, LoginFlow, Secret, Step, WhoUser};
use swiftly_vm::plex_sign_in::{
    PlexAnswer, PlexProfileChoice, PlexServerChoice, PlexSignInProblem,
};

const ADDR: &str = "jf.example.com";

fn tr(code: &str) -> Translator {
    Translator::new(Locale::parse(code))
}

fn who_user(id: &str) -> WhoUser {
    WhoUser {
        id: id.into(),
        name: id.into(),
        image: None,
        passwordless: false,
    }
}

fn mark(f: &LoginFlow) -> u64 {
    match f.step() {
        Step::Checking { mark, .. } => *mark,
        other => panic!("not checking: {other:?}"),
    }
}

fn checking(kind: ServerKind) -> LoginFlow {
    let mut f = LoginFlow::start(Entry::FirstRun).0;
    f.reduce(Event::PickKind(kind));
    f.reduce(Event::EditAddress(ADDR.into()));
    f.reduce(Event::Connect);
    f
}

fn answered(kind: ServerKind, result: Result<CheckedServer, ErrorKind>) -> LoginFlow {
    let mut f = checking(kind);
    let m = mark(&f);
    f.reduce(Event::Checked { mark: m, result });
    f
}

fn server(kind: ServerKind) -> CheckedServer {
    CheckedServer {
        kind,
        name: "Home".into(),
        version: Some("10.9".into()),
    }
}

fn who(entry: Entry) -> LoginFlow {
    let mut f = LoginFlow::start(entry).0;
    if matches!(f.step(), Step::Welcome { .. }) {
        f = answered(ServerKind::Jellyfin, Ok(server(ServerKind::Jellyfin)));
    } else {
        let m = mark(&f);
        f.reduce(Event::Checked {
            mark: m,
            result: Ok(server(ServerKind::Jellyfin)),
        });
    }
    f.reduce(Event::UsersLoaded(vec![who_user("anna"), who_user("ben")]));
    f.reduce(Event::QuickOffered(true));
    f.reduce(Event::FoundShown);
    f
}

fn profile(id: &str, protected: bool) -> PlexProfileChoice {
    PlexProfileChoice {
        id: id.into(),
        name: id.into(),
        image: None,
        protected,
    }
}

fn plex_waiting(code: Option<&str>) -> LoginFlow {
    let mut f = LoginFlow::start(Entry::FirstRun).0;
    f.reduce(Event::PickKind(ServerKind::Plex));
    f.reduce(Event::Plex(PlexAnswer::Waiting {
        url: Some("u".into()),
        code: code.map(str::to_owned),
        seconds_left: 300,
    }));
    f
}

fn plex_profiles() -> LoginFlow {
    let mut f = plex_waiting(None);
    f.reduce(Event::Plex(PlexAnswer::Profiles {
        account: Some("paul".into()),
        profiles: vec![profile("a", false), profile("b", true)],
    }));
    f
}

fn plex_servers() -> LoginFlow {
    let mut f = plex_profiles();
    f.reduce(Event::PlexPickProfile("a".into()));
    f.reduce(Event::Plex(PlexAnswer::Servers {
        account: None,
        profile: Some("a".into()),
        servers: vec![PlexServerChoice {
            id: "s".into(),
            name: "s".into(),
            shared_by: None,
            local: false,
            online: true,
        }],
    }));
    f
}

fn cert(reason: CertificateReason) -> LoginFlow {
    answered(ServerKind::Jellyfin, Err(ErrorKind::Certificate(reason)))
}

fn password(editable: bool) -> LoginFlow {
    if editable {
        let mut f = answered(ServerKind::Jellyfin, Ok(server(ServerKind::Jellyfin)));
        f.reduce(Event::UsersLoaded(Vec::new()));
        f.reduce(Event::FoundShown);
        f
    } else {
        let mut f = who(Entry::FirstRun);
        f.reduce(Event::PickUser("anna".into()));
        f
    }
}

fn code(with_code: bool) -> LoginFlow {
    let mut f = who(Entry::FirstRun);
    f.reduce(Event::UseQuickConnect);
    if with_code {
        f.reduce(Event::CodeStarted(Ok(LoginCode {
            code: "123456".into(),
            confidential: "c".into(),
        })));
    }
    f
}

fn signed_in() -> LoginFlow {
    let mut f = password(false);
    f.reduce(Event::EditPassword(Secret::new("pw")));
    f.reduce(Event::SignIn);
    f.reduce(Event::SignedIn(Ok(Session {
        access_token: "t".into(),
        user_id: "u".into(),
        user_name: "anna".into(),
        server_url: "https://jf.example.com".into(),
        kind: ServerKind::Jellyfin,
    })));
    f
}

/// (label, flow, title, line, note) in German, as the design words them.
#[allow(clippy::type_complexity)]
fn table() -> Vec<(
    &'static str,
    LoginFlow,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
)> {
    let trust = "Dem Zertifikat des Servers wird nicht vertraut. Meist ist es selbst erstellt. Nimm im WLAN die http-Adresse oder gib dem Server ein echtes Zertifikat, etwa von Let’s Encrypt.";
    vec![
        (
            "welcome",
            LoginFlow::start(Entry::FirstRun).0,
            "Welchen Server hast du?",
            None,
            None,
        ),
        (
            "add server",
            LoginFlow::start(Entry::AddServer).0,
            "Server hinzufügen",
            Some("Deine anderen Server bleiben angemeldet."),
            None,
        ),
        (
            "address",
            {
                let mut f = LoginFlow::start(Entry::FirstRun).0;
                f.reduce(Event::PickKind(ServerKind::Jellyfin));
                f
            },
            "Wo steht dein Server?",
            None,
            None,
        ),
        (
            "checking",
            checking(ServerKind::Jellyfin),
            "Server wird geprüft",
            None,
            None,
        ),
        (
            "found",
            answered(ServerKind::Jellyfin, Ok(server(ServerKind::Jellyfin))),
            "Server gefunden",
            None,
            None,
        ),
        (
            "wrong kind emby",
            answered(ServerKind::Jellyfin, Ok(server(ServerKind::Emby))),
            "Dein Server nutzt Emby",
            Some(
                "Du hast Jellyfin gewählt, unter dieser Adresse läuft aber Emby. Du meldest dich dort genauso mit Name und Passwort an.",
            ),
            None,
        ),
        (
            "wrong kind plex",
            answered(ServerKind::Emby, Ok(server(ServerKind::Plex))),
            "Dein Server nutzt Plex",
            Some(
                "Du hast Emby gewählt, unter dieser Adresse läuft aber Plex. Bei Plex meldest du dich mit deinem Plex-Konto an.",
            ),
            None,
        ),
        (
            "insecure",
            answered(
                ServerKind::Jellyfin,
                Err(ErrorKind::Network { code: -1004 }),
            ),
            "Verbindung ist nicht verschlüsselt",
            Some("jf.example.com nutzt nur http. Dein Passwort geht dann ungeschützt durchs Netz."),
            None,
        ),
        (
            "cert trust",
            cert(CertificateReason::NotTrusted),
            "Unbekanntes Zertifikat",
            Some(trust),
            Some("Zertifikat von jf.example.com"),
        ),
        (
            "cert expired",
            cert(CertificateReason::Expired),
            "Zertifikat abgelaufen",
            Some(
                "Das Zertifikat des Servers ist abgelaufen. Erneuere es auf dem Server, dann geht es wieder.",
            ),
            Some("Zertifikat von jf.example.com"),
        ),
        (
            "cert not yet",
            cert(CertificateReason::AppliesNotYet),
            "Zertifikat gilt noch nicht",
            Some(
                "Das Zertifikat des Servers gilt noch nicht. Prüf die Uhrzeit auf dem Server und auf deinem Gerät.",
            ),
            Some("Zertifikat von jf.example.com"),
        ),
        (
            "cert other address",
            cert(CertificateReason::OtherAddress),
            "Zertifikat passt nicht",
            Some(
                "Das Zertifikat des Servers gehört zu einer anderen Adresse. Nimm die Adresse, für die es ausgestellt ist.",
            ),
            Some("Zertifikat von jf.example.com"),
        ),
        (
            "cert otherwise",
            cert(CertificateReason::Otherwise),
            "Zertifikat nicht akzeptiert",
            Some(
                "Die sichere Verbindung zum Server kommt nicht zustande. Nimm im WLAN die http-Adresse oder prüf das Zertifikat auf dem Server.",
            ),
            Some("Zertifikat von jf.example.com"),
        ),
        (
            "unreachable",
            answered(
                ServerKind::Jellyfin,
                Err(ErrorKind::Network { code: -1001 }),
            ),
            "Server ist nicht erreichbar",
            Some(
                "Unter dieser Adresse antwortet gerade nichts. Prüf, ob der Server an ist und ob dein Gerät im selben Netz ist.",
            ),
            None,
        ),
        ("who", who(Entry::FirstRun), "Wer schaut?", None, None),
        (
            "who, add account",
            who(Entry::AddAccount {
                server: ADDR.into(),
                kind: ServerKind::Jellyfin,
            }),
            "Wer kommt dazu?",
            None,
            None,
        ),
        (
            "password of a listed user",
            password(false),
            "anna",
            None,
            None,
        ),
        (
            "password, name typed",
            password(true),
            "Anmelden",
            None,
            None,
        ),
        (
            "code being fetched",
            code(false),
            "Dein Code",
            Some(
                "Öffne Jellyfin auf einem anderen Gerät und gib ihn unter Profil › Quick Connect ein.",
            ),
            Some("Code wird geholt"),
        ),
        (
            "code shown",
            code(true),
            "Dein Code",
            Some(
                "Öffne Jellyfin auf einem anderen Gerät und gib ihn unter Profil › Quick Connect ein.",
            ),
            Some("Warte auf Freigabe"),
        ),
        (
            "plex opening",
            {
                let mut f = LoginFlow::start(Entry::FirstRun).0;
                f.reduce(Event::PickKind(ServerKind::Plex));
                f
            },
            "Bei Plex anmelden",
            None,
            Some("Dein Passwort sieht Swiftly nie."),
        ),
        (
            "plex link without a code",
            plex_waiting(None),
            "Bei Plex anmelden",
            None,
            Some("Dein Passwort sieht Swiftly nie."),
        ),
        (
            "plex link with a code",
            plex_waiting(Some("7KQ2")),
            "Bei Plex anmelden",
            Some("Oder gib ihn am Laptop auf plex.tv/link ein."),
            Some("Dein Passwort sieht Swiftly nie."),
        ),
        ("plex profiles", plex_profiles(), "Wer schaut?", None, None),
        (
            "plex pin",
            {
                let mut f = plex_profiles();
                f.reduce(Event::PlexPickProfile("b".into()));
                f
            },
            "b",
            Some("PIN eingeben"),
            None,
        ),
        (
            "plex servers",
            plex_servers(),
            "Welcher Server?",
            None,
            None,
        ),
        (
            "plex failed",
            {
                let mut f = plex_waiting(None);
                f.reduce(Event::Plex(PlexAnswer::Expired));
                f
            },
            "Die Anmeldung ist abgelaufen",
            Some("Der Code war zu lange offen. Hol dir einfach einen neuen."),
            None,
        ),
        ("welcome in", signed_in(), "Hallo, anna", None, None),
    ]
}

#[test]
fn every_step_has_the_title_and_lines_of_the_design() {
    let de = tr("de");
    for (label, flow, title, line, note) in table() {
        assert!(!flow.title(&de).is_empty(), "{label}: empty title");
        assert_eq!(flow.title(&de), title, "{label}: title");
        assert_eq!(flow.line(&de).as_deref(), line, "{label}: line");
        assert_eq!(flow.note(&de).as_deref(), note, "{label}: note");
    }
}

#[test]
fn english_and_russian_have_their_own_words_for_every_text() {
    let de = tr("de");
    for lang in ["en", "ru"] {
        let t = tr(lang);
        for (label, flow, _, line, note) in table() {
            // User and host names pass through unchanged; every other text must differ from German.
            let user_title = matches!(label, "password of a listed user" | "plex pin");
            if !user_title && flow.title(&de) != "Welchen Server hast du?" {
                assert_ne!(flow.title(&t), flow.title(&de), "{lang} {label}: title");
            }
            if line.is_some() {
                let got = flow.line(&t).unwrap_or_default();
                assert!(!got.is_empty(), "{lang} {label}: line");
                assert_ne!(Some(got), flow.line(&de), "{lang} {label}: line is German");
            }
            if note.is_some() {
                let got = flow.note(&t).unwrap_or_default();
                assert!(!got.is_empty(), "{lang} {label}: note");
                assert_ne!(Some(got), flow.note(&de), "{lang} {label}: note is German");
            }
        }
    }
}

#[test]
fn the_plex_account_name_is_a_field_of_its_own() {
    assert_eq!(plex_profiles().account(), Some("paul"));
    assert_eq!(LoginFlow::start(Entry::FirstRun).0.account(), None);
}

#[test]
fn a_plex_failure_title_is_the_problem_headline() {
    let de = tr("de");
    let (headline, _) = PlexSignInProblem::Expired.texts(&de);
    let mut f = plex_waiting(None);
    f.reduce(Event::Plex(PlexAnswer::Expired));
    assert_eq!(f.title(&de), headline);
}

#[test]
fn a_certificate_card_names_the_server() {
    let de = tr("de");
    let f = cert(CertificateReason::Expired);
    assert_eq!(f.certificate_host().as_deref(), Some("jf.example.com"));
    assert_eq!(
        f.note(&de).as_deref(),
        Some("Zertifikat von jf.example.com")
    );
    assert_eq!(
        f.note(&tr("ru")).as_deref(),
        Some("Сертификат от jf.example.com")
    );
    // Another step names no certificate host.
    assert_eq!(checking(ServerKind::Jellyfin).certificate_host(), None);
}

#[test]
fn the_pages_after_the_check_keep_the_server_card() {
    let f = who(Entry::FirstRun);
    assert!(matches!(f.step(), Step::Who { .. }));
    let card = f.checked_server().expect("card after the check");
    assert_eq!(card.name, "Home");
    assert!(card.address.contains(ADDR), "{}", card.address);
    // Nothing checked yet: no card.
    assert!(
        LoginFlow::start(Entry::FirstRun)
            .0
            .checked_server()
            .is_none()
    );
}
