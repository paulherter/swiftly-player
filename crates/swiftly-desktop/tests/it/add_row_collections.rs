//! "Reihe hinzufügen" on the real server path: the page offers the account's collections next to its libraries, as the
//! Mac does (`AppModel.startSelection()`). The desktop asked for the libraries only, so no collection could be put on
//! Home and the "Sammlungen" group of the page never appeared.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::home_choices::{HomeChoices, LiveChoices, Offer};
use swiftly_desktop::home_data::{self, Scenario};
use swiftly_desktop::live::{self, Core, Wiring};
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_library::start_libraries::StartLibrary;
use swiftly_vm::{HomeEdit, HomeIntent, SettingsIntent};

/// Two libraries, and either the folder of the collections among the visible views or only among the hidden ones.
fn views(collections_visible: bool, asked_with_hidden: bool) -> String {
    let mut v = vec![
        r#"{"Id":"lib-m","Name":"Filme","Type":"CollectionFolder","CollectionType":"movies"}"#,
        r#"{"Id":"lib-mu","Name":"Musik","Type":"CollectionFolder","CollectionType":"music"}"#,
    ];
    if collections_visible || asked_with_hidden {
        v.push(
            r#"{"Id":"lib-c","Name":"Sammlungen","Type":"CollectionFolder","CollectionType":"boxsets"}"#,
        );
    }
    format!(
        r#"{{"Items":[{}],"TotalRecordCount":{}}}"#,
        v.join(","),
        v.len()
    )
}

