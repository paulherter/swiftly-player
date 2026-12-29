//! A film that is on the device plays from its file, whatever way led to Play, and no stream is
//! asked for. The stop is kept without network and goes to the server when it is back.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::downloads_screen::DownloadsScreen;
use swiftly_desktop::live::Core;
use swiftly_desktop::live_downloads::{downloads_dir, note_file_failed, remember_stop};
use swiftly_desktop::live_play::{PlayRequest, Prepared};
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{PlayMethod, ReportPlan, ServerKind, Session, TrackIndices};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{AccountRef, ReportKind, ReportMessage};

/// A server with the films `f1`-`f3`, each stopped at 300 s. While `down` it hangs up on everyone. Notes every request line.
struct Server {
    down: AtomicBool,
    asked: Mutex<Vec<String>>,
}

impl Server {
    fn start() -> (Arc<Server>, String) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let me = Arc::new(Server {
            down: AtomicBool::new(false),
            asked: Mutex::new(Vec::new()),
        });
        let server = Arc::clone(&me);
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                if server.down.load(Ordering::SeqCst) {
                    continue;
                }
                let server = Arc::clone(&server);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 16384];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_string();
                    let line = head.lines().next().unwrap_or_default().to_owned();
                    let film = |id: &str| {
                        format!(
                            r#"{{"Id":"{id}","Name":"Film {id}","Type":"Movie","RunTimeTicks":72000000000,"UserData":{{"PlaybackPositionTicks":3000000000,"Played":false,"IsFavorite":false}}}}"#
                        )
                    };
                    let body = ["f1", "f2", "f3"]
                        .iter()
                        .find(|id| line.contains(&format!("Items/{id}?")))
                        .map_or_else(
                            || r#"{"Items":[],"TotalRecordCount":0}"#.to_owned(),
                            |id| film(id),
                        );
                    server.asked.lock().unwrap().push(line);
                    let _ = write!(
                        s,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                });
            }
        });
        (me, format!("http://{addr}"))
    }

    fn asked_for(&self, part: &str) -> bool {
        self.asked.lock().unwrap().iter().any(|l| l.contains(part))
    }

    fn wait_for(&self, part: &str) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if self.asked_for(part) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
}

fn prepare(core: &Core, id: &str, since: f64) -> Result<Prepared, String> {
    let req = PlayRequest {
        item_id: id.into(),
        since,
        source_id: None,
    };
    core.prepare_play(&core.account().unwrap(), req)
        .0
        .recv_timeout(Duration::from_secs(20))
        .unwrap()
}

/// Address and start second of the file a title plays from.
fn file_start(p: Result<Prepared, String>) -> (String, f64) {
    let p = p.unwrap();
    let r = p.ready().unwrap();
    (r.address().to_owned(), r.start_at())
}

/// Runs test `name` again in a process with an empty profile; `true` in the outer process, which then is done.
fn ran_in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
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
    true
}

/// A signed-in app with three finished films; the file of `f3` is gone.
fn app() -> (Arc<Server>, Arc<Core>, AccountRef) {
    let (server, address) = Server::start();
    let core = Arc::new(Core::open().unwrap());
    let session = Session {
        access_token: "tok".into(),
        user_id: "u1".into(),
        user_name: "demo".into(),
        server_url: address,
        kind: ServerKind::Jellyfin,
    };
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(
            vec![(
                ServerKind::Jellyfin,
                AccountBundle::new(Account::new(session)),
            )],
            ServerKind::Jellyfin,
        ),
    );
    let account = core.account().unwrap();
    let key = account.key();
    let list: Vec<serde_json::Value> = ["f1", "f2", "f3"]
        .iter()
        .map(|id| {
            serde_json::json!({
                "id": id, "konto": key, "art": "film", "titel": format!("Film {id}"),
                "laufzeitTicks": 72_000_000_000_i64, "container": "mp4", "bytes": 4, "geladen": 4,
                "stand": "fertig", "gesehen": false, "angelegt": 819_650_463.5, "nochAufDemServer": true
            })
        })
        .collect();
    let dir = downloads_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("liste.json"), serde_json::to_vec(&list).unwrap()).unwrap();
    let items = swiftly_downloads::load_list(std::fs::read(dir.join("liste.json")).ok().as_deref());
    assert_eq!(items.items.len(), 3, "the list is readable");
    for i in items.items.iter().filter(|i| i.id != "f3") {
        std::fs::write(dir.join(i.file_name()), b"film").unwrap();
    }
    (server, core, account)
}

/// The chosen quality is for the server's stream; the file on the device plays as it is.
#[test]
fn a_file_on_the_device_ignores_the_chosen_quality() {
    use swiftly_settings::{KeyValueStore, Value};
    if ran_in_child("a_file_on_the_device_ignores_the_chosen_quality") {
        return;
    }
    let (server, core, _) = app();
    core.settings
        .set("immerDirectPlay", Value::Bool(false))
        .unwrap();
    core.settings.set("bitratenGrenze", Value::Int(8)).unwrap();
    let (url, _) = file_start(prepare(&core, "f1", -1.0));
    assert!(url.starts_with("file:"), "{url}");
    assert!(!server.asked_for("PlaybackInfo"), "a plan was asked for");
}

