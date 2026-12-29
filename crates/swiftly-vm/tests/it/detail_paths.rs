//! The detail view model off the happy path: signed out, failing calls (flag, similar, trailer, reset,
//! metadata), trailer fall-through to the web, menu picks, account switch with late answers, the stored
//! copy and cache events. Complements `detail_vm.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::account;
use common::script::{Script, host, list, wait_for};
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_model::Item;
use swiftly_vm::{
    AccountRef, DetailEffect, DetailIntent, DetailOptions, DetailVm, Host, MenuKind, PlayAction,
    ProofPhase, ViewCache,
};

fn entry_json(extra: serde_json::Value) -> Item {
    let mut v = serde_json::json!({
        "Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
        "UserData": {"Played": false, "IsFavorite": false}
    });
    for (k, val) in extra.as_object().cloned().unwrap_or_default() {
        v[k] = val;
    }
    serde_json::from_value(v).unwrap()
}

fn entry() -> Item {
    entry_json(serde_json::json!({}))
}

fn path_count(net: &Script, suffix: &str) -> usize {
    net.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.url.path().ends_with(suffix))
        .count()
}

/// A healthy server: the title, a plan, two similar titles. `similar_up` switches the similar list off.
fn server(similar_up: Arc<AtomicBool>) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path();
        if p.ends_with("/Items/f1") {
            return Some(
                serde_json::json!({"Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
                "Overview": "Text", "Genres": ["Drama"], "MediaSources": [{"Id": "s0", "Name": "V0"}],
                "UserData": {"Played": false, "IsFavorite": false}})
                .to_string(),
            );
        }
        if p.ends_with("/Items/f1/PlaybackInfo") {
            return Some(
                serde_json::json!({"PlaySessionId": "ps", "MediaSources": [{"Id": "s0",
                "Container": "mkv", "SupportsDirectPlay": true, "MediaStreams": []}]})
                .to_string(),
            );
        }
        if p.ends_with("/Items/f1/Similar") {
            if !similar_up.load(Ordering::SeqCst) {
                return None;
            }
            let o = serde_json::json!({"Id": "o1", "Name": "Anderer", "Type": "Movie"});
            return Some(list(&[o], 1));
        }
        if p.ends_with("/SpecialFeatures") || p.ends_with("/LocalTrailers") {
            return Some("[]".into());
        }
        Some("{}".into())
    })
}

fn up() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(true))
}

fn vm_for(
    net: &Arc<Script>,
    item: Item,
    host: Host,
    account_: Option<AccountRef>,
) -> DetailVm<Script> {
    DetailVm::new(net.clone(), host, item, account_).unwrap()
}

fn signed_in(net: &Arc<Script>) -> DetailVm<Script> {
    vm_for(net, entry(), host(), Some(account("TOKEN-A")))
}

#[test]
fn signed_out_every_server_action_says_so_or_stays_silent() {
    let net = server(up());
    let vm = vm_for(&net, entry(), host(), None);
    vm.send(DetailIntent::Load);
    vm.send(DetailIntent::Refresh);
    vm.send(DetailIntent::RetrySimilar);
    assert!(net.urls().is_empty());
    for kind in [MenuKind::ResetProgress, MenuKind::RefreshMetadata] {
        vm.send(DetailIntent::DismissMessage);
        assert!(vm.actions().message.is_none());
        vm.send(DetailIntent::Menu(kind));
        assert_eq!(vm.actions().message.as_deref(), Some("Nicht angemeldet."));
    }
    vm.send(DetailIntent::DismissMessage);
    vm.send(DetailIntent::Trailer);
    assert_eq!(vm.actions().message.as_deref(), Some("Nicht angemeldet."));
    assert!(vm.take_effects().is_empty());
    assert!(net.urls().is_empty(), "nothing was sent: {:?}", net.urls());
}

#[test]
fn a_failed_watched_flag_goes_back_with_the_reason_and_a_new_try_clears_it() {
    let fail = Arc::new(AtomicBool::new(true));
    let f = fail.clone();
    let net = Script::new(move |r| {
        if r.url.path().contains("UserPlayedItems") && f.load(Ordering::SeqCst) {
            None
        } else {
            Some("{}".into())
        }
    });
    let vm = signed_in(&net);
    vm.send(DetailIntent::SetWatched { on: true });
    assert!(vm.actions().watched, "at once");
    wait_for("revert", || vm.actions().toggle_error.is_some());
    assert!(!vm.actions().watched, "put back");
    fail.store(false, Ordering::SeqCst);
    vm.send(DetailIntent::SetWatched { on: true });
    assert!(
        vm.actions().toggle_error.is_none(),
        "the old reason is cleared before the new try"
    );
    wait_for("second call", || net.count("UserPlayedItems/f1") == 2);
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert!(vm.actions().watched && vm.actions().toggle_error.is_none());
}

