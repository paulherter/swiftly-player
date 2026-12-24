//! From a series over Anfragen back to Start, the start page showed but took no click for two seconds. A page
//! that had left stayed in front, unseen, until the last picture of the window was loaded. Here every picture takes four
//! seconds: the page is gone as soon as it has slid out.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::a11y_bridge;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

/// Ten movies with a poster each; a picture is answered after four seconds.
fn serve() -> String {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                if target.contains("/Images/") {
                    std::thread::sleep(Duration::from_secs(4));
                }
                let movies: Vec<String> = (1..=10)
                    .map(|i| {
                        format!(
                            r#"{{"Id":"m{i}","Name":"Film {i}","Type":"Movie","ProductionYear":2000,"ImageTags":{{"Primary":"p{i}"}},"UserData":{{"IsFavorite":false,"Played":false}}}}"#
                        )
                    })
                    .collect();
                let body = if target.contains("/Items") && !target.contains("/Images/") {
                    format!(
                        r#"{{"Items":[{}],"TotalRecordCount":10}}"#,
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
    format!("http://{addr}")
}

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn tap_label(s: &mut Suite, now: &mut f64, label: &str) -> bool {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let id = built
        .update
        .nodes
        .iter()
        .find(|(_, x)| x.label() == Some(label))
        .map(|(i, _)| i.0);
    let Some(&(x, y)) = id.and_then(|i| built.centres.get(&i)) else {
        return false;
    };
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 80.0;
    true
}

/// Runs `name` in a child with a settings folder of its own; `true` in that child.
fn in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return true;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-back-{name}-{}", std::process::id()));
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

/// The signed-in app on Filme with the page of a title in front, the time, and where the tile is that opened it.
fn title_opened() -> (Suite, f64, (f32, f32)) {
    let core = Arc::new(Core::open().unwrap());
    let session = Session {
        access_token: "tok".into(),
        user_id: "u1".into(),
        user_name: "demo".into(),
        server_url: serve(),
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
    let mut s = Suite::new_live(env, Cx::deterministic(), core);
    let mut now = 0.0;
    run_for(&mut s, &mut now, 1000.0);
    assert!(tap_label(&mut s, &mut now, "Filme"));
    run_for(&mut s, &mut now, 800.0);
    let before = s.pushes();
    let mut tile = (0.0, 0.0);
    'scan: for yi in 0..14 {
        for xi in 0..14 {
            let (x, y) = (384.0 + 64.0 * xi as f32, 200.0 + 40.0 * yi as f32);
            click(&mut s, &mut now, (x, y));
            if s.pushes() > before {
                tile = (x, y);
                break 'scan;
            }
        }
    }
    (s, now, tile)
}

fn click(s: &mut Suite, now: &mut f64, (x, y): (f32, f32)) {
    s.touch_down(x, y, *now);
    s.touch_up(x, y, *now + 40.0);
    *now += 80.0;
}

#[test]
fn a_page_that_left_does_not_wait_for_pictures() {
    if !in_child("a_page_that_left_does_not_wait_for_pictures") {
        return;
    }
    let (mut s, mut now, _) = title_opened();
    run_for(&mut s, &mut now, 900.0);
    assert!(s.title_open(), "a title page is open on Filme");
    let asked = std::time::Instant::now();
    assert!(s.back(now));
    run_for(&mut s, &mut now, 900.0);
    assert!(
        asked.elapsed() < Duration::from_secs(3),
        "too slow a run to tell anything"
    );
    assert_eq!(
        s.top_kind(),
        None,
        "the page has left and is still in front"
    );
}

/// The click right after Back, while the pictures of the page that left still load, opens the next title: once in the
/// middle of the slide, once as soon as the page is out.
#[test]
fn the_next_click_after_back_counts_while_pictures_load() {
    if !in_child("the_next_click_after_back_counts_while_pictures_load") {
        return;
    }
    let (mut s, mut now, tile) = title_opened();
    let opened = std::time::Instant::now();
    for wait in [STEP, 700.0] {
        run_for(&mut s, &mut now, 500.0);
        assert!(s.title_open(), "a title page is open on Filme");
        let before = s.pushes();
        assert!(s.back(now));
        run_for(&mut s, &mut now, wait);
        click(&mut s, &mut now, tile);
        assert_eq!(
            s.pushes(),
            before + 1,
            "the click {wait:.0} ms after Back went nowhere"
        );
    }
    assert!(
        opened.elapsed() < Duration::from_secs(4),
        "too slow a run: the pictures were there"
    );
}
