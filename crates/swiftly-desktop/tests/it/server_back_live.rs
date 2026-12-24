//! F-355 on the real way (the Windows run of 23.12.): Filme is open with its first titles, the server goes away, the user
//! scrolls on, the server is there again. The next page and the pictures that failed meanwhile came only after a click on
//! "Erneut versuchen": a page with titles counted as answered. The server is a socket of this process; it breaks every
//! connection off while it is away.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::shortcuts::ScrollKey;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

#[derive(Clone)]
struct Server {
    url: String,
    away: Arc<AtomicBool>,
    /// Every request target, and whether the server was away for it.
    log: Arc<Mutex<Vec<(String, bool)>>>,
}

/// The number `name` has in the query of `target`.
fn number(target: &str, name: &str) -> Option<usize> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|q| {
        let (k, v) = q.split_once('=')?;
        k.eq_ignore_ascii_case(name).then(|| v.parse().ok())?
    })
}

impl Server {
    /// `total` movies with a poster each, handed out in the pages the app asks for.
    fn new(total: usize) -> Server {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let me = Server {
            url: format!("http://{}", l.local_addr().unwrap()),
            away: Arc::default(),
            log: Arc::default(),
        };
        let server = me.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let me = server.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let head = String::from_utf8_lossy(&buf[..n]).to_string();
                    let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                    let away = me.away.load(SeqCst);
                    me.log.lock().unwrap().push((target.clone(), away));
                    if away {
                        return;
                    }
                    let body = if target.contains("/Items") && !target.contains("/Images/") {
                        let from = number(&target, "StartIndex").unwrap_or(0).min(total);
                        let to = (from + number(&target, "Limit").unwrap_or(total)).min(total);
                        let movies: Vec<String> = (from..to)
                            .map(|i| {
                                format!(
                                    r#"{{"Id":"m{i}","Name":"Film {i}","Type":"Movie","ProductionYear":2000,"ImageTags":{{"Primary":"p{i}"}},"UserData":{{"IsFavorite":false,"Played":false}}}}"#
                                )
                            })
                            .collect();
                        format!(
                            r#"{{"Items":[{}],"TotalRecordCount":{total}}}"#,
                            movies.join(",")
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
        me
    }

    fn asked(&self, what: impl Fn(&str, bool) -> bool) -> Vec<String> {
        let log = self.log.lock().unwrap();
        log.iter()
            .filter(|(t, away)| what(t, *away))
            .map(|(t, _)| t.clone())
            .collect()
    }

    /// The posters whose request broke off.
    fn lost(&self) -> Vec<String> {
        let mut all = self.asked(|t, away| away && t.contains("/Images/Primary"));
        all.sort();
        all.dedup();
        all
    }
}

/// Runs `name` in a child with a settings folder and a picture cache of its own; `true` in that child.
fn in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return true;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-return-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), name),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .env("SWIFTLY_CACHE_DIR", dir.join("cache"))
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

/// The app on Filme, its first titles loaded.
struct App {
    s: Suite,
    now: f64,
}

impl App {
    fn on_movies(server: &Server) -> App {
        let core = Arc::new(Core::open().unwrap());
        let session = Session {
            access_token: "tok".into(),
            user_id: "u1".into(),
            user_name: "demo".into(),
            server_url: server.url.clone(),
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
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let s = Suite::new_live(env, Cx::deterministic(), core);
        let mut a = App { s, now: 0.0 };
        a.run(1000.0);
        assert!(a.s.run_command("cmd.movies", a.now));
        a.wait("the first titles", |a| a.says("Film 0"));
        a.run(1000.0);
        a
    }

    /// Frames in step with the real clock: the app asks its server on real threads.
    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now += STEP;
            let _ = self.s.frame(self.now);
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    fn says(&self, text: &str) -> bool {
        let (_, nodes) = self.s.a11y_nodes();
        swiftly_desktop::a11y_bridge::build("", &nodes, 1.0)
            .update
            .nodes
            .iter()
            .filter_map(|(_, x)| x.label().or(x.value()))
            .any(|l| l.contains(text))
    }

    fn wait(&mut self, what: &str, ready: impl Fn(&App) -> bool) {
        let began = Instant::now();
        while !ready(self) {
            assert!(
                began.elapsed() < Duration::from_secs(45),
                "{what} never came"
            );
            self.run(100.0);
        }
    }

    /// To the end of the titles that are there; new pictures are asked for once the page rests.
    fn go_to_the_end(&mut self) {
        assert!(self.s.scroll_key(ScrollKey::End, self.now));
        self.run(1500.0);
    }
}

/// The run of the report: a next page is due.
#[test]
fn a_server_that_returns_fills_the_open_page_again() {
    if !in_child("a_server_that_returns_fills_the_open_page_again") {
        return;
    }
    let server = Server::new(300);
    let mut a = App::on_movies(&server);
    server.away.store(true, SeqCst);
    // The next page fails, whichever it is.
    a.go_to_the_end();
    a.wait("Erneut versuchen", |a| {
        a.says(swiftly_l10n::tr("Erneut versuchen"))
    });
    // The page may stand at its end already, then the key has nothing to move.
    let _ = a.s.scroll_key(ScrollKey::End, a.now);
    a.run(1500.0);
    let further = |t: &str| {
        t.contains("/Items") && !t.contains("/Images/") && number(t, "StartIndex") > Some(0)
    };
    let failed = server.asked(|t, away| away && further(t));
    let lost = server.lost();
    assert!(!failed.is_empty(), "no next page was asked for");
    assert!(lost.len() >= 6, "a row of posters failed: {lost:?}");

    server.log.lock().unwrap().clear();
    server.away.store(false, SeqCst);
    // Nobody touches the window.
    a.wait("the next page", |_| {
        !server.asked(|t, away| !away && further(t)).is_empty()
    });
    a.wait("the end of the notice", |a| {
        !a.says(swiftly_l10n::tr("Erneut versuchen"))
    });
    a.wait("the posters that failed", |_| {
        let again = server.asked(|t, away| !away && lost.iter().any(|l| l == t));
        again.len() >= 6
    });
}

/// Every title is there and only pictures failed: no page has anything left to ask for, the app's own requests notice the return.
#[test]
fn a_page_with_all_its_titles_gets_its_missing_pictures() {
    if !in_child("a_page_with_all_its_titles_gets_its_missing_pictures") {
        return;
    }
    let server = Server::new(50);
    let mut a = App::on_movies(&server);
    server.away.store(true, SeqCst);
    a.go_to_the_end();
    a.wait("lost posters", |_| server.lost().len() >= 6);
    // The server is away long enough for one of the app's own requests to find that out.
    a.wait("a request of the app itself", |_| {
        !server
            .asked(|t, away| away && !t.contains("/Images/"))
            .is_empty()
    });
    a.run(500.0);
    let lost = server.lost();
    server.log.lock().unwrap().clear();
    server.away.store(false, SeqCst);
    a.wait("the posters that failed", |_| {
        let again = server.asked(|t, away| !away && lost.iter().any(|l| l == t));
        again.len() >= 6
    });
}