#[test]
fn retry_similar_replaces_a_failed_row_and_a_new_failure_is_shown_again() {
    let similar = up();
    similar.store(false, Ordering::SeqCst);
    let net = server(similar.clone());
    let vm = signed_in(&net);
    vm.send(DetailIntent::Load);
    wait_for("bottom", || vm.bottom().ready);
    assert!(vm.bottom().similar_failed);
    similar.store(true, Ordering::SeqCst);
    vm.send(DetailIntent::RetrySimilar);
    wait_for("recovered", || {
        !vm.bottom().similar_failed && vm.bottom().similar.len() == 1
    });
    assert_eq!(vm.bottom().similar[0].id, "o1");
    // A failure after a success keeps the success visible (only the flag is set).
    similar.store(false, Ordering::SeqCst);
    vm.send(DetailIntent::RetrySimilar);
    wait_for("failed again", || vm.bottom().similar_failed);
    assert_eq!(vm.bottom().similar.len(), 1);
}

fn trailer_item() -> Item {
    entry_json(serde_json::json!({"RemoteTrailers": [{"Url": "https://example.com/trailer"}]}))
}

fn trailer_server(local: serde_json::Value, plan_ok: Option<bool>) -> Arc<Script> {
    Script::new(move |r| {
        let p = r.url.path();
        if p.ends_with("/Items/f1/LocalTrailers") {
            return Some(local.to_string());
        }
        if p.ends_with("/PlaybackInfo") {
            return match plan_ok {
                None => None,
                Some(false) => Some(serde_json::json!({"MediaSources": []}).to_string()),
                Some(true) => Some(
                    serde_json::json!({"PlaySessionId": "p", "MediaSources": [{"Id": "x",
                    "SupportsDirectPlay": true}]})
                    .to_string(),
                ),
            };
        }
        Some("{}".into())
    })
}

fn web_enabled() -> DetailIntent {
    DetailIntent::Options(Box::new(DetailOptions {
        can_open_web: true,
        ..DetailOptions::default()
    }))
}

#[test]
fn a_trailer_that_cannot_be_planned_falls_through_to_the_linked_page() {
    let local = serde_json::json!([{"Id": "t1", "Name": "T", "Type": "Trailer"}]);
    let net = trailer_server(local, None);
    let vm = vm_for(&net, trailer_item(), host(), Some(account("TOKEN-A")));
    vm.send(web_enabled());
    vm.send(DetailIntent::Trailer);
    wait_for("effect", || vm.actions().effect_seq > 0);
    match vm.take_effects().as_slice() {
        [DetailEffect::OpenWeb(url)] => assert_eq!(url.as_str(), "https://example.com/trailer"),
        other => panic!("{other:?}"),
    }
    assert_eq!(path_count(&net, "/Items/t1/PlaybackInfo"), 1);
    assert!(
        vm.actions().message.is_none(),
        "the failed plan is not mentioned when the web page opens"
    );
}

#[test]
fn a_last_trailer_that_fails_says_why_and_a_planless_one_stays_silent() {
    let local = serde_json::json!([{"Id": "t1", "Name": "T", "Type": "Trailer"}]);
    // Web is not allowed: the file is the last candidate and its failure is reported.
    let net = trailer_server(local.clone(), None);
    let vm = vm_for(&net, trailer_item(), host(), Some(account("TOKEN-A")));
    vm.send(DetailIntent::Trailer);
    wait_for("reason", || vm.actions().message.is_some());
    assert_ne!(
        vm.actions().message.as_deref(),
        Some("Für diesen Titel liegt kein Trailer vor.")
    );
    assert!(vm.take_effects().is_empty());

    // A server that names no source for the trailer is "nothing to play", not an error text.
    let net = trailer_server(local, Some(false));
    let vm = vm_for(&net, entry(), host(), Some(account("TOKEN-A")));
    vm.send(DetailIntent::Trailer);
    wait_for("asked", || path_count(&net, "/Items/t1/PlaybackInfo") == 1);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(vm.actions().message.is_none());
    assert!(vm.take_effects().is_empty());
}

