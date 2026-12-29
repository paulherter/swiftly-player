//! 200 Live TV channels against the fixture server (`cargo xtask fixture-server --livetv`, real sockets): a row far down the
//! guide shows its programmes once it is scrolled to, and the channel list in the player asks for the rows it shows. The
//! servers hand the programme out in pages of channels, only for the rows the page tells the core about. Needs
//! `target/debug/xtask` (`cargo build -p xtask`); without it the first test says so and passes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use swiftly_desktop::live::Core;
use swiftly_desktop::live_page::{LivePage, Mode};
use swiftly_desktop::live_tv::{LiveListRow, LiveShell, LiveTv};
use swiftly_desktop::player_screen::{LiveEngine, PlayerScenario, PlayerScreen};
use swiftly_jellyfin::{PlayMethod, ReportPlan};
use swiftly_layout::Size;
use swiftly_playback::engine::{
    EngineEvent, EngineLoad, EngineState, PipCmd, PlaybackEngine, SubtitleRoute,
};
use swiftly_playback::player_state::EngineRequest;
use swiftly_rules::buffer_level::BufferLevel;
use swiftly_text::TextInputEvent;
use swiftly_ui::a11y::Role;
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::channels_vm::ChannelsIntent;
use swiftly_vm::live_session_vm::LiveIntent;
use swiftly_vm::{PlayerSpec, Reporter};

const STEP: f64 = 1000.0 / 60.0;

/// An engine that does nothing.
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

struct Quiet;
impl Reporter for Quiet {
    fn report(&self, _message: swiftly_vm::ReportMessage) {}
}

