//! F-348: Play waits for the plan and the title, asked side by side as on the Mac (`PlayRequest.start`); everything else is
//! read beside the start. The server here answers nothing else until it is told to.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::live_play::PlayRequest;
use swiftly_jellyfin::{ServerKind, Session};

/// What the server has seen: requests that came in and requests it answered, and whether it answers the rest.
#[derive(Default)]
struct Seen {
    asked: Vec<String>,
    answered: Vec<String>,
    open: bool,
}

type Gate = Arc<(Mutex<Seen>, Condvar)>;

fn is_plan(line: &str) -> bool {
    line.contains("/Items/e1/PlaybackInfo")
}

/// The title itself, not its chapters or preview pictures (those name `Fields`).
fn is_title(line: &str) -> bool {
    line.contains("/Items/e1?") && !line.to_lowercase().contains("fields=")
}

fn episode(n: usize) -> String {
    format!(
        r#"{{"Id":"e{n}","Name":"Folge {n}","Type":"Episode","IndexNumber":{n},"ParentIndexNumber":1,"SeasonId":"se1","SeriesId":"ser","SeriesName":"Nordlicht","RunTimeTicks":27000000000,"UserData":{{"PlaybackPositionTicks":3000000000,"Played":false,"IsFavorite":false}}}}"#
    )
}

fn answer(line: &str) -> String {
    let source = |id: &str| {
        format!(
            r#"{{"Id":"{id}","Name":"{id}","Container":"mkv","SupportsDirectPlay":true,"SupportsDirectStream":true,"DefaultAudioStreamIndex":2,"RunTimeTicks":27000000000,"MediaStreams":[{{"Type":"Video","Codec":"h264","Index":0}},{{"Type":"Audio","Codec":"aac","Index":1}},{{"Type":"Audio","Codec":"aac","Index":2,"IsDefault":true}}]}}"#
        )
    };
    if is_plan(line) {
        format!(
            r#"{{"PlaySessionId":"x","MediaSources":[{},{}]}}"#,
            source("s1"),
            source("s2")
        )
    } else if line.contains("/Items/e1?") {
        episode(1)
    } else if line.contains("/Shows/ser/Episodes") {
        format!(
            r#"{{"Items":[{},{}],"TotalRecordCount":2}}"#,
            episode(1),
            episode(2)
        )
    } else if line.contains("/MediaSegments/e1") {
        r#"{"Items":[{"Type":"Intro","StartTicks":100000000,"EndTicks":400000000}]}"#.to_owned()
    } else if line.contains("/Users/") {
        r#"{"Id":"u1","Configuration":{"EnableNextEpisodeAutoPlay":true},"Policy":{"EnableVideoPlaybackTranscoding":false}}"#.to_owned()
    } else {
        r#"{"Items":[],"TotalRecordCount":0}"#.to_owned()
    }
}

/// Reads one request to the end of its body (what is left unread would cut the answer off) and gives its first line.
fn request(s: &mut std::net::TcpStream) -> String {
    let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
    loop {
        let n = s.read(&mut buf).unwrap_or(0);
        all.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&all).to_string();
        let whole = text.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            let length = head
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.trim().parse().ok())
                .unwrap_or(0);
            body.len() >= length
        });
        if whole || n == 0 {
            return text.lines().next().unwrap_or_default().to_owned();
        }
    }
}

/// The plan and the title are answered once both were asked for (or after 3 s, when the client asks one after the other);
/// everything else only when the gate is open.
fn server() -> (Gate, String) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", l.local_addr().unwrap());
    let gate = Gate::default();
    let shared = Arc::clone(&gate);
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let gate = Arc::clone(&shared);
            std::thread::spawn(move || {
                let line = request(&mut s);
                let (seen, bell) = &*gate;
                let mut now = seen.lock().unwrap();
                now.asked.push(line.clone());
                bell.notify_all();
                if is_plan(&line) || is_title(&line) {
                    now = bell
                        .wait_timeout_while(now, Duration::from_secs(3), |g| {
                            !(g.asked.iter().any(|l| is_plan(l))
                                && g.asked.iter().any(|l| is_title(l)))
                        })
                        .unwrap()
                        .0;
                } else {
                    now = bell.wait_while(now, |g| !g.open).unwrap();
                }
                now.answered.push(line.clone());
                drop(now);
                let body = answer(&line);
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    (gate, address)
}

/// Runs test `name` again in a process with an empty profile; `true` in the outer process, which then is done.
fn ran_in_child(name: &str) -> bool {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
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

#[test]
fn a_title_is_ready_after_the_plan_and_the_title_alone() {
    if ran_in_child("a_title_is_ready_after_the_plan_and_the_title_alone") {
        return;
    }
    let (gate, address) = server();
    let core = Core::open().unwrap();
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
    let ready = core
        .prepare_play(
            &core.account().unwrap(),
            PlayRequest {
                item_id: "e1".into(),
                since: -1.0,
                source_id: Some("s2".into()),
            },
        )
        .0
        .recv_timeout(Duration::from_secs(8));
    let before = {
        let mut seen = gate.0.lock().unwrap();
        seen.open = true;
        gate.1.notify_all();
        seen.answered.clone()
    };
    let ready = ready
        .unwrap_or_else(|_| {
            panic!("the start waits for more than the plan and the title: {before:?}")
        })
        .unwrap();
    assert_eq!(before.len(), 2, "{before:?}");
    assert!(before.iter().any(|l| is_plan(l)) && before.iter().any(|l| is_title(l)));

    // Where it starts, which version and which sound are settled with these two.
    let check = |r: &swiftly_desktop::live_play::Ready| {
        assert_eq!(r.start_at(), 300.0, "the server's own position");
        assert!(r.url().contains("s2"), "the picked version");
        assert_eq!(r.tracks().0, Some(2), "the version's own sound");
    };
    check(ready.ready().unwrap());
    assert_eq!(ready.ready().unwrap().next_id(), None);

    // The rest comes after it, whole, and changes none of that.
    let whole = ready.settled();
    let r = whole.ready().unwrap();
    check(r);
    assert_eq!(r.next_id(), Some("e2"));
    assert_eq!(r.sections().len(), 1);
    assert_eq!(
        (r.extra().account_next, r.extra().convert_allowed),
        (Some(true), Some(false))
    );
}
