//! The live grid pages. The genre page over a server with more titles than one answer holds: scrolling to the end reaches every title, and the
//! number in the Back row is the server's (`GenreView.swift`). The desktop asked once for 200 titles and stopped there.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::{Core, Wiring};
use swiftly_desktop::pages_screen::PageScreen;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_ui::{Cx, Env, Idiom};

const TITLES: usize = 230;

struct Server {
    address: String,
    /// The (start, limit) of every request for titles.
    asked: Arc<Mutex<Vec<(usize, usize)>>>,
    down: Arc<AtomicBool>,
    /// The picture addresses that were asked for.
    pictures: Arc<Mutex<Vec<String>>>,
}

fn number(target: &str, name: &str) -> usize {
    target
        .split(name)
        .nth(1)
        .and_then(|t| t.split('&').next())
        .and_then(|t| t.parse().ok())
        .unwrap_or(0)
}

fn serve() -> Server {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", l.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let down = Arc::new(AtomicBool::new(false));
    let pictures = Arc::new(Mutex::new(Vec::new()));
    let (log, off, pics) = (Arc::clone(&asked), Arc::clone(&down), Arc::clone(&pictures));
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 8192];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let (mut status, mut body) =
                ("200 OK", r#"{"Items":[],"TotalRecordCount":0}"#.to_owned());
            if target.contains("/Images/") {
                pics.lock().unwrap().push(target.clone());
            } else if target.contains("/Playlists/") || target.contains("ParentId=list") {
                if off.load(Ordering::SeqCst) {
                    status = "404 Not Found";
                } else {
                    let films: Vec<String> = (0..9)
                        .map(|i| {
                            format!(
                                r#"{{"Id":"p{i}","Name":"Film {i}","Type":"Movie","ImageTags":{{"Primary":"tag{i}"}}}}"#
                            )
                        })
                        .collect();
                    body = format!(r#"{{"Items":[{}],"TotalRecordCount":9}}"#, films.join(","));
                }
            } else if target.contains("Genres=Drama") {
                let (start, limit) = (number(&target, "StartIndex="), number(&target, "Limit="));
                log.lock().unwrap().push((start, limit));
                if off.load(Ordering::SeqCst) {
                    status = "404 Not Found";
                } else {
                    let films: Vec<String> = (start..TITLES.min(start + limit))
                        .map(|i| format!(r#"{{"Id":"m{i}","Name":"Film {i}","Type":"Movie"}}"#))
                        .collect();
                    body = format!(
                        r#"{{"Items":[{}],"TotalRecordCount":{TITLES}}}"#,
                        films.join(",")
                    );
                }
            }
            let _ = write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    Server {
        address,
        asked,
        down,
        pictures,
    }
}

/// The open genre page of an app signed in to this server.
fn page(server: &Server) -> PageScreen {
    open(server, |env, cx, w| {
        PageScreen::genre_live(env, cx, w, "Drama")
    })
}

/// The open page of its playlist.
fn playlist(server: &Server) -> PageScreen {
    open(server, |env, cx, w| {
        PageScreen::playlist_live(env, cx, w, "list", "Abendprogramm", "movies")
    })
}

fn open(server: &Server, make: impl Fn(Env, Cx, &Wiring) -> PageScreen) -> PageScreen {
    // A folder per page: the tests of this file run side by side.
    static PAGES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "swiftly-genre-pages-{}-{}",
        std::process::id(),
        PAGES.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let core = swiftly_desktop::store::open_in_config_dir(&dir, || Core::open_with(None));
    let core = Arc::new(core.unwrap());
    save_bundles(
        &*core.secrets,
        &ServerBundles::new(
            vec![(
                ServerKind::Jellyfin,
                AccountBundle::new(Account::new(Session {
                    access_token: "TOKEN".into(),
                    user_id: "u1".into(),
                    user_name: "Anna".into(),
                    server_url: server.address.clone(),
                    kind: ServerKind::Jellyfin,
                })),
            )],
            ServerKind::Jellyfin,
        ),
    );
    let cx = Cx::deterministic();
    let device = swiftly_images::Device::Mac;
    let loader = swiftly_images::ImageLoader::new(Arc::clone(&core.net), None, device);
    let hub = swiftly_desktop::hub::ImageHub::new(Box::new(loader), &cx, 1.0, device);
    let account = core.account().expect("stored account");
    let w = Wiring::new(core, account, Rc::clone(&hub));
    let env = Env::new(
        swiftly_layout::Size::new(1280.0, 800.0),
        1.0,
        Idiom::Desktop,
    );
    let mut s = make(env, cx, &w).with_images(hub);
    let _ = s.frame(0.0);
    s.open(0.0);
    s
}

/// Draws frames until `done`, turning the wheel down when `scroll` is set.
fn until(s: &mut PageScreen, now: &mut f64, scroll: bool, done: impl Fn(&mut PageScreen) -> bool) {
    for _ in 0..1500 {
        *now += 16.0;
        if scroll {
            s.wheel_scroll(600.0, 500.0, 0.0, 240.0, *now);
        }
        let _ = s.frame(*now);
        if done(s) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
}

/// Every word a screen reader finds on the page.
fn words(s: &PageScreen) -> Vec<String> {
    fn walk(n: &swiftly_ui::a11y::A11yNode, out: &mut Vec<String>) {
        out.push(n.label.clone());
        n.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    s.a11y_nodes().iter().for_each(|n| walk(n, &mut out));
    out
}

#[test]
fn a_genre_with_more_than_200_titles_shows_every_one_and_their_number() {
    let server = serve();
    let mut s = page(&server);
    let mut now = 0.0;
    until(&mut s, &mut now, false, |s| s.frame_of("tile:0").is_some());
    let _ = s.frame(now + 1500.0);
    now += 1500.0;
    assert!(
        words(&s).iter().any(|l| l == "230 Titel"),
        "the number of titles stands in the Back row: {:?}",
        words(&s)
    );
    let last = format!("tile:{}", TITLES - 1);
    until(&mut s, &mut now, true, |s| s.frame_of(&last).is_some());
    assert!(
        s.frame_of(&last).is_some(),
        "the last title is reachable, asked: {:?}",
        server.asked.lock().unwrap()
    );
    // A page of 60 at a time, none twice, and nothing beyond the end.
    until(&mut s, &mut now, true, |_| false);
    assert_eq!(
        *server.asked.lock().unwrap(),
        [(0, 60), (60, 60), (120, 60), (180, 60)]
    );
}

/// The big title scrolls away with the posters: it keeps its distance to the first row and never stands on a picture.
#[test]
fn the_titles_of_genre_and_playlist_leave_with_the_posters() {
    let server = serve();
    for (name, first, mut s) in [
        ("Drama", "tile:0", page(&server)),
        ("Abendprogramm", "entry:0", playlist(&server)),
    ] {
        let mut now = 0.0;
        until(&mut s, &mut now, false, |s| s.frame_of(first).is_some());
        now += 1500.0;
        let _ = s.frame(now);
        // The distance from the title's lower edge to the first poster, and the title's place.
        let measure = |s: &mut PageScreen| {
            fn find(n: &swiftly_ui::a11y::A11yNode, name: &str) -> Option<[f32; 4]> {
                if n.role == swiftly_ui::a11y::Role::Heading && n.label == name {
                    return n.bounds;
                }
                n.children.iter().find_map(|c| find(c, name))
            }
            let title = s.a11y_nodes().iter().find_map(|n| find(n, name))?;
            Some((s.frame_of(first)?.y - title[1] - title[3], title[1]))
        };
        let (gap, top) = measure(&mut s).unwrap_or_else(|| {
            panic!(
                "{name}: the title and the first poster {:?}, on the page: {:?}",
                s.frame_of(first),
                words(&s)
            )
        });
        assert!(gap > 0.0, "{name}: {gap}");
        let mut lowest = top;
        for _ in 0..12 {
            now += 16.0;
            s.wheel_scroll(600.0, 500.0, 0.0, 10.0, now);
            let _ = s.frame(now);
            if let Some((g, y)) = measure(&mut s) {
                assert!((g - gap).abs() < 0.6, "{name}: {g} is not {gap}");
                lowest = lowest.min(y);
            }
        }
        assert!(lowest < top - 20.0, "{name}: the title stays at {lowest}");
    }
}

/// A page that fails stays away without an endless row of requests, and comes when the end is scrolled to again.
#[test]
fn a_failed_further_page_is_asked_again_only_after_scrolling_away() {
    let server = serve();
    let mut s = page(&server);
    let mut now = 0.0;
    until(&mut s, &mut now, false, |s| s.frame_of("tile:0").is_some());
    server.down.store(true, Ordering::SeqCst);
    until(&mut s, &mut now, true, |_| false);
    let further = |server: &Server| {
        let asked = server.asked.lock().unwrap();
        asked.iter().filter(|(start, _)| *start == 60).count()
    };
    assert_eq!(further(&server), 1);
    assert!(s.frame_of("tile:59").is_some(), "the titles stay");
    server.down.store(false, Ordering::SeqCst);
    for _ in 0..200 {
        now += 16.0;
        s.wheel_scroll(600.0, 500.0, 0.0, -400.0, now);
        let _ = s.frame(now);
    }
    until(&mut s, &mut now, true, |s| s.frame_of("tile:119").is_some());
    assert_eq!(further(&server), 2);
    assert!(s.frame_of("tile:119").is_some());
}

/// A genre page the server did not answer has "Erneut versuchen", which loads it.
#[test]
fn trying_again_loads_a_genre_page_that_failed() {
    let server = serve();
    server.down.store(true, Ordering::SeqCst);
    let mut s = page(&server);
    let mut now = 0.0;
    until(&mut s, &mut now, false, |s| s.frame_of("retry").is_some());
    server.down.store(false, Ordering::SeqCst);
    press_retry(&mut s, &mut now);
    until(&mut s, &mut now, false, |s| s.frame_of("tile:0").is_some());
    assert!(s.frame_of("tile:0").is_some());
}

fn press_retry(s: &mut PageScreen, now: &mut f64) {
    *now += 1500.0;
    let _ = s.frame(*now);
    let f = s.frame_of("retry").expect("Erneut versuchen");
    s.touch_down(f.x + 8.0, f.y + 8.0, *now);
    s.touch_up(f.x + 8.0, f.y + 8.0, *now + 40.0);
}

/// The entries of a playlist show their own posters, and a list the server did not answer for loads on "Erneut
/// versuchen". Both did nothing: the tiles were made without a picture, the button had no load behind it.
#[test]
fn a_playlist_shows_its_posters_and_loads_again_after_a_failure() {
    let server = serve();
    server.down.store(true, Ordering::SeqCst);
    let mut s = playlist(&server);
    let mut now = 0.0;
    until(&mut s, &mut now, false, |s| s.frame_of("retry").is_some());
    server.down.store(false, Ordering::SeqCst);
    press_retry(&mut s, &mut now);
    until(&mut s, &mut now, false, |s| s.frame_of("entry:0").is_some());
    assert!(s.frame_of("entry:0").is_some());
    let pictures = Arc::clone(&server.pictures);
    until(&mut s, &mut now, false, |_| {
        pictures.lock().unwrap().iter().any(|p| p.contains("/p0/"))
    });
    assert!(
        pictures.lock().unwrap().iter().any(|p| p.contains("/p0/")),
        "the first poster is asked for: {:?}",
        pictures.lock().unwrap()
    );
}