#[test]
fn a_linked_trailer_alone_opens_the_web_and_without_permission_says_there_is_none() {
    let net = trailer_server(serde_json::json!([]), Some(true));
    let vm = vm_for(&net, trailer_item(), host(), Some(account("TOKEN-A")));
    vm.send(DetailIntent::Trailer);
    wait_for("message", || vm.actions().message.is_some());
    assert_eq!(
        vm.actions().message.as_deref(),
        Some("Für diesen Titel liegt kein Trailer vor.")
    );
    vm.send(web_enabled());
    vm.send(DetailIntent::Trailer);
    wait_for("effect", || vm.actions().effect_seq > 0);
    assert!(matches!(
        vm.take_effects().as_slice(),
        [DetailEffect::OpenWeb(_)]
    ));
}

#[test]
fn a_trailer_with_a_plan_plays_it() {
    let local = serde_json::json!([{"Id": "t1", "Name": "T", "Type": "Trailer"}]);
    let net = trailer_server(local, Some(true));
    let vm = vm_for(&net, entry(), host(), Some(account("TOKEN-A")));
    vm.send(DetailIntent::Trailer);
    wait_for("effect", || vm.actions().effect_seq > 0);
    assert!(
        matches!(vm.take_effects().as_slice(), [DetailEffect::PlayTrailer { item, .. }] if item.id == "t1")
    );
}

#[test]
fn menu_picks_play_toggle_or_pass_on_to_the_host() {
    let net = server(up());
    let vm = signed_in(&net);
    vm.send(DetailIntent::Load);
    wait_for("title", || vm.actions().play.ready.is_ready());
    // Play and "from start" queue the very action the buttons would give.
    vm.send(DetailIntent::Menu(MenuKind::Play));
    vm.send(DetailIntent::Menu(MenuKind::PlayFromStart));
    let expected = vm.play(None);
    assert!(matches!(expected, PlayAction::Start { .. }));
    assert_eq!(
        vm.take_effects(),
        [
            DetailEffect::Play(expected.clone()),
            DetailEffect::Play(vm.play_from_start(None))
        ]
    );
    // Watched marks go to the server and flip the toggle at once.
    vm.send(DetailIntent::Menu(MenuKind::MarkWatched));
    assert!(vm.actions().watched);
    wait_for("mark", || net.count("UserPlayedItems/f1") == 1);
    vm.send(DetailIntent::Menu(MenuKind::MarkUnwatched));
    assert!(!vm.actions().watched);
    wait_for("unmark", || net.count("UserPlayedItems/f1") == 2);
    let methods: Vec<String> = net
        .seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.url.path().contains("UserPlayedItems/f1"))
        .map(|r| format!("{:?}", r.method))
        .collect();
    assert_eq!(methods.len(), 2);
    assert_ne!(
        methods[0], methods[1],
        "mark and unmark use different verbs"
    );
    // Both writes reached the server: the host hears twice that the watched state changed.
    let heard = std::cell::RefCell::new(Vec::new());
    wait_for("state changed", || {
        heard.borrow_mut().extend(vm.take_effects());
        heard.borrow().len() == 2
    });
    assert_eq!(
        *heard.borrow(),
        [DetailEffect::StateChanged, DetailEffect::StateChanged]
    );
    // Everything else is the host's business.
    vm.send(DetailIntent::Menu(MenuKind::Together));
    vm.send(DetailIntent::Menu(MenuKind::PlayOn {
        id: "d1".into(),
        name: "TV".into(),
    }));
    assert_eq!(
        vm.take_effects(),
        [
            DetailEffect::Menu(MenuKind::Together),
            DetailEffect::Menu(MenuKind::PlayOn {
                id: "d1".into(),
                name: "TV".into()
            })
        ]
    );
}

