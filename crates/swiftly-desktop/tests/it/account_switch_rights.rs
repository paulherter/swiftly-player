//! F-268, through the real app shell: after a change of account nothing the app holds belongs to the one before. Its Live TV
//! (channels, guide, engine), the Seerr desk of Start and search, and the desk behind "Problem melden" and "Löschen" all
//! speak with the rights of the account they were made for. Runs in a child process with a temporary `SWIFTLY_CONFIG_DIR`
//! (file secrets). Software only, no window, no sound, nothing listens at the addresses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use swiftly_accounts::{Account, ServerBundles, add_account, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::live_play::{Engines, set_engine_factory};
use swiftly_desktop::player_screen::LiveEngine;
use swiftly_desktop::suite::Suite;
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_playback::engine::{EngineEvent, EngineLoad, PipCmd, PlaybackEngine, SubtitleRoute};
use swiftly_seerr::models::SeerrAccess;
use swiftly_ui::{Cx, Env, Idiom};

const TEST: &str = "nothing_of_the_account_before_stays_after_a_switch";
const STEP: f64 = 1000.0 / 60.0;
/// Name, server and Seerr of each account.
const ACCOUNTS: [(&str, &str, &str); 2] = [
    ("anna", "http://127.0.0.1:1", "http://127.0.0.1:3"),
    ("ben", "http://127.0.0.1:2", "http://127.0.0.1:4"),
];

/// An engine that plays nothing.
struct Still;
impl PlaybackEngine for Still {
    fn live_edge(&self) {}
    fn load(&self, _request: EngineLoad) {}
    fn play(&self) {}
    fn pause(&self) {}
    fn seek(&self, _seconds: f64) {}
    fn set_rate(&self, _tempo: f32) {}
    fn set_volume(&self, _percent: u8) {}
    fn set_audio_delay(&self, _milliseconds: i32) {}
    fn select_audio(&self, _server_index: i32) -> bool {
        true
    }
    fn select_subtitle(&self, _server_index: i32) -> SubtitleRoute {
        SubtitleRoute::Cues
    }
    fn set_fill(&self, _on: bool) {}
    fn place(&self, _rect: swiftly_playback::engine::Rect) {}
    fn stop(&self, _reset_display: bool) {}
    fn pip(&self, _command: PipCmd) {}
}
impl LiveEngine for Still {
    fn events(&self) -> Vec<EngineEvent> {
        Vec::new()
    }
    fn frame(&self, _w: u32, _h: u32, _sink: &mut dyn FnMut(u32, u32, &[u8])) {}
}

fn run_for(s: &mut Suite, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        *now += STEP;
        let _ = s.frame(*now);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn key_of(core: &Core, name: &str) -> String {
    let all = core.accounts_list();
    all.iter()
        .find(|e| e.name == name)
        .expect("stored")
        .key
        .clone()
}

#[test]
fn nothing_of_the_account_before_stays_after_a_switch() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        let dir = std::env::temp_dir().join(format!("swiftly-f268-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args([
                "--exact",
                &swiftly_test_support::test_name(module_path!(), TEST),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .expect("child");
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        return;
    }
    set_engine_factory(Box::new(|| {
        let engine = Arc::new(Still);
        Ok::<Engines, String>((Arc::<Still>::clone(&engine), engine))
    }));
    let core = Arc::new(Core::open().expect("core"));
    let mut all = ServerBundles::default();
    for (name, server, _) in ACCOUNTS {
        add_account(
            &mut all,
            Account::new(Session {
                access_token: format!("t-{name}"),
                user_id: name.into(),
                user_name: name.into(),
                server_url: server.into(),
                kind: ServerKind::Jellyfin,
            }),
        );
    }
    save_bundles(&*core.secrets, &all);
    for (name, _, seerr) in ACCOUNTS {
        core.switch_account(&key_of(&core, name));
        // The place of the Seerr session is looked up once a second.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        core.seerr_set(Some(&SeerrAccess::new(
            seerr,
            &format!("connect.sid={name}"),
            &[],
        )));
    }

    let mut s = Suite::new_live(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        Arc::clone(&core),
    );
    let mut now = 0.0;
    run_for(&mut s, &mut now, 3000.0);
    let ben = Some(core.account().expect("ben").key());
    assert_eq!(s.seerr_accounts(), [ben.clone(), ben.clone(), ben.clone()]);
    let live_of_ben = s.live_tv_in_use().expect("ben's Live TV");

    // A Seerr that refused ben says nothing about anna.
    swiftly_desktop::seerr_link::set_session_refused(true);
    s.begin_switch_stage("anna", Some(key_of(&core, "anna")), now);
    run_for(&mut s, &mut now, 5000.0);
    let anna = Some(core.account().expect("anna").key());
    assert_ne!(anna, ben, "the account changed");
    let live_of_anna = s.live_tv_in_use().expect("anna's Live TV");
    let mut wrong = Vec::new();
    if Arc::ptr_eq(&live_of_ben, &live_of_anna) {
        wrong.push("Live TV is still ben's".to_owned());
    }
    for (place, of) in ["Start", "search", "report and delete"]
        .iter()
        .zip(s.seerr_accounts())
    {
        if of != anna {
            wrong.push(format!("the Seerr of {place} is of {of:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // The same account changes its Seerr, there and back: the desk goes along each time.
    for at in ["http://127.0.0.1:5", ACCOUNTS[0].2] {
        core.seerr_set(Some(&SeerrAccess::new(at, "connect.sid=anna", &[])));
        run_for(&mut s, &mut now, 3000.0);
        assert_eq!(s.report_speaks_to(), Some(at));
    }
}
