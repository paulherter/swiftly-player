//! The settings the player decides by, on the desktop as on Apple and Android: a channel plays by the same ones as a film
//! (F-119), an account that may not have video converted is offered no quality (F-120), and the picture format outlives
//! the player and the title (F-121).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Duration;
use swiftly_accounts::{Account, AccountBundle, ServerBundles, save_bundles};
use swiftly_desktop::live::Core;
use swiftly_desktop::live_play::{PlayRequest, ReadyExtra, live_prefs};
use swiftly_desktop::login_screen::Pending;
use swiftly_desktop::player_host::{PlanAsk, Planner, Switched};
use swiftly_desktop::player_screen::{PlayerScenario, PlayerScreen};
use swiftly_jellyfin::{ServerKind, Session};
use swiftly_layout::Size;
use swiftly_net::MockTransport;
use swiftly_playback::engine::{EngineEvent, EngineState, PictureMode};
use swiftly_settings::{JsonFileStore, KeyValueStore, Value};
use swiftly_ui::{Cx, Env, Idiom};
use swiftly_vm::{AccountRef, PlayerIntent, PlayerLayer, Quality};

fn dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("player-settings-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(tag: &str) -> Arc<JsonFileStore> {
    Arc::new(JsonFileStore::open(dir(tag).join("settings.json")).unwrap())
}

fn screen(scenario: PlayerScenario) -> PlayerScreen {
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut s = PlayerScreen::new(env, Cx::deterministic(), scenario, 0.0);
    let _ = s.frame(0.0);
    s
}

fn frames(s: &mut PlayerScreen, from: f64) -> f64 {
    let mut now = from;
    for _ in 0..40 {
        now += 16.0;
        let _ = s.frame(now);
    }
    now
}

fn account(url: &str) -> AccountRef {
    AccountRef {
        base_url: url.into(),
        user_id: "u1".into(),
        token: "tok".into(),
        server_kind: ServerKind::Jellyfin,
        device_id: "dev".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    }
}

#[test]
fn a_channel_plays_by_the_settings_of_a_film() {
    let st = store("live");
    let home = account("http://home.test:8096");
    let fresh = live_prefs(&st, &home, None);
    assert_eq!((fresh.back_seconds, fresh.forward_seconds), (10, 10));
    assert!(fresh.direct_play && fresh.convert_allowed && !fresh.network_favorable);

    let key = swiftly_settings::jellyfin_server(&home.base_url);
    let own = |name: &str| swiftly_settings::server_key(name, &key);
    st.set("zurueckSek", Value::Int(15)).unwrap();
    st.set("vorSek", Value::Int(30)).unwrap();
    st.set("introAbspannAuto", Value::Bool(true)).unwrap();
    st.set("naechsteAuto", Value::Bool(false)).unwrap();
    st.set("technikschild", Value::Bool(true)).unwrap();
    st.set(&own("immerDirectPlay"), Value::Bool(false)).unwrap();
    st.set(&own("bitratenGrenze"), Value::Int(8)).unwrap();
    let prefs = live_prefs(&st, &home, Some(false));
    assert_eq!((prefs.back_seconds, prefs.forward_seconds), (15, 30));
    assert!(prefs.auto_skip && !prefs.next_automatic && !prefs.network_favorable);
    assert_eq!((prefs.direct_play, prefs.bitrate_limit), (false, 8));
    assert!(!prefs.convert_allowed);
    // The quality is the server's own: another server keeps the device-wide one.
    let other = live_prefs(&st, &account("http://other.test:8096"), None);
    assert_eq!((other.direct_play, other.bitrate_limit), (true, 0));

    // On a channel the player skips by them.
    let mut s = screen(PlayerScenario::LiveChannel);
    s.vm().set_prefs(prefs);
    s.set_store(Arc::clone(&st), 0.0);
    frames(&mut s, 0.0);
    assert_eq!(s.vm().controls().jump_seconds, (15, 30));
}

/// The button "Einstellungen" of a film: whether its box has the row "Qualität".
fn offers_quality(s: &mut PlayerScreen, from: f64) -> bool {
    s.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Settings)), from);
    let now = frames(s, from);
    let there = s
        .menu_action(|a| {
            matches!(
                a,
                swiftly_vm::MenuAction::Open(swiftly_vm::MenuLevel::Quality)
            )
        })
        .is_some();
    s.send_intent(PlayerIntent::Layer(None), now);
    there
}

