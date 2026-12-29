//! What the server says over the live link reaches the lists that are loaded already: a title another device added or marked
//! shows up without a visit elsewhere (`together.rs`, `feed_cache`), also when the link was down meanwhile (`refresh_after_drop`). One fixture server, the real app over the real network.
//! Needs `target/<profile>/xtask`; without it the test says so and passes. Runs in a child process with its own
//! `SWIFTLY_CONFIG_DIR`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use swiftly_desktop::a11y_bridge;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_layout::Size;
use swiftly_settings::{KeyValueStore, Value};
use swiftly_support::gift::LookGift;
use swiftly_support::look::{Look, storage_key};
use swiftly_support::time::Calendar;
use swiftly_ui::{Cx, Env, Idiom};

const TEST: &str = "a_loaded_list_follows_what_the_server_says";

struct Fixture {
    child: Child,
    log: PathBuf,
    port: u16,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Fixture {
    fn start(xtask: &std::path::Path, log: PathBuf) -> Fixture {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let file = std::fs::File::create(&log).unwrap();
        let child = Command::new(xtask)
            .args(["fixture-server", "--port", &port.to_string()])
            .arg("--real-shapes")
            .stdout(Stdio::null())
            .stderr(file)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(800));
        Fixture { child, log, port }
    }

    /// How often the first page of the films was asked for.
    fn film_lists(&self) -> usize {
        let log = std::fs::read_to_string(&self.log).unwrap_or_default();
        log.lines()
            .filter(|l| l.contains("GET /Items?") && l.contains("StartIndex=0"))
            .filter(|l| l.contains("IncludeItemTypes=Movie"))
            .count()
    }

    /// Another device changes something; the answer says how many live links heard of it.
    fn other_device(&self, path: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            s,
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut answer = String::new();
        let _ = s.read_to_string(&mut answer);
        answer
    }
}

/// In a season the offer "Ein Look für dich" opens over the list 3 s after the start: here it was made already.
fn no_look_offer(core: &Core) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64();
    let made = Look::ALL
        .iter()
        .filter_map(|l| LookGift::offer_id(l, now, Calendar::UTC))
        .collect();
    core.settings
        .set(storage_key::GIFT_OFFERED, Value::StrList(made))
        .unwrap();
}

fn labels(s: &Suite) -> Vec<String> {
    let (title, tree) = s.a11y_nodes();
    let built = a11y_bridge::build(title, &tree, 1.0);
    let nodes = built.update.nodes.iter();
    nodes
        .filter_map(|(_, x)| x.label().map(str::to_owned))
        .collect()
}

fn run(suite: &mut Suite, clock: &Instant, secs: f64) {
    let until = clock.elapsed().as_secs_f64() + secs;
    while clock.elapsed().as_secs_f64() < until {
        let _ = suite.frame(clock.elapsed().as_secs_f64() * 1000.0);
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[test]
fn a_loaded_list_follows_what_the_server_says() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-lists-hear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &swiftly_test_support::test_name(module_path!(), TEST),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        println!("{text}");
        assert!(out.status.success(), "{text}");
        return;
    }
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let tmp = swiftly_desktop::testdir::TestDir::new("swiftly-lists-hear-logs");
    let fx = Fixture::start(&xtask, tmp.join("fixture.log"));
    let core = Arc::new(Core::open().unwrap());
    no_look_offer(&core);
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(30);
    let connected = backend.connect(&format!("http://127.0.0.1:{}", fx.port));
    connected.0.recv_timeout(wait).unwrap().unwrap();
    let signed_in = backend.password("demo", "demo");
    signed_in.0.recv_timeout(wait).unwrap().unwrap();
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut suite = Suite::new_live(env, Cx::new(), Arc::clone(&core));
    let clock = Instant::now();
    run(&mut suite, &clock, 4.0);
    assert!(suite.goto_tab(1, clock.elapsed().as_secs_f64() * 1000.0));
    run(&mut suite, &clock, 4.0);
    let new_film = |s: &Suite| labels(s).iter().any(|l| l.starts_with("Neuer Film 1"));
    let loaded = fx.film_lists();
    assert!(loaded > 0, "the films were never asked for");
    assert!(!new_film(&suite));

    // Nothing is asked again while the server is quiet.
    run(&mut suite, &clock, 4.0);
    assert_eq!(fx.film_lists(), loaded);

    // Another device adds a film: it stands in the open list.
    let heard = fx.other_device("/__push/film");
    assert!(heard.ends_with("sockets 1"), "no live link: {heard}");
    run(&mut suite, &clock, 4.0);
    assert_eq!(fx.film_lists(), loaded + 1);
    assert!(new_film(&suite), "{:?}", labels(&suite));

    // Many messages at once ("seen" for a whole season) load the list at once, and once more for the last of them.
    for _ in 0..12 {
        fx.other_device("/__push/next-up?episode=3");
    }
    run(&mut suite, &clock, 2.5);
    assert_eq!(fx.film_lists(), loaded + 2);
    run(&mut suite, &clock, 2.5);
    assert_eq!(fx.film_lists(), loaded + 3);

    // The live link drops for a moment (the first try to come back is after 2 s): nothing loads again.
    let before = fx.film_lists();
    fx.other_device("/__push/cut?secs=0");
    run(&mut suite, &clock, 5.0);
    assert_eq!(fx.film_lists(), before, "a short drop loaded the list");
    let heard = fx.other_device("/__push/next-up?episode=4");
    assert!(heard.ends_with("sockets 1"), "the link is back: {heard}");
    run(&mut suite, &clock, 4.0);
    let before = fx.film_lists();
    // It is down for longer than the limit, and what happens meanwhile is not told: the open list loads exactly once.
    fx.other_device("/__push/cut?secs=5");
    std::thread::sleep(Duration::from_millis(500));
    let heard = fx.other_device("/__push/film");
    assert!(heard.ends_with("sockets 0"), "the link is down: {heard}");
    run(&mut suite, &clock, 11.0);
    assert_eq!(fx.film_lists(), before + 1);
    let now = labels(&suite);
    assert!(now.iter().any(|l| l.starts_with("Neuer Film 2")), "{now:?}");

    // While Start is in front the list behind it follows as well, so the way back shows no old state.
    assert!(suite.goto_tab(0, clock.elapsed().as_secs_f64() * 1000.0));
    run(&mut suite, &clock, 3.0);
    let before = fx.film_lists();
    fx.other_device("/__push/film");
    run(&mut suite, &clock, 4.0);
    assert!(fx.film_lists() > before);
    assert!(suite.goto_tab(1, clock.elapsed().as_secs_f64() * 1000.0));
    run(&mut suite, &clock, 1.0);
    let both = labels(&suite);
    assert!(
        both.iter().any(|l| l.starts_with("Neuer Film 3")),
        "{both:?}"
    );
}