struct Fixture(Child, std::path::PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// Draws frames until `ok`, in the page's own clock.
fn until(page: &mut LivePage, now: &mut f64, what: &str, ok: impl Fn(&LivePage) -> bool) {
    let began = Instant::now();
    while !ok(page) {
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "timed out: {what}"
        );
        *now += STEP;
        let _ = page.frame(*now);
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The fixture server in Live TV mode with one more setting, and a core signed in to it.
fn signed_in(xtask: &std::path::Path, name: &str, knob: (&str, &str)) -> (Fixture, Arc<Core>) {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dir = std::env::temp_dir().join(format!("swiftly-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let fixture = Fixture(
        Command::new(xtask)
            .args(["fixture-server", "--livetv", "--port", &port.to_string()])
            .env(knob.0, knob.1)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("fixture"),
        dir.clone(),
    );
    std::thread::sleep(Duration::from_millis(800));
    let core =
        Arc::new(swiftly_desktop::store::open_in_config_dir(&dir, Core::open).expect("core"));
    let backend = core.sign_in_backend();
    let wait = Duration::from_secs(30);
    let server = backend.connect(&format!("http://127.0.0.1:{port}"));
    server.0.recv_timeout(wait).unwrap().expect("server");
    let signed_in = backend.password("demo", "demo");
    signed_in.0.recv_timeout(wait).unwrap().expect("password");
    (fixture, core)
}

fn live_tv(core: &Core) -> Arc<LiveTv> {
    let account = core.account().expect("account");
    let (engine, reporter) = (Arc::new(Still), Arc::new(Quiet));
    let tv = core.live_tv(&account, engine, reporter, Vec::new(), Vec::new());
    Arc::new(tv.expect("live tv"))
}

#[test]
fn row_160_of_200_channels_shows_its_programmes() {
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "many", ("SWIFTLY_FIXTURE_LIVETV_MANY", "194"));
    let tv = live_tv(&core);
    let mut page = LivePage::new(
        Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop),
        Cx::deterministic(),
        Arc::clone(&tv),
        Mode::Guide,
    );
    let mut now = 0.0;
    until(&mut page, &mut now, "the first row has programmes", |p| {
        p.grid_row(0).is_some_and(|r| !r.1.is_empty())
    });
    // Channels 101 to 106, then 1000 and up: the row with index 160 is number 1154.
    page.scroll_to_row(160, now);
    until(&mut page, &mut now, "row 160 has programmes", |p| {
        p.grid_row(160)
            .is_some_and(|(name, titles)| name == "Kanal 1154" && !titles.is_empty())
    });
    until(&mut page, &mut now, "the last row has programmes", |p| {
        p.grid_row(166).is_some_and(|r| !r.1.is_empty())
    });
    for _ in 0..60 {
        now += STEP;
        let _ = page.frame(now);
    }
    // The search page searches beside the list: a row nobody scrolled to gets its programme too.
    let hit = || {
        let found = tv.vm().channels().find("Kanal 1100").search_rows();
        found.first().is_some_and(|r| r.now.is_some())
    };
    until(
        &mut page,
        &mut now,
        "the found channel has a programme",
        |_| hit(),
    );
    // "Favoriten" is empty here, and the search still finds the channel.
    tv.send_channels(ChannelsIntent::Group("favourites".into()));
    page.focus_search();
    page.text_event(&TextInputEvent::Text("Kanal 1154".into()));
    until(&mut page, &mut now, "the search finds the channel", |p| {
        p.list_names() == ["Kanal 1154"]
    });
    let _ = page.frame(now + STEP);
    let drawn = page
        .a11y_nodes()
        .iter()
        .any(|n| n.role == Role::Button && n.label.contains("Kanal 1154"));
    assert!(
        drawn,
        "the found channel is on the page, not only in the list behind it"
    );
    if let Some(path) = std::env::var_os("LIVE_MANY_SHOT") {
        let (list, _) = page.frame(now + STEP);
        page.render_software(&list)
            .write_png(std::path::Path::new(&path))
            .expect("png");
    }
}

#[test]
fn the_channel_list_in_the_player_asks_for_the_rows_it_shows() {
    let spec = PlayerSpec {
        item_id: "live".into(),
        title: "Kanal 0".into(),
        plan: ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: PlayMethod::DirectPlay,
        },
        request: EngineRequest {
            item_id: "live".into(),
            streams: Vec::new(),
            runtime: 0.0,
            subtitle_files: Vec::new(),
            url: "demo://live".into(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: 0.0,
        audio_index: None,
        subtitle_index: -1,
        next: None,
        series_id: None,
        track_title: None,
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    };
    let mut player = PlayerScreen::live(
        Env::new(Size::new(1280.0, 720.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        0.0,
        spec,
        ("Kanal 0".into(), String::new()),
        Arc::new(Still),
        Arc::new(Still),
        Arc::new(Quiet),
        |_| {},
    );
    for e in [
        EngineEvent::LoadFinished { attempt: 1 },
        EngineEvent::State(EngineState::Playing),
        EngineEvent::FirstFrame,
    ] {
        player.engine_event(e, 0.0);
    }
    player.set_live_shell(LiveShell {
        title: "Kanal 0".into(),
        channels: Arc::new(
            (0..200)
                .map(|i| LiveListRow {
                    id: format!("c{i}"),
                    number: i.to_string(),
                    name: format!("Kanal {i}"),
                    now: None,
                })
                .collect(),
        ),
        ..LiveShell::default()
    });
    let mut now = 0.0;
    let mut run = |player: &mut PlayerScreen| {
        for _ in 0..60 {
            now += STEP;
            let _ = player.frame(now);
        }
        now
    };
    run(&mut player);
    assert_eq!(player.take_shown_channels(), None, "the list is closed");
    player.toggle_channels();
    let at = run(&mut player);
    let (first, count) = player.take_shown_channels().expect("the open list");
    assert_eq!(first, 0);
    assert!((10..40).contains(&count), "{count}");
    assert_eq!(player.take_shown_channels(), None, "nothing moved");
    let [x, y, w, h] = player.frame_of("chan-list").expect("list");
    for _ in 0..12 {
        player.wheel_scroll(x + w / 2.0, y + h / 2.0, 0.0, 400.0, at);
    }
    run(&mut player);
    let (first, _) = player.take_shown_channels().expect("the list moved");
    assert!(first > 40, "the rows further down are asked for: {first}");
    // The list is the player's full-screen glass: rows of 300 under the header at its left, no controls behind it.
    assert_eq!((x, w), (20.0, 300.0));
    assert!(player.frame_of("folgen").is_none() && player.frame_of("pm-close").is_some());
    // A press beside the rows is no press on the picture; the X closes.
    let at = run(&mut player);
    player.touch_down(900.0, 400.0, at);
    player.touch_up(900.0, 400.0, at + 20.0);
    let at = run(&mut player);
    assert!(player.frame_of("chan-list").is_some(), "still open");
    let [x, y, w, h] = player.frame_of("pm-close").expect("the X");
    player.touch_down(x + w / 2.0, y + h / 2.0, at);
    player.touch_up(x + w / 2.0, y + h / 2.0, at + 20.0);
    run(&mut player);
    assert_eq!(player.take_shown_channels(), None, "closed");
}

/// A player on a channel with `shell`, a few frames in.
fn live_player(shell: LiveShell) -> (PlayerScreen, f64) {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut player = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::LiveChannel, 0.0);
    player.set_live_shell(shell);
    let now = settle(&mut player, 0.0);
    (player, now)
}

fn settle(player: &mut PlayerScreen, from: f64) -> f64 {
    let mut now = from;
    for _ in 0..60 {
        now += STEP;
        let _ = player.frame(now);
    }
    now
}

fn press(player: &mut PlayerScreen, key: &str, now: f64) -> f64 {
    let [x, y, w, h] = player.frame_of(key).unwrap_or_else(|| panic!("no {key}"));
    player.touch_down(x + w / 2.0, y + h / 2.0, now);
    player.touch_up(x + w / 2.0, y + h / 2.0, now + 20.0);
    settle(player, now + 20.0)
}

#[test]
fn the_arrow_keys_move_through_the_channel_list_and_return_tunes() {
    use swiftly_desktop::player_screen::PlayerKey;
    let long = "Ein Sender mit einem Namen, der in keine einzelne Zeile dieser Liste passt";
    let row = |i: usize| LiveListRow {
        id: format!("c{i}"),
        number: i.to_string(),
        name: if i == 1 {
            long.into()
        } else {
            format!("Kanal {i}")
        },
        now: None,
    };
    let shell = LiveShell {
        title: "Kanal 0".into(),
        current: Some("c0".into()),
        channels: Arc::new((0..60).map(row).collect()),
        ..LiveShell::default()
    };
    let (mut player, now) = live_player(shell);
    assert!(
        !player.channel_key(PlayerKey::Down, now),
        "closed: the arrows zap"
    );
    player.toggle_channels();
    let mut now = settle(&mut player, now);
    // A long name takes a second line, the others keep the row of 44.
    let height = |p: &PlayerScreen, i: usize| p.frame_of(&format!("chan:{i}")).expect("row")[3];
    assert_eq!(height(&player, 0), 44.0);
    assert!(height(&player, 1) > 44.0, "{}", height(&player, 1));
    // The first arrow lights the running channel (row 0); the arrows reach the last row, which scrolls into the window.
    for _ in 0..60 {
        assert!(player.channel_key(PlayerKey::Down, now));
    }
    now = settle(&mut player, now);
    let [_, y, _, h] = player.frame_of("chan:59").expect("the last row");
    assert!(y + h <= 800.0, "the last row ends at {}", y + h);
    // The end holds; one up from it is the row before.
    player.channel_key(PlayerKey::Down, now);
    player.channel_key(PlayerKey::Up, now);
    assert!(player.channel_key(PlayerKey::Enter, now));
    assert_eq!(player.take_picked_channel().as_deref(), Some("c58"));
    now = settle(&mut player, now);
    assert!(player.frame_of("chan-list").is_none(), "closed");
    // The channel that plays only closes the list.
    player.toggle_channels();
    now = settle(&mut player, now);
    player.channel_key(PlayerKey::Down, now);
    player.channel_key(PlayerKey::Enter, now);
    assert_eq!(player.take_picked_channel(), None);
}

/// F-382: the wheel over the open channel list rolls the list and leaves the volume alone, and beside the list it does what
/// it does beside every other open menu of the player: nothing. Through the window's own wheel, so on every system.
#[test]
fn the_wheel_over_the_open_channel_list_rolls_it_and_keeps_the_volume() {
    use swiftly_desktop::shell::Shell;
    use swiftly_desktop::wheel::WheelDelta;
    use swiftly_vm::{PlayerIntent, PlayerLayer};
    const LIST: &str = "chan-list";
    fn front(shell: &mut Shell) -> &mut PlayerScreen {
        shell.suite_mut().unwrap().player().expect("the player")
    }
    let row = |i: usize| LiveListRow {
        id: format!("c{i}"),
        number: i.to_string(),
        name: format!("Kanal {i}"),
        now: None,
    };
    let (player, mut now) = live_player(LiveShell {
        title: "Kanal 0".into(),
        current: Some("c0".into()),
        channels: Arc::new((0..60).map(row).collect()),
        ..LiveShell::default()
    });
    let mut shell = Shell::new_suite((1280, 800), 1.0, Cx::deterministic(), Idiom::Desktop);
    shell.suite_mut().unwrap().show_player(player);

    let volumes = |shell: &mut Shell| {
        let calls = front(shell).engine_calls();
        calls.iter().filter(|c| c.starts_with("volume")).count()
    };
    let run = |shell: &mut Shell, now: &mut f64| {
        for _ in 0..90 {
            *now += STEP;
            let _ = shell.frame(*now);
        }
    };
    // Three notches at a point; returns whether they set the volume.
    let turn = |shell: &mut Shell, now: &mut f64, (x, y): (f32, f32), lines: f32| {
        let before = volumes(shell);
        shell.cursor_moved((f64::from(x), f64::from(y)), *now);
        for _ in 0..3 {
            *now += 40.0;
            shell.wheel(WheelDelta::Lines(0.0, lines), None, *now);
            let _ = shell.frame(*now);
        }
        run(shell, now);
        volumes(shell) != before
    };
    // Where the row of channel 0 stands; a row that is no longer built has rolled away.
    let first = |shell: &mut Shell| front(shell).frame_of("chan:0").map(|f| f[1]);

    run(&mut shell, &mut now);
    front(&mut shell).toggle_channels();
    run(&mut shell, &mut now);
    let [x, y, w, h] = front(&mut shell).frame_of(LIST).expect("the list");
    let (on, beside) = ((x + w / 2.0, y + h / 2.0), (640.0, y / 2.0));
    let start = first(&mut shell).expect("the first row");

    assert!(!turn(&mut shell, &mut now, on, -1.0), "volume, on the list");
    let rolled = first(&mut shell);
    assert!(rolled.is_none_or(|at| at < start - 20.0), "{rolled:?}");
    assert!(
        !turn(&mut shell, &mut now, beside, -1.0),
        "volume, beside it"
    );
    assert_eq!(first(&mut shell), rolled, "beside it nothing rolls");
    assert!(front(&mut shell).frame_of(LIST).is_some(), "still open");
    assert_eq!(front(&mut shell).take_picked_channel(), None);

    // Closed, the wheel over the picture is the volume again (Linux only).
    front(&mut shell).toggle_channels();
    run(&mut shell, &mut now);
    let picture = (640.0, 300.0);
    let linux = cfg!(target_os = "linux");
    assert_eq!(turn(&mut shell, &mut now, picture, -1.0), linux, "closed");

    // The other lists of the player: the menus of the core and the list of devices, which only the player knows of.
    for layer in [
        PlayerLayer::Tracks,
        PlayerLayer::Settings,
        PlayerLayer::Episodes,
    ] {
        front(&mut shell).send_intent(PlayerIntent::Layer(Some(layer)), now);
        run(&mut shell, &mut now);
        assert!(!turn(&mut shell, &mut now, beside, -1.0), "{layer:?}");
        front(&mut shell).send_intent(PlayerIntent::Layer(None), now);
        run(&mut shell, &mut now);
    }
    front(&mut shell).set_handover(true);
    run(&mut shell, &mut now);
    assert!(!turn(&mut shell, &mut now, picture, -1.0), "devices");
}

/// F-383: the controls go under the open channel list after their seconds; the pointer stays, it picks a channel there. On the
/// bare picture it goes with them.
#[test]
fn the_pointer_stays_over_the_open_channel_list() {
    let row = |i: usize| LiveListRow {
        id: format!("c{i}"),
        number: i.to_string(),
        name: format!("Kanal {i}"),
        now: None,
    };
    let (mut player, mut now) = live_player(LiveShell {
        title: "Kanal 0".into(),
        current: Some("c0".into()),
        channels: Arc::new((0..60).map(row).collect()),
        ..LiveShell::default()
    });
    let rest = |player: &mut PlayerScreen, now: &mut f64| {
        for _ in 0..8 {
            *now = settle(player, *now);
        }
        assert!(!player.vm().controls().visible, "the controls are away");
    };
    rest(&mut player, &mut now);
    assert!(player.cursor_hidden(), "the bare picture");
    player.toggle_channels();
    rest(&mut player, &mut now);
    assert!(!player.cursor_hidden(), "over the open list");
    player.toggle_channels();
    rest(&mut player, &mut now);
    assert!(player.cursor_hidden(), "the list is closed again");
}

/// F-331: the list opens with the running channel in the middle, stays where the user scrolls it, and opens there again.
#[test]
fn the_channel_list_opens_at_the_running_channel() {
    let shell = LiveShell {
        title: "Kanal 1449".into(),
        current: Some("c1449".into()),
        channels: Arc::new(
            (101..1601)
                .map(|n| LiveListRow {
                    id: format!("c{n}"),
                    number: n.to_string(),
                    name: format!("Kanal {n}"),
                    now: None,
                })
                .collect(),
        ),
        ..LiveShell::default()
    };
    let (mut player, now) = live_player(shell);
    // Kanal 1449 is the row with index 1348.
    let in_the_middle = |p: &PlayerScreen| {
        let [_, top, _, room] = p.frame_of("chan-list").expect("the list");
        let [_, y, _, h] = p.frame_of("chan:1348").expect("the running channel");
        let off = (y + h / 2.0) - (top + room / 2.0);
        assert!(off.abs() < 1.0, "{off} beside the middle");
    };
    player.toggle_channels();
    let now = settle(&mut player, now);
    in_the_middle(&player);
    let [x, y, w, h] = player.frame_of("chan-list").expect("the list");
    for _ in 0..6 {
        player.wheel_scroll(x + w / 2.0, y + h / 2.0, 0.0, 400.0, now);
    }
    let now = settle(&mut player, now);
    let away = player.frame_of("chan:1348").is_none_or(|r| r[1] < y);
    assert!(away, "the user's scrolling holds");
    player.toggle_channels();
    let now = settle(&mut player, now);
    player.toggle_channels();
    settle(&mut player, now);
    in_the_middle(&player);
}

/// F-337: the arrows start at the running channel, not at the ends of the list; without one they start at an end.
#[test]
fn the_first_arrow_in_the_channel_list_lights_the_running_channel() {
    use swiftly_desktop::player_screen::PlayerKey;
    let picked = |current: Option<&str>, keys: &[PlayerKey]| {
        let shell = LiveShell {
            title: "Kanal".into(),
            current: current.map(str::to_owned),
            channels: Arc::new(
                (0..300)
                    .map(|n| LiveListRow {
                        id: format!("c{n}"),
                        number: n.to_string(),
                        name: format!("Kanal {n}"),
                        now: None,
                    })
                    .collect(),
            ),
            ..LiveShell::default()
        };
        let (mut player, now) = live_player(shell);
        player.toggle_channels();
        let mut now = settle(&mut player, now);
        for key in keys {
            assert!(player.channel_key(*key, now));
            now = settle(&mut player, now);
        }
        assert!(player.channel_key(PlayerKey::Enter, now));
        player.take_picked_channel()
    };
    let (up, down) = (PlayerKey::Up, PlayerKey::Down);
    assert_eq!(picked(Some("c200"), &[down]), None, "it plays already");
    assert_eq!(picked(Some("c200"), &[down, down]).as_deref(), Some("c201"));
    assert_eq!(picked(Some("c200"), &[up, up]).as_deref(), Some("c199"));
    assert_eq!(picked(None, &[down]).as_deref(), Some("c0"));
    assert_eq!(picked(None, &[up]).as_deref(), Some("c299"));
}

#[test]
fn a_busy_tuner_offers_to_end_the_other_stream() {
    use swiftly_desktop::live_tv::{LiveAsk, LiveFailure};
    let failed = |end_other: Option<&str>| LiveShell {
        failure: Some(LiveFailure {
            text: "Alle Tuner sind belegt.".into(),
            detail: Some("Belegt von Anna".into()),
            end_other: end_other.map(str::to_owned),
        }),
        ..LiveShell::default()
    };
    let (mut player, now) = live_player(failed(Some("s-anna")));
    let now = press(&mut player, "live-end-other", now);
    assert_eq!(
        player.take_live_ask(),
        Some(LiveAsk::EndOther("s-anna".into()))
    );
    assert_eq!(player.take_live_ask(), None, "asked once");
    let now = press(&mut player, "retry", now);
    assert_eq!(player.take_live_ask(), Some(LiveAsk::Retry));
    // Without the right to end it, only trying again and closing are left.
    player.set_live_shell(failed(None));
    let now = settle(&mut player, now);
    assert!(player.frame_of("live-end-other").is_none());
    press(&mut player, "fail-quiet", now);
    assert!(player.is_closed());
}

#[test]
fn a_taken_tuner_is_named_and_trying_again_plays_once_it_is_free() {
    use swiftly_desktop::live_tv::LiveAsk;
    use swiftly_livetv::live_session::Phase;
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "busy", ("SWIFTLY_FIXTURE_LIVETV", "busy"));
    let wait = |what: &str, ok: &dyn Fn() -> bool| {
        let began = Instant::now();
        while !ok() {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "timed out: {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    // Both are there before anything plays: a new one closes the stream it finds in the store, as after a crash.
    let (first, second) = (live_tv(&core), live_tv(&core));
    let tune = |tv: &LiveTv, nth: usize| {
        tv.send_channels(ChannelsIntent::Open);
        wait("the channels", &|| {
            tv.vm().channels().state().zap_order().len() > nth
        });
        let channel = tv.vm().channels().state().zap_order()[nth].clone();
        tv.vm().select(channel);
    };
    let playing = |tv: &LiveTv| matches!(tv.vm().session().state().phase, Phase::Playing(_));
    tune(&first, 0);
    wait("the first channel plays", &|| playing(&first));
    tune(&second, 1);
    wait("the second one says why it does not", &|| {
        second.shell().failure.is_some()
    });
    let failure = second.shell().failure.expect("failure");
    assert!(!failure.text.is_empty());
    assert_eq!(failure.end_other, None, "nobody else holds it");
    first.vm().send_session(LiveIntent::Stop);
    // The first stream is closed on its own thread: ask until the tuner is free, as a viewer would.
    wait("the second one plays", &|| {
        if second.shell().failure.is_some() {
            second.answer(LiveAsk::Retry);
            std::thread::sleep(Duration::from_millis(300));
        }
        playing(&second)
    });
    assert_eq!(second.shell().failure, None, "the page is gone");
}

/// SP-176: the desktop read only the first 400 channels, so a channel further down had no title in the player and was missing
/// in its list and on the Live TV page.
#[test]
fn channel_451_of_500_has_its_title_and_its_row_everywhere() {
    use swiftly_desktop::player_screen::PlayerKey;
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "deep", ("SWIFTLY_FIXTURE_LIVETV_MANY", "494"));
    let wait = |what: &str, ok: &dyn Fn() -> bool| {
        let began = Instant::now();
        while !ok() {
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "timed out: {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let order = |tv: &LiveTv| tv.vm().channels().state().zap_order();
    let tv = live_tv(&core);
    tv.send_channels(ChannelsIntent::Open);
    wait("all channels", &|| order(&tv).len() == 500);
    // Channels 101 to 106, then 1000 and up: the row with index 450 is number 1444.
    let (deep, last) = (order(&tv)[450].clone(), order(&tv)[499].clone());
    tv.vm().select(deep.clone());
    let shell = tv.shell();
    assert_eq!(shell.current.as_deref(), Some(deep.0.as_str()));
    assert!(!shell.title.is_empty());
    assert!(shell.meta.starts_with("1444 Kanal 1444"), "{}", shell.meta);
    assert_eq!(shell.channels.len(), 500);
    assert_eq!(shell.channels[450].id, deep.0);
    assert!(
        Arc::ptr_eq(&tv.shell().channels, &tv.shell().channels),
        "an unchanged list is not read again on every frame"
    );

    // The arrows reach the last channel of the player's list, and Return tunes it.
    let (mut player, now) = live_player(shell);
    player.toggle_channels();
    let now = settle(&mut player, now);
    // It opens at the running channel (F-331); both ends are far away and not built.
    let [_, y, _, h] = player.frame_of("chan:450").expect("the running channel");
    assert!(y >= 0.0 && y + h <= 800.0, "the running channel is at {y}");
    assert!(player.frame_of("chan:0").is_none() && player.frame_of("chan:499").is_none());
    // The first press lights the running row 450.
    for _ in 450..=499 {
        player.channel_key(PlayerKey::Down, now);
    }
    let now = settle(&mut player, now);
    let [_, y, _, h] = player.frame_of("chan:499").expect("the last row");
    assert!(y >= 0.0 && y + h <= 800.0, "the last row stands at {y}");
    assert!(player.frame_of("chan:0").is_none(), "the start is let go");
    player.channel_key(PlayerKey::Enter, now);
    assert_eq!(player.take_picked_channel(), Some(last.0));

    // The list of the page: every channel is in it, and the end of it is drawn once it is scrolled to.
    let mut page = LivePage::new(
        Env::new(Size::new(1280.0, 800.0), 2.0, Idiom::Desktop),
        Cx::deterministic(),
        Arc::clone(&tv),
        Mode::List,
    );
    let mut now = 0.0;
    until(&mut page, &mut now, "the whole list", |p| {
        p.list_names().len() == 500
    });
    let drawn = |p: &LivePage, name: &str| p.a11y_nodes().iter().any(|n| n.label.contains(name));
    until(&mut page, &mut now, "its first row", |p| {
        drawn(p, "Kanal 1000")
    });
    page.scroll_to_row(500, now);
    until(&mut page, &mut now, "its last row", |p| {
        drawn(p, "Kanal 1493")
    });
    assert!(!drawn(&page, "Kanal 1000"), "rows far away are not built");
    tv.vm().send_session(LiveIntent::Stop);
}

/// The search and Start's shelf name channels of the whole list: such a channel starts although the open group lacks it.
#[test]
fn a_channel_outside_the_open_group_starts() {
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "outside", ("SWIFTLY_FIXTURE_LIVETV_MANY", "4"));
    let tv = live_tv(&core);
    tv.send_channels(ChannelsIntent::Open);
    let began = Instant::now();
    let mut asked = None;
    loop {
        assert!(began.elapsed() < Duration::from_secs(30), "timed out");
        if asked.is_none() {
            asked = tv.vm().channels().state().zap_order().last().cloned();
            if let Some(id) = &asked {
                // "Favoriten" is empty here.
                tv.send_channels(ChannelsIntent::Group("favourites".into()));
                tv.start_on(Some(id.0.clone()));
            }
        }
        tv.feed_session(0);
        let shell = tv.shell();
        if let Some(id) = &asked
            && shell.current.as_ref() == Some(&id.0)
        {
            assert!(!shell.title.is_empty(), "it has its title too");
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    tv.vm().send_session(LiveIntent::Stop);
}

/// SP-192: the suite takes a closed page away once it asks for no frame; a Live TV page that went on asking stayed in
/// front, unseen, and took every click after Back.
#[test]
fn a_closed_live_page_asks_for_no_frame() {
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "closed", ("SWIFTLY_FIXTURE_LIVETV_MANY", "6"));
    let mut page = LivePage::new(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        live_tv(&core),
        Mode::Guide,
    );
    let _ = page.frame(STEP);
    assert!(page.wants_frame());
    assert!(page.back(STEP));
    assert!(!page.is_open());
    assert!(!page.wants_frame());
}

/// Draws as the app does, until `ok`, which also hears whether the frame asked for another one: at once when it did, else a
/// look four times a second.
fn drive(page: &mut LivePage, now: &mut f64, what: &str, ok: impl Fn(&LivePage, bool) -> bool) {
    let began = Instant::now();
    loop {
        let (_, more) = page.frame(*now);
        if ok(page, more) {
            return;
        }
        assert!(
            began.elapsed() < Duration::from_secs(20),
            "timed out: {what}"
        );
        *now += if more { STEP } else { 250.0 };
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The guide at rest asks for no frame. Drawn as the app draws it (a frame when the page asks for one, else a look four times
/// a second), the programmes of the rows scrolled to still come by themselves.
#[test]
fn the_resting_guide_asks_for_no_frame_and_shows_what_arrives() {
    let xtask = common::xtask_binary();
    if !xtask.exists() {
        swiftly_test_support::skip!("build xtask first (cargo build -p xtask)");
    }
    let (_fixture, core) = signed_in(&xtask, "rest", ("SWIFTLY_FIXTURE_LIVETV_MANY", "194"));
    let mut page = LivePage::new(
        Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop),
        Cx::deterministic(),
        live_tv(&core),
        Mode::Guide,
    );
    let mut now = 0.0;
    drive(&mut page, &mut now, "the first row", |p, _| {
        p.grid_row(0).is_some_and(|r| !r.1.is_empty())
    });
    drive(&mut page, &mut now, "rest", |_, more| !more);
    // A minute that passes or a late answer may ask for a few.
    let asked = (0..20)
        .filter(|_| {
            now += 250.0;
            page.frame(now).1
        })
        .count();
    assert!(asked < 15, "{asked} of 20 looks asked for more");

    page.scroll_to_row(160, now);
    assert!(page.wants_frame(), "the rows glide");
    drive(&mut page, &mut now, "the programmes of row 160", |p, _| {
        p.grid_row(160).is_some_and(|r| !r.1.is_empty())
    });
    drive(&mut page, &mut now, "rest after the scroll", |_, more| {
        !more
    });
}