#[test]
fn play_from_start_keeps_every_kind_of_action_but_drops_the_resume_point() {
    let net = server(up());
    let item = entry_json(
        serde_json::json!({"MediaSources": [{"Id": "a", "Name": "A"}, {"Id": "b", "Name": "B"}],
        "UserData": {"PlaybackPositionTicks": 18_000_000_000_i64}}),
    );
    let vm = vm_for(&net, item, host(), Some(account("TOKEN-A")));
    // The list entry already knows two versions and the position: the press starts the default with the resume point.
    assert_eq!(
        vm.play(None),
        PlayAction::Start {
            item_id: "f1".into(),
            since: 1800.0,
            source_id: None
        }
    );
    assert_eq!(
        vm.play_from_start(None),
        PlayAction::Start {
            item_id: "f1".into(),
            since: 0.0,
            source_id: None
        }
    );
    // A chosen version starts at 0 and keeps the choice.
    match vm.play_from_start(Some("b")) {
        PlayAction::Start {
            since, source_id, ..
        } => assert_eq!((since, source_id.as_deref()), (0.0, Some("b"))),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_failing_reset_or_refresh_says_what_the_server_said_and_does_not_reload() {
    let net = Script::new(|r| {
        let p = r.url.path();
        if p.contains("UserPlayedItems") || p.contains("/Refresh") {
            None
        } else {
            Some("{}".into())
        }
    });
    let vm = signed_in(&net);
    vm.send(DetailIntent::Menu(MenuKind::ResetProgress));
    wait_for("reset reason", || vm.actions().message.is_some());
    let reset = vm.actions().message.clone().unwrap();
    assert_ne!(reset, "Der Fortschritt ist zurückgesetzt.");
    assert!(
        vm.take_effects().is_empty(),
        "no StateChanged after a failure"
    );
    assert_eq!(
        path_count(&net, "/Items/f1"),
        0,
        "no reload after a failure"
    );
    vm.send(DetailIntent::DismissMessage);
    vm.send(DetailIntent::Menu(MenuKind::RefreshMetadata));
    wait_for("refresh reason", || vm.actions().message.is_some());
    assert_ne!(
        vm.actions().message.as_deref(),
        Some("Der Server liest die Metadaten neu ein.")
    );
}

#[test]
fn a_successful_reset_tells_the_host_and_reloads_the_title() {
    let net = server(up());
    let vm = signed_in(&net);
    vm.send(DetailIntent::Menu(MenuKind::ResetProgress));
    wait_for("reload", || path_count(&net, "/Items/f1") == 1);
    assert_eq!(
        vm.actions().message.as_deref(),
        Some("Der Fortschritt ist zurückgesetzt.")
    );
    assert_eq!(vm.take_effects(), [DetailEffect::StateChanged]);
}

#[test]
fn a_local_plan_none_keeps_the_servers_plan() {
    let net = server(up());
    let vm = signed_in(&net);
    vm.send(DetailIntent::Load);
    wait_for("plan", || vm.actions().proof.visible && vm.plan().is_some());
    let plan = vm.plan().unwrap();
    vm.send(DetailIntent::LocalPlan(None));
    assert_eq!(vm.plan().as_deref(), Some(&*plan));
}

fn headers_of(net: &Script, path_part: &str) -> Vec<String> {
    net.seen
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.url.path().contains(path_part))
        .flat_map(|r| {
            r.headers
                .iter()
                .map(|(_, v)| v.clone())
                .chain(std::iter::once(r.url.to_string()))
        })
        .collect()
}

#[test]
fn switching_the_account_starts_over_with_the_new_token() {
    let net = server(up());
    let vm = signed_in(&net);
    vm.send(DetailIntent::Load);
    wait_for("page", || {
        vm.bottom().ready && vm.actions().play.ready.is_ready()
    });
    assert!(
        headers_of(&net, "/Items/f1")
            .iter()
            .any(|h| h.contains("TOKEN-A"))
    );
    // Hold the new account's answers: otherwise a fast server (or a loaded machine) finishes the reload
    // before the assertions below look at the cleared state.
    net.gate.close();
    vm.send(DetailIntent::SetWatchlist { on: true });
    vm.send(DetailIntent::AccountSwitched {
        account: Some(account("TOKEN-B")),
    });
    // Gone at once: the toggles are the list entry's, the bottom is not ready, the play button is gray.
    assert!(!vm.actions().favorite);
    assert!(!vm.bottom().ready);
    assert!(!vm.actions().play.ready.is_ready());
    assert_eq!(vm.play(None), PlayAction::Wait);
    net.gate.open();
    wait_for("second load", || {
        vm.bottom().ready && vm.actions().play.ready.is_ready()
    });
    assert!(
        headers_of(&net, "/Items/f1")
            .iter()
            .any(|h| h.contains("TOKEN-B"))
    );
}

#[test]
fn switching_to_signed_out_ignores_late_answers_of_the_old_account() {
    let net = server(up());
    net.gate.close();
    let vm = signed_in(&net);
    vm.send(DetailIntent::Load);
    wait_for("requests are out", || path_count(&net, "/Items/f1") == 1);
    vm.send(DetailIntent::AccountSwitched { account: None });
    net.gate.open();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!vm.bottom().ready);
    assert!(vm.bottom().similar.is_empty());
    assert!(vm.plan().is_none());
    assert!(!vm.actions().play.ready.is_ready());
    assert_eq!(vm.hero().overview, None);
}

