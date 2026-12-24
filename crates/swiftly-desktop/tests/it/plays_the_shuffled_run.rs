//! F-182: "Zufällig abspielen" in the "Mehr" box of a series plays an episode. The episodes are read first, so the answer
//! comes after the click: here nothing but frames follows the click, as with a person who waits.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::deep_link::DeepLink;
use swiftly_desktop::live::Core;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env, Idiom};

type Asked = Arc<Mutex<Vec<String>>>;

fn episode(n: usize) -> String {
    format!(
        r#"{{"Id":"e{n}","Name":"Folge {n}","Type":"Episode","IndexNumber":{n},"ParentIndexNumber":1,"SeasonId":"se1","SeriesId":"ser","SeriesName":"Nordlicht","RunTimeTicks":27000000000,"UserData":{{"PlaybackPositionTicks":0,"Played":false,"IsFavorite":false}}}}"#
    )
}

fn list(items: &[String]) -> String {
    format!(
        r#"{{"Items":[{}],"TotalRecordCount":{}}}"#,
        items.join(","),
        items.len()
    )
}

fn answer(line: &str) -> String {
    let all: Vec<String> = (1..=4).map(episode).collect();
    if line.contains("/PlaybackInfo") {
        r#"{"PlaySessionId":"x","MediaSources":[{"Id":"s1","Name":"HD","Container":"mkv","SupportsDirectPlay":true,"SupportsDirectStream":true,"MediaStreams":[{"Type":"Video","Codec":"h264","Index":0}]}]}"#.to_owned()
    } else if line.contains("/Shows/ser/Episodes") {
        list(&all)
    } else if line.contains("/Shows/ser/Seasons") {
        list(&[
            r#"{"Id":"se1","Name":"Staffel 1","Type":"Season","IndexNumber":1,"SeriesId":"ser"}"#
                .to_owned(),
        ])
    } else if line.contains("/Shows/NextUp") {
        list(&all[..1])
    } else if line.contains("/Items/ser?") {
        r#"{"Id":"ser","Name":"Nordlicht","Type":"Series","ProductionYear":2021,"ChildCount":1,"UserData":{"UnplayedItemCount":4,"Played":false,"IsFavorite":false}}"#.to_owned()
    } else if let Some(n) = (1..=4).find(|n| line.contains(&format!("/Items/e{n}?"))) {
        episode(n)
    } else {
        list(&[])
    }
}

/// A server with the series `ser` and its four episodes; notes every request line.
fn server() -> (Asked, String) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", l.local_addr().unwrap());
    let asked = Asked::default();
    let notes = Arc::clone(&asked);
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let notes = Arc::clone(&notes);
            std::thread::spawn(move || {
                let mut buf = [0u8; 16384];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = head.lines().next().unwrap_or_default().to_owned();
                let body = answer(&line);
                notes.lock().unwrap().push(line);
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    (asked, address)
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

/// The middle of the control called `label` in the window.
fn middle(s: &Suite, label: &str) -> Option<(f32, f32)> {
    fn find(nodes: &[A11yNode], label: &str) -> Option<[f32; 4]> {
        nodes.iter().find_map(|n| {
            n.bounds
                .filter(|_| n.label == label)
                .or_else(|| find(&n.children, label))
        })
    }
    find(&s.a11y_nodes().1, label).map(|b| (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0))
}

#[test]
fn shuffle_of_a_series_plays_an_episode_without_another_click() {
    if ran_in_child("shuffle_of_a_series_plays_an_episode_without_another_click") {
        return;
    }
    let (asked, address) = server();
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
    let click = |s: &mut Suite, label: &str| {
        assert!(
            run_until(s, 10.0, &|s| middle(s, label).is_some()),
            "\"{label}\" is not on the page"
        );
        // Pages and boxes arrive with a movement: the click goes where the control rests.
        run_until(s, 1.0, &|_| false);
        let (x, y) = middle(s, label).unwrap();
        let t = now();
        s.pointer_move(x, y, t);
        s.touch_down(x, y, t);
        s.touch_up(x, y, t + 40.0);
    };
    run_until(&mut suite, 1.0, &|_| false);
    suite.open_link(DeepLink::Title("ser".into()), now());
    click(&mut suite, swiftly_l10n::tr("Mehr"));
    // The series page itself asks for the plan of the episode its button offers (the line with the picture and the sound),
    // so a plan alone is no playback. The skip sections are read only for a title that starts, after its plan is good.
    let starts = || {
        let asked = asked.lock().unwrap();
        asked
            .iter()
            .any(|l| (1..=4).any(|n| l.contains(&format!("/MediaSegments/e{n}"))))
    };
    assert!(!starts(), "nothing plays before the click");
    click(&mut suite, swiftly_l10n::tr("Zufällig abspielen"));
    assert!(
        run_until(&mut suite, 10.0, &|_| starts()),
        "no episode started to play: {:?}",
        asked.lock().unwrap()
    );
    if cfg!(feature = "mpv") {
        assert!(
            run_until(&mut suite, 10.0, &|s| s.player_open()),
            "the player did not open"
        );
    }
}