fn serve(collections_visible: bool) -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let body = if target.contains("Views") {
                    views(
                        collections_visible,
                        target.to_lowercase().contains("includehidden=true"),
                    )
                } else if target.contains("IncludeItemTypes=BoxSet") {
                    r#"{"Items":[{"Id":"box","Name":"Nordlicht-Reihe","Type":"BoxSet"},{"Id":"pair","Name":"Zwei Filme","Type":"BoxSet"}],"TotalRecordCount":2}"#.to_owned()
                } else if let Some(ids) = target.split("&Ids=").nth(1) {
                    // Start asks for the names of the chosen entries first.
                    let ids = ids.split('&').next().unwrap_or("");
                    let found: Vec<String> = ids
                        .split(',')
                        .map(|id| {
                            let (name, kind) = match id {
                                "lib-m" => ("Filme", "CollectionFolder"),
                                "box" => ("Nordlicht-Reihe", "BoxSet"),
                                "pair" => ("Zwei Filme", "BoxSet"),
                                _ => ("Film", "Movie"),
                            };
                            format!(r#"{{"Id":"{id}","Name":"{name}","Type":"{kind}"}}"#)
                        })
                        .collect();
                    format!(
                        r#"{{"Items":[{}],"TotalRecordCount":{}}}"#,
                        found.join(","),
                        found.len()
                    )
                } else if let Some(parent) = target.split("ParentId=").nth(1) {
                    let n = match parent.split('&').next() {
                        Some("box" | "lib-m") => 3,
                        Some("pair") => 2,
                        _ => 0,
                    };
                    let films: Vec<String> = (1..=n)
                        .map(|i| format!(r#"{{"Id":"m{i}","Name":"Film {i}","Type":"Movie"}}"#))
                        .collect();
                    format!(
                        r#"{{"Items":[{}],"TotalRecordCount":{n}}}"#,
                        films.join(",")
                    )
                } else {
                    r#"{"Items":[],"TotalRecordCount":0}"#.to_owned()
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    format!("http://{addr}")
}

/// The app signed in to this server.
fn signed_in(server: &str) -> Arc<Core> {
    let core = Arc::new(Core::open_with(None).unwrap());
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(
            vec![(
                ServerKind::Jellyfin,
                AccountBundle::new(Account::new(Session {
                    access_token: "TOKEN".into(),
                    user_id: "u1".into(),
                    user_name: "Anna".into(),
                    server_url: server.to_owned(),
                    kind: ServerKind::Jellyfin,
                })),
            )],
            ServerKind::Jellyfin,
        ),
    );
    core
}

/// What the page offers on this server, in its order.
fn offered(core: &Arc<Core>) -> Vec<StartLibrary> {
    let choices = LiveChoices::new(Arc::clone(core));
    choices.load_libraries();
    let t = Instant::now();
    loop {
        match choices.libraries() {
            Offer::Ready(l) => return l,
            Offer::Failed => panic!("the server did not answer"),
            _ => {}
        }
        assert!(t.elapsed() < Duration::from_secs(10), "no answer");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Runs the test again in a process with its own settings folder.
fn alone(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return true;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), name),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    swiftly_test_support::assert_one_test_ran(&out);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    false
}

#[test]
fn the_page_offers_the_collections_of_the_server() {
    if !alone("the_page_offers_the_collections_of_the_server") {
        return;
    }
    assert_eq!(
        offered(&signed_in(&serve(true))),
        [
            StartLibrary::new("lib-m", "Filme", false),
            StartLibrary::new("lib-c", "Sammlungen", false),
            StartLibrary::new("box", "Nordlicht-Reihe", true),
            StartLibrary::new("pair", "Zwei Filme", true),
        ]
    );
}

/// Collections hidden in Jellyfin stay hidden here too (`CollectionDirectory::hidden`).
#[test]
fn hidden_collections_are_not_offered() {
    if !alone("hidden_collections_are_not_offered") {
        return;
    }
    assert_eq!(
        offered(&signed_in(&serve(false))),
        [StartLibrary::new("lib-m", "Filme", false)]
    );
}

/// The chosen rows Start shows (id and title), loaded afresh from the stored settings.
fn on_start(core: &Arc<Core>) -> Vec<(String, String)> {
    let cx = swiftly_ui::Cx::deterministic();
    let device = swiftly_images::Device::Mac;
    let loader = swiftly_images::ImageLoader::new(Arc::clone(&core.net), None, device);
    let hub = swiftly_desktop::hub::ImageHub::new(Box::new(loader), &cx, 1.0, device);
    let account = core.account().expect("stored account");
    live::install(Some(Rc::new(Wiring::new(Arc::clone(core), account, hub))));
    let home = home_data::home_vm(Scenario::Ready);
    home.send(HomeIntent::Load);
    home_data::wait_settled(&home);
    let rows = home
        .rails()
        .rails
        .iter()
        .filter(|r| r.id.starts_with("library:"))
        .map(|r| (r.id.clone(), r.title.clone()))
        .collect();
    live::install(None);
    rows
}

fn edit(core: &Arc<Core>, e: HomeEdit) {
    let env = swiftly_ui::Env::new(
        swiftly_layout::Size::new(1280.0, 800.0),
        1.0,
        swiftly_ui::Idiom::Desktop,
    );
    SettingsScreen::live(env, swiftly_ui::Cx::deterministic(), core, true)
        .vm()
        .send(SettingsIntent::Home(e))
        .unwrap();
}

/// The whole way of a chosen collection: added it stands on Start from its first title on, it can be moved, the choice
/// and its place outlive a restart, and removed it is gone.
#[test]
fn a_chosen_collection_stands_on_start_moves_survives_a_restart_and_goes() {
    if !alone("a_chosen_collection_stands_on_start_moves_survives_a_restart_and_goes") {
        return;
    }
    let server = serve(true);
    let films = ("library:lib-m".to_owned(), "Filme".to_owned());
    let set = ("library:box".to_owned(), "Nordlicht-Reihe".to_owned());

    let core = signed_in(&server);
    for l in offered(&core) {
        if l.id != "lib-c" {
            edit(&core, HomeEdit::AddLibrary(l));
        }
    }
    // "Zwei Filme" has two titles: a chosen row shows from the first one.
    let pair = ("library:pair".to_owned(), "Zwei Filme".to_owned());
    assert_eq!(on_start(&core), [films.clone(), set.clone(), pair.clone()]);

    edit(
        &core,
        HomeEdit::Drop {
            source: set.0.clone(),
            onto: films.0.clone(),
        },
    );
    assert_eq!(on_start(&core), [set.clone(), films.clone(), pair.clone()]);

    drop(core);
    let core = Arc::new(Core::open_with(None).unwrap());
    assert_eq!(
        on_start(&core),
        [set, films.clone(), pair.clone()],
        "after a restart"
    );

    edit(&core, HomeEdit::RemoveLibrary("box".into()));
    assert_eq!(on_start(&core), [films, pair]);
}