fn cached_host() -> (Host, ViewCache) {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    (
        Host {
            cache: Some(cache.clone()),
            ..host()
        },
        cache,
    )
}

fn changed(ids: &str) -> swiftly_cache::Invalidation {
    let message = format!(
        r#"{{"MessageType":"LibraryChanged","Data":{{"ItemsAdded":[],"ItemsUpdated":[{ids}],"ItemsRemoved":[]}}}}"#
    );
    swiftly_cache::parse_ws(&message).unwrap()
}

/// F-443: a film put on the watchlist, then opened without the server from a place that knows nothing of it ("Downloads"):
/// the stored title carries the new state. A write the server refuses leaves it as it was.
#[test]
fn the_stored_title_follows_the_watchlist() {
    for (refused, stored) in [(false, true), (true, false)] {
        let (host_a, cache) = cached_host();
        let healthy = server(up());
        let net = Script::new(move |r| {
            if refused && r.url.path().contains("UserFavoriteItems") {
                return None;
            }
            healthy.answer(r)
        });
        let first = vm_for(&net, entry(), host_a, Some(account("TOKEN-A")));
        first.send(DetailIntent::Load);
        wait_for("page", || first.bottom().ready && !first.busy());
        first.send(DetailIntent::SetWatchlist { on: true });
        wait_for("the write", || !first.busy());
        assert_eq!(first.actions().favorite, !refused);

        net.offline.store(true, Ordering::SeqCst);
        let mut unknown = entry();
        unknown.user_data = None;
        let later = Host {
            cache: Some(cache),
            ..host()
        };
        let second = vm_for(&net, unknown, later, Some(account("TOKEN-A")));
        second.send(DetailIntent::Load);
        wait_for("no answer", || !second.busy());
        assert_eq!(second.actions().favorite, stored, "refused: {refused}");
        assert_eq!(second.hero().overview.as_deref(), Some("Text"));
    }
}

#[test]
fn a_second_visit_paints_the_stored_title_while_the_server_is_gone() {
    let (host_a, cache) = cached_host();
    let net = server(up());
    let first = vm_for(&net, entry(), host_a, Some(account("TOKEN-A")));
    first.send(DetailIntent::Load);
    wait_for("page", || {
        first.hero().overview.as_deref() == Some("Text") && first.bottom().ready
    });

    let gone = server(up());
    gone.offline.store(true, Ordering::SeqCst);
    let second = vm_for(
        &gone,
        entry(),
        Host {
            cache: Some(cache.clone()),
            ..host()
        },
        Some(account("TOKEN-A")),
    );
    assert_eq!(
        second.hero().overview.as_deref(),
        Some("Text"),
        "the stored copy stands in frame 1, before any load"
    );
    second.send(DetailIntent::Load);
    wait_for("stored copy", || {
        second.hero().overview.as_deref() == Some("Text")
    });
    // The stored copy has no versions: Play is not offered from it alone... but a failed fresh load
    // lets a press resolve the title.
    wait_for("failure", || second.actions().play.ready.is_ready());
    assert!(matches!(second.play(None), PlayAction::Resolve { .. }));

    // Another account never sees the copy.
    let third = vm_for(
        &gone,
        entry(),
        Host {
            cache: Some(cache),
            ..host()
        },
        Some(account("TOKEN-OTHER")),
    );
    third.send(DetailIntent::Load);
    wait_for("asked", || gone.count("/Items/f1") >= 2);
    assert_eq!(third.hero().overview, None);
}