#[test]
fn a_film_on_the_device_plays_its_file() {
    if ran_in_child("a_film_on_the_device_plays_its_file") {
        return;
    }
    let (server, core, account) = app();
    let key = account.key();
    // With the server: the file, from the position the server has, and no stream is asked for.
    let (url, at) = file_start(prepare(&core, "f1", -1.0));
    assert!(url.starts_with("file:"), "{url}");
    assert!((at - 300.0).abs() < 0.01, "starts at {at}");
    assert_eq!(file_start(prepare(&core, "f1", 42.0)).1, 42.0);
    assert!(!server.asked_for("PlaybackInfo"), "a plan was asked for");
    assert!(!server.asked_for("/Videos/"), "a stream was asked for");

    // The file is gone, or did not open before: the server is asked for the stream.
    let _ = prepare(&core, "f3", -1.0);
    assert!(server.asked_for("f3/PlaybackInfo"), "no stream for f3");
    note_file_failed("f2");
    let _ = prepare(&core, "f2", -1.0);
    assert!(server.asked_for("f2/PlaybackInfo"), "no stream for f2");

    // Without the server: the stop is kept, and the film goes on from there.
    server.down.store(true, Ordering::SeqCst);
    core.live_reporter(&account).unwrap().report(ReportMessage {
        kind: ReportKind::Stop,
        item_id: "f1".into(),
        plan: ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: PlayMethod::DirectPlay,
        },
        seconds: 1200.0,
        tracks: TrackIndices::default(),
        runtime_ms: None,
        live_stream_id: None,
    });
    remember_stop(&key, "f1", 12_000_000_000);
    let kept = || {
        swiftly_settings::KeyValueStore::get(&*core.settings, "pending.reports")
            .is_some_and(|v| format!("{v:?}").contains("f1"))
    };
    let until = Instant::now() + Duration::from_secs(20);
    while !kept() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(kept(), "the stop was not kept");
    let (url, at) = file_start(prepare(&core, "f1", -1.0));
    assert!(url.starts_with("file:"), "{url}");
    assert!((at - 1200.0).abs() < 0.01, "offline it starts at {at}");

    // The server is back: the app sends the stop by itself and forgets it.
    server.down.store(false, Ordering::SeqCst);
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let _suite = Suite::new_live(env, Cx::new(), Arc::clone(&core));
    assert!(
        server.wait_for("Sessions/Playing/Stopped"),
        "the kept stop was not sent"
    );
    let until = Instant::now() + Duration::from_secs(10);
    while kept() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!kept(), "the sent stop is still kept");
}

#[test]
fn a_film_in_downloads_opens_its_title_page_and_plays_without_a_server() {
    if ran_in_child("a_film_in_downloads_opens_its_title_page_and_plays_without_a_server") {
        return;
    }
    let (server, core, account) = app();
    // A real film: a file libmpv cannot open hands over to the stream at once, and that has no server here.
    let film = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../xtask/assets/fixture-clip.mp4");
    for file in std::fs::read_dir(downloads_dir()).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_some_and(|e| e == "mp4") {
            std::fs::copy(&film, &file).unwrap();
        }
    }
    // Downloads are off until the user enables them; the page leaves at once while they are.
    swiftly_settings::KeyValueStore::set(
        &*core.settings,
        "downloadsAn",
        swiftly_settings::Value::Bool(true),
    )
    .unwrap();
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut suite = Suite::new_live(env, Cx::new(), Arc::clone(&core));
    let clock = Instant::now();
    let now = || clock.elapsed().as_secs_f64() * 1000.0;
    let run_until = |s: &mut Suite, secs: f64, done: &dyn Fn(&mut Suite) -> bool| {
        let until = now() + secs * 1000.0;
        while now() < until {
            let _ = s.frame(now());
            if done(s) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        false
    };
    run_until(&mut suite, 1.0, &|_| false);
    server.down.store(true, Ordering::SeqCst);
    let vm = swiftly_desktop::live_downloads::shared(&core, &account);
    suite.show_downloads(DownloadsScreen::over(env, Cx::new(), vm), now());
    run_until(&mut suite, 1.0, &|_| false);
    server.asked.lock().unwrap().clear();
    suite.downloads().unwrap().press("row:f1");
    assert!(
        run_until(&mut suite, 5.0, &|s| s.downloads().is_none()
            && s.detail_frame_of("play").is_some()),
        "the title page did not open"
    );
    assert!(!suite.player_open(), "the click does not play");
    run_until(&mut suite, 1.0, &|_| false);
    if cfg!(feature = "mpv") {
        let f = suite.detail_frame_of("play").unwrap();
        let (x, y) = (f[0] + f[2] / 2.0, f[1] + f[3] / 2.0);
        let t = now();
        suite.touch_down(x, y, t);
        suite.touch_up(x, y, t + 40.0);
        assert!(
            run_until(&mut suite, 10.0, &|s| s.player_open()),
            "Play did not open the player"
        );
    } else {
        // Without the video engine: what Play asks for is the file.
        let (url, _) = file_start(prepare(&core, "f1", -1.0));
        assert!(url.starts_with("file:"), "{url}");
        suite.back(now());
        assert!(
            run_until(&mut suite, 5.0, &|s| s.downloads().is_some()),
            "Back did not lead to Downloads"
        );
    }
}