#[test]
fn an_account_that_may_not_convert_is_offered_no_quality() {
    let mut s = screen(PlayerScenario::Playing);
    s.set_store(store("convert"), 0.0);
    // The server did not say: the choice stays, a failed answer takes nothing away.
    s.set_title_facts(None, None, None);
    assert!(s.vm().controls().quality.is_some());
    assert!(offers_quality(&mut s, 0.0));
    s.set_title_facts(None, None, Some(false));
    assert_eq!(s.vm().controls().quality, None);
    assert!(!offers_quality(&mut s, 2000.0));
    // The next title's answer is lost: what the account said last still holds.
    s.set_title_facts(None, None, None);
    assert_eq!(s.vm().controls().quality, None);
    s.set_title_facts(None, None, Some(true));
    assert!(s.vm().controls().quality.is_some());
}

/// What a film start reads from the account, from the server's answer `user` to `GET Users/{id}`.
fn film_start(tag: &str, user: &str) -> ReadyExtra {
    let film = r#"{"Id":"f1","Name":"Film","Type":"Movie","RunTimeTicks":72000000000}"#;
    let plan = r#"{"PlaySessionId":"s1","MediaSources":[{"Id":"f1","Container":"mkv","SupportsDirectPlay":true,"SupportsDirectStream":true,"SupportsTranscoding":true,"RunTimeTicks":72000000000,"MediaStreams":[{"Index":0,"Type":"Video","Codec":"h264"},{"Index":1,"Type":"Audio","Codec":"aac"}]}]}"#;
    let mock = MockTransport::new()
        .route("/Items/f1", 200, film)
        .route("/Items/f1/PlaybackInfo", 200, plan)
        .route("/Users/u1", 200, user);
    let dir = dir(tag);
    let core =
        swiftly_desktop::store::open_in_config_dir(&dir, || Core::open_with(Some(mock))).unwrap();
    let session = Session {
        access_token: "tok".into(),
        user_id: "u1".into(),
        user_name: "demo".into(),
        server_url: "http://home.test:8096".into(),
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
    let prepared = core
        .prepare_play(
            &core.account().unwrap(),
            PlayRequest {
                item_id: "f1".into(),
                since: 0.0,
                source_id: None,
            },
        )
        .0
        .recv_timeout(Duration::from_secs(20))
        .unwrap()
        .unwrap()
        .settled();
    prepared.ready().unwrap().extra().clone()
}

#[test]
fn a_film_start_brings_the_accounts_rights_from_the_server() {
    let no = film_start(
        "rights-no",
        r#"{"Id":"u1","Configuration":{"EnableNextEpisodeAutoPlay":false},"Policy":{"EnableVideoPlaybackTranscoding":false}}"#,
    );
    assert_eq!(
        (no.convert_allowed, no.account_next),
        (Some(false), Some(false))
    );
    let silent = film_start("rights-silent", r#"{"Id":"u1"}"#);
    assert_eq!((silent.convert_allowed, silent.account_next), (None, None));
}

/// Plans every title at once, with what a real plan brings along.
struct Plans;
impl Planner for Plans {
    fn plan(&self, ask: PlanAsk) -> Pending<Result<Switched, String>> {
        let (tx, rx) = Pending::channel();
        let mut spec = screen(PlayerScenario::Playing).vm().spec();
        spec.item_id = ask.id.clone();
        let mut title = Switched::bare(spec, ("Titel".into(), String::new()));
        title.extra = Some(ReadyExtra::default());
        let _ = tx.send(Ok(title));
        rx
    }
    fn quality(&self) -> Quality {
        Quality {
            direct_play: true,
            limit: 0,
        }
    }
    fn save_quality(&self, _quality: Quality) {}
}

fn picture_up(s: &mut PlayerScreen, now: f64) {
    for e in [
        EngineEvent::LoadFinished { attempt: 1 },
        EngineEvent::Duration(2700.0),
        EngineEvent::State(EngineState::Playing),
        EngineEvent::FirstFrame,
    ] {
        s.engine_event(e, now);
    }
}

/// F-117: a channel has no quality row, and the switch of the technical overlay sat behind it. In the TV form it keeps a
/// page of its own and works; the desktop box shows none, as on the Mac.
#[test]
fn a_channel_keeps_the_switch_of_the_technical_overlay_in_the_tv_form() {
    use swiftly_vm::{MenuAction, MenuLevel};
    let st = store("badge");
    let env = Env::new(Size::new(1920.0, 1080.0), 1.0, Idiom::Tv);
    let mut tv = PlayerScreen::new(env, Cx::deterministic(), PlayerScenario::LiveChannel, 0.0);
    tv.set_store(Arc::clone(&st), 0.0);
    let mut now = frames(&mut tv, 0.0);
    tv.send_intent(PlayerIntent::Layer(Some(PlayerLayer::Settings)), now);
    now = frames(&mut tv, now);
    let page = tv
        .menu_action(|a| matches!(a, MenuAction::Open(MenuLevel::Quality)))
        .expect("the row of the overlay");
    tv.menu_press(page, now);
    now = frames(&mut tv, now);
    let switch = tv
        .menu_action(|a| matches!(a, MenuAction::TechBadge(true)))
        .expect("its switch");
    assert!(
        tv.menu_action(|a| matches!(a, MenuAction::Player(PlayerIntent::Quality(_))))
            .is_none(),
        "no quality to choose"
    );
    tv.menu_press(switch, now);
    assert_eq!(st.get("technikschild"), Some(Value::Bool(true)));

    let mut desk = screen(PlayerScenario::LiveChannel);
    let now = frames(&mut desk, 0.0);
    assert!(!offers_quality(&mut desk, now));
}

#[test]
fn a_quality_choice_is_still_marked_after_its_reload() {
    let mut s = screen(PlayerScenario::Playing);
    s.set_store(store("quality"), 0.0);
    s.set_planner(Arc::new(Plans));
    let now = frames(&mut s, 0.0);
    s.send_intent(PlayerIntent::Quality(Some(8)), now);
    let now = frames(&mut s, now);
    assert!(!s.switching(), "the plan has arrived");
    picture_up(&mut s, now);
    frames(&mut s, now);
    assert_eq!(
        s.vm().controls().quality,
        Some(Quality {
            direct_play: false,
            limit: 8
        })
    );
}

/// Plans every title; the limit is 8, and only the second title plays nothing within it.
struct Limited(std::sync::Mutex<Vec<PlanAsk>>);
impl Planner for Limited {
    fn plan(&self, ask: PlanAsk) -> Pending<Result<Switched, String>> {
        let (tx, rx) = Pending::channel();
        let mut asked = self.0.lock().unwrap();
        asked.push(ask.clone());
        let mut spec = screen(PlayerScenario::Playing).vm().spec();
        spec.item_id = ask.id;
        spec.next.as_mut().unwrap().id = format!("next-{}", asked.len());
        let mut title = Switched::bare(spec, ("Titel".into(), String::new()));
        title.extra = Some(ReadyExtra {
            without_limit: asked.len() == 2,
            ..ReadyExtra::default()
        });
        let _ = tx.send(Ok(title));
        rx
    }
    fn quality(&self) -> Quality {
        EIGHT
    }
    fn save_quality(&self, _quality: Quality) {
        panic!("nobody chose a quality");
    }
}

const EIGHT: Quality = Quality {
    direct_play: false,
    limit: 8,
};

/// A title that had to start without the chosen limit says "Original" in the player, at its start as after a change of
/// title; the title after it is asked with the limit again and says so.
#[test]
fn a_title_that_started_without_the_limit_says_original() {
    let shown = |s: &PlayerScreen| s.vm().controls().quality.map(|q| q.direct_play);
    let mut s = screen(PlayerScenario::Playing);
    s.set_store(store("without-limit"), 0.0);
    s.set_without_limit(true);
    let plans = Arc::new(Limited(std::sync::Mutex::default()));
    s.set_planner(Arc::clone(&plans) as Arc<dyn Planner>);
    assert_eq!(shown(&s), Some(true));
    // What the account says arrives later and changes nothing about it.
    s.set_title_facts(None, None, Some(true));
    assert_eq!(shown(&s), Some(true));
    let mut now = 0.0;
    for (n, original) in [(1, false), (2, true), (3, false)] {
        now = frames(&mut s, now);
        s.send_intent(PlayerIntent::NextEpisode, now);
        now = frames(&mut s, now);
        assert!(!s.switching(), "the plan has arrived");
        picture_up(&mut s, now);
        now = frames(&mut s, now);
        let asked = plans.0.lock().unwrap().clone();
        assert_eq!(asked.len(), n);
        assert_eq!(asked[n - 1].quality, EIGHT, "{n}");
        assert_eq!(s.vm().spec().item_id, asked[n - 1].id);
        assert_eq!(shown(&s), Some(original), "{n}");
    }
}

fn kept(st: &JsonFileStore) -> Option<Value> {
    st.get("bildformat")
}

fn last_fill(s: &PlayerScreen) -> Option<String> {
    s.engine_calls()
        .into_iter()
        .rev()
        .find(|c| c.starts_with("fill "))
}

#[test]
fn the_picture_format_is_kept_for_the_next_player() {
    let st = store("picture");
    let mut s = screen(PlayerScenario::Playing);
    s.set_store(Arc::clone(&st), 0.0);
    assert_eq!(kept(&st), None, "opening the player chooses nothing");
    // The menu's row.
    s.send_intent(PlayerIntent::Picture(PictureMode::Fill), 10.0);
    assert_eq!(kept(&st), Some(Value::Str("fill".into())));

    let mut next = screen(PlayerScenario::Playing);
    next.set_store(Arc::clone(&st), 0.0);
    assert_eq!(last_fill(&next).as_deref(), Some("fill true"));
    // The picture's own size follows too: a pinch out has nothing left to fill, a pinch in goes back.
    next.pinch(1.5, 20.0);
    assert_eq!(kept(&st), Some(Value::Str("fill".into())));
    next.pinch(0.5, 30.0);
    assert_eq!(kept(&st), Some(Value::Str("original".into())));
    assert_eq!(last_fill(&next).as_deref(), Some("fill false"));

    // "Zoomen" is kept as itself and reaches the engine as itself, also in the next player.
    next.send_intent(PlayerIntent::Picture(PictureMode::Zoom), 40.0);
    assert_eq!(kept(&st), Some(Value::Str("zoom".into())));
    let mut third = screen(PlayerScenario::Playing);
    third.set_store(Arc::clone(&st), 0.0);
    assert_eq!(kept(&st), Some(Value::Str("zoom".into())));
    for s in [&next, &third] {
        assert!(s.engine_calls().iter().any(|c| c == "picture zoom"));
    }
}

#[test]
fn the_older_fill_switch_counts_until_a_format_is_chosen() {
    let st = store("legacy");
    st.set("bildfuellend", Value::Bool(true)).unwrap();
    let mut s = screen(PlayerScenario::Playing);
    s.set_store(Arc::clone(&st), 0.0);
    assert_eq!(last_fill(&s).as_deref(), Some("fill true"));
    s.send_intent(PlayerIntent::Picture(PictureMode::Original), 10.0);
    let mut next = screen(PlayerScenario::Playing);
    next.set_store(st, 0.0);
    assert_ne!(last_fill(&next).as_deref(), Some("fill true"));
}

/// "Zeit anpassen": a held "Später" goes on counting by itself, and letting go is not one more step. A short press is one.
#[test]
fn a_held_time_button_repeats() {
    use swiftly_vm::MenuAction;
    let mut s = screen(PlayerScenario::Playing);
    let mut now = frames(&mut s, 0.0);
    // Open the tracks box and go to the page through its own row.
    now = {
        let _ = s.key(swiftly_desktop::player_screen::PlayerKey::Char('t'), now);
        frames(&mut s, now)
    };
    let act = s
        .menu_action(|a| {
            matches!(
                a,
                MenuAction::Open(swiftly_vm::MenuLevel::TimeAdjust(
                    swiftly_vm::TrackTab::Subtitles
                ))
            )
        })
        .expect("the row \"Zeit anpassen\"");
    s.menu_press(act, now);
    now = frames(&mut s, now);
    let later = s
        .menu_action(
            |a| matches!(a, MenuAction::Player(PlayerIntent::SubtitleOffsetStep(n)) if *n > 0),
        )
        .expect("the button \"Später\"");
    let [x, y, w, h] = s.frame_of(&format!("pm:{later}")).expect("drawn");
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    let ms = |s: &PlayerScreen| s.vm().tracks().subtitle_delay_ms;

    s.touch_down(x, y, now);
    s.touch_up(x, y, now + 50.0);
    now = frames(&mut s, now + 50.0);
    let step = ms(&s);
    assert!(step > 0, "a short press is one step");

    s.touch_down(x, y, now);
    let end = now + 1100.0;
    while now < end {
        now += 16.0;
        let _ = s.frame(now);
    }
    let held = ms(&s);
    assert!(
        (step * 5..=step * 9).contains(&held),
        "about six repeats in 1.1 s: {held} ms"
    );
    s.touch_up(x, y, now);
    now = frames(&mut s, now);
    frames(&mut s, now);
    assert_eq!(ms(&s), held, "letting go stops it and adds nothing");
}