/// Second visit: the tile in hand knows the resume point, the stored copy of the first visit was written before the
/// viewer got that far. The label, the remaining time and the bar come from the tile and never flip in between
/// ("Fortsetzen ab 20 Min." -> "Abspielen" -> "Fortsetzen ...").
#[test]
fn a_second_visit_keeps_the_resume_label_the_tile_carries_while_the_stored_copy_paints() {
    let (host_a, cache) = cached_host();
    // The film as the server answers it: `position` is the viewer's resume point in ticks (none: not started).
    let film = |position: Option<i64>| {
        let mut user = serde_json::json!({"Played": false, "IsFavorite": false});
        if let Some(p) = position {
            user["PlaybackPositionTicks"] = serde_json::json!(p);
        }
        let answer =
            serde_json::json!({"Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
            "Overview": "Text", "Genres": ["Drama"], "RunTimeTicks": 72_000_000_000_i64,
            "MediaSources": [{"Id": "s0", "Name": "V0"}], "UserData": user})
            .to_string();
        Script::new(move |r| {
            let p = r.url.path();
            if p.ends_with("/Items/f1") {
                return Some(answer.clone());
            }
            if p.ends_with("/Items/f1/PlaybackInfo") {
                return Some(
                    serde_json::json!({"PlaySessionId": "ps", "MediaSources": [{"Id": "s0",
                    "Container": "mkv", "SupportsDirectPlay": true, "MediaStreams": []}]})
                    .to_string(),
                );
            }
            Some("{}".into())
        })
    };
    // First visit: the stored copy is written before the viewer got anywhere.
    let net = film(None);
    let first = vm_for(&net, entry(), host_a, Some(account("TOKEN-A")));
    first.send(DetailIntent::Load);
    wait_for("first visit", || {
        first.hero().overview.as_deref() == Some("Text") && first.bottom().ready
    });
    assert_eq!(
        first.actions().play.label,
        "Abspielen",
        "the stored copy has no resume point"
    );

    // Second visit: the viewer has watched 20 minutes meanwhile; the server and the tile know it.
    let second_net = film(Some(12_000_000_000));
    // The fresh answer is held back, so the stored copy is on screen alone.
    second_net.gate.close();
    let tile = entry_json(serde_json::json!({"RunTimeTicks": 72_000_000_000_i64,
        "UserData": {"Played": false, "IsFavorite": false, "PlaybackPositionTicks": 12_000_000_000_i64}}));
    let second = vm_for(
        &second_net,
        tile,
        Host {
            cache: Some(cache),
            ..host()
        },
        Some(account("TOKEN-A")),
    );
    let before = second.actions().play.clone();
    assert_eq!(before.label, "Fortsetzen ab 20 Min.");
    assert!(
        before.remaining.is_some(),
        "the tile knows the runtime and the position"
    );

    second.send(DetailIntent::Load);
    wait_for("stored copy", || {
        second.hero().overview.as_deref() == Some("Text")
    });
    let after = second.actions().play.clone();
    assert_eq!(after, before, "the stored copy must not change the button");

    second_net.gate.open();
    wait_for("fresh title", || second.actions().play.ready.is_ready());
    assert_eq!(second.actions().play.label, "Fortsetzen ab 20 Min.");
    assert_eq!(second.actions().play.remaining, before.remaining);
}

/// The skeleton chips describe the real slots: while the row waits, the part already names the stars and the age
/// rating the title in hand has (and only those), and the settled row keeps exactly them, so a chip that stays never
/// moves. Films without stars, without an age rating and with both.
#[test]
fn the_chips_that_can_exist_are_known_while_the_row_waits() {
    for (stars, age) in [
        (Some(7.5), Some("FSK 12")),
        (None, Some("FSK 12")),
        (Some(7.5), None),
        (None, None),
    ] {
        let mut extra = serde_json::json!({});
        if let Some(s) = stars {
            extra["CommunityRating"] = serde_json::json!(s);
        }
        if let Some(a) = age {
            extra["OfficialRating"] = serde_json::json!(a);
        }
        let tile = entry_json(extra.clone());
        // The fresh answer carries the same facts as the tile.
        let mut fresh = serde_json::json!({"Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
            "Overview": "Text", "MediaSources": [{"Id": "s0", "Name": "V0"}],
            "UserData": {"Played": false, "IsFavorite": false}});
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            fresh[k] = v;
        }
        let answer = fresh.to_string();
        let net = Script::new(move |r| {
            let p = r.url.path();
            if p.ends_with("/Items/f1") {
                return Some(answer.clone());
            }
            if p.ends_with("/Items/f1/PlaybackInfo") {
                return Some(
                    serde_json::json!({"PlaySessionId": "ps", "MediaSources": [{"Id": "s0",
                    "Container": "mkv", "SupportsDirectPlay": true, "MediaStreams": []}]})
                    .to_string(),
                );
            }
            Some("{}".into())
        });
        net.gate.close();
        let vm = vm_for(&net, tile, host(), Some(account("TOKEN-A")));
        vm.send(DetailIntent::Load);
        let waiting = vm.actions().proof.clone();
        assert_eq!(waiting.phase, ProofPhase::Waiting);
        assert_eq!(
            waiting.rating.is_some(),
            stars.is_some(),
            "stars slot while waiting, {stars:?}/{age:?}"
        );
        assert_eq!(
            waiting.age_rating.is_some(),
            age.is_some(),
            "age slot while waiting, {stars:?}/{age:?}"
        );
        net.gate.open();
        wait_for("settled", || {
            vm.actions().proof.phase == ProofPhase::Settled
        });
        let settled = vm.actions().proof.clone();
        assert_eq!(
            (waiting.rating, waiting.age_rating),
            (settled.rating, settled.age_rating)
        );
    }
}

/// The label of a second visit's first frame, with the stored copy of a first visit (written before the viewer got
/// anywhere) painting and the fresh answer held back. `stand_in` is what the host opens the page with.
fn second_visit_first_label(stand_in: impl FnOnce() -> Item) -> String {
    let (host_a, cache) = cached_host();
    let film = |position: Option<i64>| {
        let mut user = serde_json::json!({"Played": false, "IsFavorite": false});
        if let Some(p) = position {
            user["PlaybackPositionTicks"] = serde_json::json!(p);
        }
        let answer =
            serde_json::json!({"Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
            "Overview": "Text", "Genres": ["Drama"], "RunTimeTicks": 72_000_000_000_i64,
            "MediaSources": [{"Id": "s0", "Name": "V0"}], "UserData": user})
            .to_string();
        Script::new(move |r| {
            if r.url.path().ends_with("/Items/f1") {
                return Some(answer.clone());
            }
            Some("{}".into())
        })
    };
    let net = film(None);
    let first = vm_for(&net, entry(), host_a, Some(account("TOKEN-A")));
    first.send(DetailIntent::Load);
    wait_for("first visit", || {
        first.hero().overview.as_deref() == Some("Text") && first.bottom().ready
    });
    let second_net = film(Some(12_000_000_000));
    second_net.gate.close();
    let second = vm_for(
        &second_net,
        stand_in(),
        Host {
            cache: Some(cache),
            ..host()
        },
        Some(account("TOKEN-A")),
    );
    second.send(DetailIntent::Load);
    wait_for("stored copy", || {
        second.hero().overview.as_deref() == Some("Text")
    });
    let label = second.actions().play.label.clone();
    second_net.gate.open();
    label
}

/// Every host opens a page from the tile it was opened with (`swiftly_vm::tile_item` / `page_seed`). A stand-in made of
/// the id and the name alone (what the desktop used) has no user data, so the stored copy of an earlier visit, older
/// than the tile, wins and words the button "Abspielen" although the viewer is 20 minutes in.
#[test]
fn a_page_seeded_from_the_tile_words_play_from_the_tiles_resume_point_not_from_the_older_stored_copy()
 {
    use swiftly_vm::{Tile, TileFacts};
    let tile = Tile {
        id: "f1".into(),
        row_key: "f1".into(),
        title: "Film".into(),
        subtitle: None,
        progress: Some(1.0 / 6.0),
        image: None,
        badges: Vec::new(),
        remaining: None,
        facts: TileFacts {
            kind: Some("Movie".into()),
            name: "Film".into(),
            year: Some(2019),
            series_id: None,
            season_id: None,
            season_number: None,
            episode_number: None,
            child_count: None,
            position_ticks: Some(12_000_000_000),
            run_time_ticks: Some(72_000_000_000),
        },
    };
    assert_eq!(
        second_visit_first_label(|| swiftly_vm::tile_item(&tile)),
        "Fortsetzen ab 20 Min."
    );
    // The cause, pinned: without the tile's user data the older copy decides.
    let bare = || {
        serde_json::from_str::<Item>(r#"{"Id":"f1","Name":"Film","Type":"Movie"}"#).expect("item")
    };
    assert_eq!(second_visit_first_label(bare), "Abspielen");
}

#[test]
fn a_cache_event_of_the_account_refreshes_once_per_burst_and_other_accounts_do_nothing() {
    let (host_a, cache) = cached_host();
    let net = server(up());
    let vm = vm_for(&net, entry(), host_a, Some(account("TOKEN-A")));
    vm.send(DetailIntent::Load);
    wait_for("page", || {
        vm.bottom().ready && vm.actions().play.ready.is_ready()
    });
    let scope = ViewCache::scope(&account("TOKEN-A"));
    let before = path_count(&net, "/Items/f1");

    cache
        .entity_cache()
        .apply_event(&ViewCache::scope(&account("TOKEN-B")), &changed(r#""f1""#));
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(path_count(&net, "/Items/f1"), before);

    cache
        .entity_cache()
        .apply_event(&scope, &changed(r#""f1""#));
    wait_for("refresh", || path_count(&net, "/Items/f1") == before + 1);
    // The clock stands still: a second event inside three seconds belongs to the same burst.
    cache
        .entity_cache()
        .apply_event(&scope, &changed(r#""f1""#));
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(path_count(&net, "/Items/f1"), before + 1);
    // It is not lost: the page loads once more when the three seconds are over.
    wait_for("the last message", || {
        path_count(&net, "/Items/f1") == before + 2
    });
    // A refresh does not load the bottom again.
    assert_eq!(path_count(&net, "/Items/f1/Similar"), 1);

    // Once the page is gone its watcher is gone: what still waited, a dropped scope and later events reload nothing.
    cache
        .entity_cache()
        .apply_event(&scope, &changed(r#""f1""#));
    drop(vm);
    cache.entity_cache().drop_scope(&scope);
    cache
        .entity_cache()
        .apply_event(&scope, &changed(r#""f1""#));
    std::thread::sleep(std::time::Duration::from_millis(3500));
    assert_eq!(path_count(&net, "/Items/f1"), before + 2);
}

/// A film on the device, the server away: the error page would lie over the only button that works.
#[test]
fn a_copy_on_the_device_keeps_the_page_when_the_server_is_away() {
    let net = Script::new(|_| None);
    let vm = vm_for(&net, entry(), host(), Some(account("TOKEN-A")));
    vm.send(DetailIntent::Downloaded { on: true });
    vm.send(DetailIntent::Load);
    wait_for("bottom", || vm.bottom().ready);
    assert_eq!(vm.hero().failure, None);
    assert!(vm.actions().play.ready.is_ready());
    assert!(matches!(vm.play(None), PlayAction::Start { .. }));

    // The copy is removed while the page is open: nothing is left to play, so the page says why.
    vm.send(DetailIntent::Downloaded { on: false });
    wait_for("failure", || vm.hero().failure.is_some());
    vm.send(DetailIntent::Downloaded { on: true });
    assert_eq!(vm.hero().failure, None);
}

/// F-433: the page asks again by itself only when the server was silent; a refusal waits for the retry button.
#[test]
fn a_film_page_waits_for_a_silent_server_and_not_after_a_refusal() {
    let net = server(up());
    net.offline.store(true, Ordering::SeqCst);
    let vm = signed_in(&net);
    assert!(!vm.bottom().waits_for_server, "nothing was asked yet");
    vm.send(DetailIntent::Load);
    wait_for("silent", || {
        vm.bottom().ready && vm.bottom().waits_for_server && vm.hero().failure.is_some()
    });
    assert!(vm.bottom().similar_failed);

    net.offline.store(false, Ordering::SeqCst);
    vm.send(DetailIntent::Load);
    wait_for("everything there", || {
        !vm.bottom().waits_for_server && vm.bottom().similar.len() == 1
    });

    for status in [401_u16, 403, 404, 500] {
        let net = server(up());
        *net.force.lock().unwrap() = Some((status, String::new()));
        let vm = signed_in(&net);
        vm.send(DetailIntent::Load);
        wait_for("refused", || {
            vm.bottom().ready && vm.bottom().similar_failed && vm.hero().failure.is_some()
        });
        assert!(!vm.bottom().waits_for_server, "{status} is an answer");
    }
}

/// The similar titles alone: silent (a gateway without its server) and refused.
#[test]
fn similar_titles_alone_decide_whether_the_film_page_waits() {
    for (status, waits) in [(503_u16, true), (500, false)] {
        let net = server(up());
        *net.force_path.lock().unwrap() = Some(("/Similar".into(), status, String::new()));
        let vm = signed_in(&net);
        vm.send(DetailIntent::Load);
        wait_for("bottom", || vm.bottom().ready);
        assert!(vm.bottom().similar_failed);
        assert_eq!(vm.bottom().waits_for_server, waits, "{status}");
        // The retry button hears the other answer: the page follows it.
        let other = if waits { 500 } else { 503 };
        *net.force_path.lock().unwrap() = Some(("/Similar".into(), other, String::new()));
        vm.send(DetailIntent::RetrySimilar);
        wait_for("the new reason", || vm.bottom().waits_for_server != waits);
    }
}
