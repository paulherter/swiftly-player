//! Two loads of one title page on a slow server: the older one answers last and must not put the old state back, on the
//! page and in the stored copy. As long as no later one has answered it does count.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::script::{Script, host, list, wait_for};
use common::{Gate, account};
use swiftly_cache::{CacheConfig, EntityCache};
use swiftly_model::Item;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};
use swiftly_vm::{
    DetailEffect, DetailIntent, DetailVm, Host, SeriesEffect, SeriesIntent, SeriesSpec, SeriesVm,
    ViewCache,
};

const PARTS: [&str; 7] = [
    "/Items/f1",
    "/Items/ser",
    "/PlaybackInfo",
    "/Similar",
    "/NextUp",
    "ser/Seasons",
    "ser/Episodes",
];

/// A server in one of its states (1, 2): each answer is the state at the time of the question, however late it arrives.
struct Slow {
    net: Arc<Script>,
    state: Arc<AtomicUsize>,
    /// Holds back what is asked while it is set.
    hold: Mutex<Option<Arc<Gate>>>,
    /// Holds back the answer to a press ("Gesehen", watchlist) that is sent while it is set.
    hold_press: Mutex<Option<Arc<Gate>>>,
}

const PRESSES: [&str; 2] = ["/UserPlayedItems/", "/UserFavoriteItems/"];

fn is_press(path: &str) -> bool {
    PRESSES.iter().any(|p| path.contains(p))
}

impl HttpTransport for Slow {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        // Only what the page is made of: the collections of an account are asked for once for all its pages.
        let path = request.url.path();
        let held = PARTS.iter().any(|p| path.ends_with(p));
        let gate = if is_press(path) {
            &self.hold_press
        } else {
            &self.hold
        };
        let held = (held || is_press(path))
            .then(|| gate.lock().unwrap().clone())
            .flatten();
        let answer = self.net.send(request);
        async move {
            if let Some(gate) = held {
                gate.wait().await;
            }
            answer.await
        }
    }
}

impl Slow {
    fn new() -> Arc<Self> {
        let state = Arc::new(AtomicUsize::new(1));
        let now = state.clone();
        let net = Script::new(move |r| Some(answer(r.url.path(), now.load(Ordering::SeqCst))));
        Arc::new(Self {
            net,
            state,
            hold: Mutex::new(None),
            hold_press: Mutex::new(None),
        })
    }

    /// The answer to the next presses waits for the gate returned.
    fn held_press(&self) -> Arc<Gate> {
        let gate = Arc::new(Gate::default());
        *self.hold_press.lock().unwrap() = Some(gate.clone());
        gate
    }

    /// From now on the server says no to every press.
    fn refuses_presses(&self) {
        *self.net.refuse.lock().unwrap() = Some(|r| is_press(r.url.path()).then_some(500));
    }

    /// How many presses were sent.
    fn presses(&self) -> usize {
        let seen = self.net.seen.lock().unwrap();
        seen.iter().filter(|r| is_press(r.url.path())).count()
    }

    /// How often this address was asked for.
    fn asked(&self, end: &str) -> usize {
        let seen = self.net.seen.lock().unwrap();
        seen.iter().filter(|r| r.url.path().ends_with(end)).count()
    }

    /// From now on the server is in `state`, and what is asked waits for the gate returned.
    fn held(&self, state: usize) -> Arc<Gate> {
        let gate = Arc::new(Gate::default());
        self.state.store(state, Ordering::SeqCst);
        *self.hold.lock().unwrap() = Some(gate.clone());
        gate
    }

    /// From now on the server is in `state` and answers at once.
    fn quick(&self, state: usize) {
        self.state.store(state, Ordering::SeqCst);
        *self.hold.lock().unwrap() = None;
    }
}

fn answer(p: &str, state: usize) -> String {
    let says = format!("Stand {state}");
    let new = state > 1;
    let title = |id: &str, kind: &str| {
        serde_json::json!({"Id": id, "Name": "Titel", "Type": kind, "Overview": says,
            "MediaSources": [{"Id": "s0", "Name": "V0"}], "UserData": {"Played": new, "IsFavorite": new}})
    };
    let episode = |n: usize| {
        serde_json::json!({"Id": format!("e{n}"), "Name": format!("Folge {n} {says}"), "Type": "Episode",
            "IndexNumber": n, "ParentIndexNumber": 1, "SeasonId": "se1", "SeriesId": "ser",
            "UserData": {"Played": false}})
    };
    if p.ends_with("/Items/f1") {
        title("f1", "Movie").to_string()
    } else if p.ends_with("/Items/ser") {
        title("ser", "Series").to_string()
    } else if p.ends_with("/PlaybackInfo") {
        serde_json::json!({"PlaySessionId": "ps", "MediaSources": [{"Id": "s0", "Container": "mkv",
            "SupportsDirectPlay": new, "SupportsTranscoding": !new,
            "TranscodingUrl": (!new).then_some("/videos/x/master.m3u8"), "MediaStreams": []}]})
        .to_string()
    } else if p.ends_with("/Similar") {
        list(
            &[serde_json::json!({"Id": "o1", "Name": says, "Type": "Movie"})],
            1,
        )
    } else if p.ends_with("Shows/NextUp") {
        list(&[episode(state)], 1)
    } else if p.ends_with("Shows/ser/Seasons") {
        list(
            &[serde_json::json!({"Id": "se1", "Name": says, "Type": "Season"})],
            1,
        )
    } else if p.ends_with("Shows/ser/Episodes") {
        list(&[episode(1), episode(2)], 2)
    } else if p.ends_with("/SpecialFeatures") || p.ends_with("/LocalTrailers") {
        "[]".into()
    } else {
        "{}".into()
    }
}

fn cached() -> (ViewCache, Host) {
    let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
    let host = Host {
        cache: Some(cache.clone()),
        ..host()
    };
    (cache, host)
}

fn entry(id: &str, kind: &str) -> Item {
    serde_json::from_value(serde_json::json!({"Id": id, "Name": "Titel", "Type": kind})).unwrap()
}

fn stored(cache: &ViewCache, who: &str, id: &str) -> Option<String> {
    let title = cache.read_title(&ViewCache::scope(&account(who)), id);
    title.and_then(|t| t.overview)
}

/// Long enough for an answer that is let go now to have reached the page.
fn arrives() {
    std::thread::sleep(Duration::from_millis(300));
}

fn film(net: &Arc<Slow>, host: Host, who: &str) -> DetailVm<Slow> {
    DetailVm::new(net.clone(), host, entry("f1", "Movie"), Some(account(who))).unwrap()
}

/// What each answer of the film page says: title, plan, similar titles.
fn film_shows(vm: &DetailVm<Slow>, state: usize) -> bool {
    let (actions, bottom) = (vm.actions(), vm.bottom());
    let says = format!("Stand {state}");
    actions.watched == (state > 1)
        && vm.hero().overview.as_deref() == Some(says.as_str())
        && actions.proof.visible
        && actions.proof.direct_play == (state > 1)
        && bottom.similar.first().is_some_and(|t| t.title == says)
}

#[test]
fn an_older_answer_does_not_put_the_film_page_back() {
    let net = Slow::new();
    let (cache, host) = cached();
    let vm = film(&net, host, "late-1");
    let old = net.held(1);
    vm.send(DetailIntent::Load);
    wait_for("the first questions", || {
        ["/Items/f1", "/PlaybackInfo", "/Similar"]
            .iter()
            .all(|p| net.asked(p) > 0)
    });
    net.quick(2);
    vm.send(DetailIntent::Load);
    wait_for("the second load", || film_shows(&vm, 2));
    old.open();
    arrives();
    assert!(film_shows(&vm, 2), "{:?} {:?}", vm.hero(), vm.actions());
    assert_eq!(stored(&cache, "late-1", "f1").as_deref(), Some("Stand 2"));
}

#[test]
fn the_film_page_shows_an_older_answer_until_the_later_one_comes() {
    let net = Slow::new();
    let (_, host) = cached();
    let vm = film(&net, host, "late-2");
    let first = net.held(1);
    vm.send(DetailIntent::Load);
    wait_for("the first questions", || {
        ["/Items/f1", "/PlaybackInfo", "/Similar"]
            .iter()
            .all(|p| net.asked(p) == 1)
    });
    let second = net.held(2);
    vm.send(DetailIntent::Load);
    wait_for("the second questions", || {
        ["/Items/f1", "/PlaybackInfo", "/Similar"]
            .iter()
            .all(|p| net.asked(p) == 2)
    });
    // What the first load asks next is answered at once, in the state it began with.
    net.quick(1);
    first.open();
    wait_for("the older answer", || film_shows(&vm, 1));
    net.quick(2);
    second.open();
    wait_for("the later answer", || film_shows(&vm, 2));
}

fn series(net: &Arc<Slow>, host: Host, who: &str) -> SeriesVm<Slow> {
    let (entry, who) = (entry("ser", "Series"), Some(account(who)));
    SeriesVm::new(net.clone(), host, entry, SeriesSpec::default(), who).unwrap()
}

/// What the server knows about the viewer: the next episode, the series itself, the rows of the season.
fn series_stands(vm: &SeriesVm<Slow>, state: usize) -> bool {
    let (button, says) = (vm.button(), format!("Stand {state}"));
    let rows = vm.episodes().rows.clone();
    button.next_episode.as_deref() == Some(format!("e{state}").as_str())
        && button.overview.as_deref() == Some(says.as_str())
        && button.watched == (state > 1)
        && rows.len() == 2
        && rows.iter().all(|r| r.title.ends_with(&says))
}

fn season_name(vm: &SeriesVm<Slow>) -> Option<String> {
    vm.seasons().seasons.first().map(|s| s.name.clone())
}

#[test]
fn an_older_answer_does_not_put_the_series_page_back() {
    let net = Slow::new();
    let (cache, host) = cached();
    let vm = series(&net, host, "late-3");
    let old = net.held(1);
    vm.send(SeriesIntent::Load);
    wait_for("the first questions", || {
        ["/Items/ser", "/NextUp", "ser/Seasons"]
            .iter()
            .all(|p| net.asked(p) > 0)
    });
    net.quick(2);
    vm.send(SeriesIntent::Load);
    wait_for("the second load", || series_stands(&vm, 2));
    old.open();
    arrives();
    assert!(
        series_stands(&vm, 2),
        "{:?} {:?}",
        vm.button(),
        vm.episodes()
    );
    assert_eq!(season_name(&vm).as_deref(), Some("Stand 2"));
    assert_eq!(stored(&cache, "late-3", "ser").as_deref(), Some("Stand 2"));
}

/// A refresh asks for no seasons: the first load brings them although it answers last, and nothing else of it counts.
#[test]
fn the_seasons_of_the_first_load_are_not_lost_when_a_refresh_answers_first() {
    let net = Slow::new();
    let (_, host) = cached();
    let vm = series(&net, host, "late-4");
    let old = net.held(1);
    vm.send(SeriesIntent::Load);
    wait_for("the first questions", || net.asked("ser/Seasons") == 1);
    net.quick(2);
    vm.send(SeriesIntent::Refresh);
    wait_for("the refresh", || {
        vm.button().next_episode.as_deref() == Some("e2")
    });
    old.open();
    wait_for("the seasons", || season_name(&vm).is_some());
    wait_for("the page", || series_stands(&vm, 2));
    arrives();
    assert!(
        series_stands(&vm, 2),
        "{:?} {:?}",
        vm.button(),
        vm.episodes()
    );
    assert_eq!(vm.seasons().selected.as_deref(), Some("se1"));
}

#[test]
fn the_series_page_shows_an_older_answer_until_the_later_one_comes() {
    let net = Slow::new();
    let (_, host) = cached();
    let vm = series(&net, host, "late-5");
    let first = net.held(1);
    vm.send(SeriesIntent::Load);
    wait_for("the first questions", || net.asked("ser/Seasons") == 1);
    let second = net.held(2);
    vm.send(SeriesIntent::Load);
    wait_for("the second questions", || net.asked("ser/Seasons") == 2);
    // What the first load asks next is answered at once, in the state it began with.
    net.quick(1);
    first.open();
    wait_for("the older answer", || series_stands(&vm, 1));
    net.quick(2);
    second.open();
    wait_for("the later answer", || series_stands(&vm, 2));
}

/// "Gesehen" pressed while an older load still runs. The page tells the host once the server has it, the host loads the page
/// again (no message of the server needed), and whichever answers last, the mark stands.
#[test]
fn the_own_mark_on_the_film_page_outlives_an_older_answer() {
    for old_first in [false, true] {
        let net = Slow::new();
        let (_, host) = cached();
        let vm = film(&net, host, &format!("late-6-{old_first}"));
        let old = net.held(1);
        vm.send(DetailIntent::Load);
        wait_for("the first question", || net.asked("/Items/f1") == 1);
        net.quick(2);
        vm.send(DetailIntent::SetWatched { on: true });
        assert!(vm.actions().watched);
        wait_for("the server has it", || {
            vm.take_effects().contains(&DetailEffect::StateChanged)
        });
        if old_first {
            old.open();
            wait_for("the older answer", || {
                vm.hero().overview.as_deref() == Some("Stand 1")
            });
            assert!(vm.actions().watched, "the press came after that load");
        }
        vm.send(DetailIntent::Refresh);
        wait_for("the refresh", || {
            vm.hero().overview.as_deref() == Some("Stand 2")
        });
        old.open();
        arrives();
        assert!(vm.actions().watched, "old first: {old_first}");
    }
}

#[test]
fn the_own_mark_on_the_series_page_outlives_an_older_answer() {
    for old_first in [false, true] {
        let net = Slow::new();
        let (_, host) = cached();
        let vm = series(&net, host, &format!("late-7-{old_first}"));
        let old = net.held(1);
        vm.send(SeriesIntent::Load);
        wait_for("the first questions", || net.asked("ser/Seasons") == 1);
        net.quick(2);
        vm.send(SeriesIntent::SetWatched { on: true });
        assert!(vm.button().watched);
        wait_for("the server has it", || {
            vm.take_effects().contains(&SeriesEffect::StateChanged)
        });
        if old_first {
            old.open();
            wait_for("the older answer", || {
                vm.button().overview.as_deref() == Some("Stand 1")
            });
            assert!(vm.button().watched, "the press came after that load");
        }
        vm.send(SeriesIntent::Refresh);
        wait_for("the refresh", || {
            vm.button().next_episode.as_deref() == Some("e2")
        });
        old.open();
        arrives();
        assert!(vm.button().watched, "old first: {old_first}");
    }
}

/// A title page with its two marks, "Gesehen" and the watchlist.
trait Page {
    fn load_again(&self);
    fn press(&self, watchlist: bool, on: bool);
    fn shows(&self, watchlist: bool) -> bool;
    /// The state of the server the page's title is from.
    fn title_is_from(&self, state: usize) -> bool;
    /// The server took a press since this was last asked.
    fn press_was_taken(&self) -> bool;
    fn says_why(&self) -> bool;
}

impl Page for DetailVm<Slow> {
    fn load_again(&self) {
        self.send(DetailIntent::Load);
    }
    fn press(&self, watchlist: bool, on: bool) {
        self.send(if watchlist {
            DetailIntent::SetWatchlist { on }
        } else {
            DetailIntent::SetWatched { on }
        });
    }
    fn shows(&self, watchlist: bool) -> bool {
        let actions = self.actions();
        if watchlist {
            actions.favorite
        } else {
            actions.watched
        }
    }
    fn title_is_from(&self, state: usize) -> bool {
        self.hero().overview == Some(format!("Stand {state}"))
    }
    fn press_was_taken(&self) -> bool {
        let told = self.take_effects();
        told.contains(&DetailEffect::StateChanged) || told.contains(&DetailEffect::WatchlistChanged)
    }
    fn says_why(&self) -> bool {
        self.actions().toggle_error.is_some()
    }
}

impl Page for SeriesVm<Slow> {
    fn load_again(&self) {
        self.send(SeriesIntent::Load);
    }
    fn press(&self, watchlist: bool, on: bool) {
        self.send(if watchlist {
            SeriesIntent::SetWatchlist { on }
        } else {
            SeriesIntent::SetWatched { on }
        });
    }
    fn shows(&self, watchlist: bool) -> bool {
        let button = self.button();
        if watchlist {
            button.favorite
        } else {
            button.watched
        }
    }
    fn title_is_from(&self, state: usize) -> bool {
        self.button().overview == Some(format!("Stand {state}"))
    }
    fn press_was_taken(&self) -> bool {
        let told = self.take_effects();
        told.contains(&SeriesEffect::StateChanged) || told.contains(&SeriesEffect::WatchlistChanged)
    }
    fn says_why(&self) -> bool {
        self.button().toggle_error.is_some()
    }
}

/// One page in front of its slow server, and the mark that is pressed.
struct Case {
    net: Arc<Slow>,
    page: Box<dyn Page>,
    watchlist: bool,
    cache: ViewCache,
    who: String,
    id: &'static str,
}

impl Case {
    fn press(&self, on: bool) {
        self.page.press(self.watchlist, on);
        assert_eq!(self.shows(), on, "at once, {}", self.who);
    }
    fn shows(&self) -> bool {
        self.page.shows(self.watchlist)
    }
    /// Starts a load; returns once its question for the title is on its way.
    fn load(&self) {
        let end = format!("/Items/{}", self.id);
        let before = self.net.asked(&end);
        self.page.load_again();
        wait_for("the question", || self.net.asked(&end) > before);
    }
    fn title_from(&self, state: usize) {
        wait_for("the title", || self.page.title_is_from(state));
    }
    fn taken(&self) {
        wait_for("the server has it", || self.page.press_was_taken());
    }
    /// The mark in the stored copy of the title.
    fn stored(&self) -> bool {
        let scope = ViewCache::scope(&account(&self.who));
        let data = self.cache.read_title(&scope, self.id).unwrap().user_data;
        let data = data.unwrap_or_default();
        let mark = if self.watchlist {
            data.is_favorite
        } else {
            data.played
        };
        mark.unwrap_or(false)
    }
}

/// Film page and series page, "Gesehen" and the watchlist.
fn on_every_page(name: &str, test: impl Fn(&Case)) {
    for id in ["f1", "ser"] {
        for watchlist in [false, true] {
            let net = Slow::new();
            let (cache, host) = cached();
            let who = format!("{name}-{id}-{watchlist}");
            let page: Box<dyn Page> = if id == "f1" {
                Box::new(film(&net, host, &who))
            } else {
                Box::new(series(&net, host, &who))
            };
            test(&Case {
                net,
                page,
                watchlist,
                cache,
                who,
                id,
            });
        }
    }
}

/// F-548: a slow load runs, "Merken" is pressed, the server takes it, and then the old answer comes in: the page said "Merken"
/// again and stayed that way.
#[test]
fn a_press_outlives_the_answer_of_an_older_load() {
    on_every_page("press-1", |c| {
        let old = c.net.held(1);
        c.load();
        c.press(true);
        c.taken();
        old.open();
        c.title_from(1);
        assert!(c.shows(), "{}", c.who);
        assert!(c.stored(), "the stored copy as well, {}", c.who);
        c.net.quick(2);
        c.load();
        c.title_from(2);
        assert!(c.shows(), "{}", c.who);
    });
}

#[test]
fn a_press_outlives_an_older_answer_that_comes_while_the_server_is_asked() {
    on_every_page("press-2", |c| {
        let old = c.net.held(1);
        c.load();
        let answer = c.net.held_press();
        c.press(true);
        old.open();
        c.title_from(1);
        assert!(c.shows(), "{}", c.who);
        answer.open();
        c.taken();
        assert!(c.shows(), "{}", c.who);
    });
}

/// That load may still have read the old mark.
#[test]
fn a_load_that_begins_before_the_server_took_the_press_is_old_too() {
    on_every_page("press-3", |c| {
        let answer = c.net.held_press();
        c.press(true);
        let old = c.net.held(1);
        c.load();
        answer.open();
        c.taken();
        old.open();
        c.title_from(1);
        assert!(c.shows(), "{}", c.who);
    });
}

/// Somebody took it back on another device: the next load says so and is believed.
#[test]
fn a_load_after_the_press_is_believed_again() {
    on_every_page("press-4", |c| {
        c.press(true);
        c.taken();
        c.net.quick(1);
        c.load();
        c.title_from(1);
        assert!(!c.shows(), "{}", c.who);
        assert!(!c.stored(), "{}", c.who);
    });
}

/// The page goes back to what the server has, also when a load brought that while the press was asked.
#[test]
fn a_refused_press_goes_back_to_what_the_server_said() {
    for state in [1, 2] {
        on_every_page(&format!("press-5-{state}"), |c| {
            c.net.refuses_presses();
            let old = c.net.held(state);
            c.load();
            let answer = c.net.held_press();
            c.press(true);
            old.open();
            c.title_from(state);
            assert!(c.shows(), "{}", c.who);
            answer.open();
            wait_for("the reason", || c.page.says_why());
            assert_eq!(c.shows(), state == 2, "{}", c.who);
        });
    }
}

#[test]
fn the_second_of_two_quick_presses_stands() {
    on_every_page("press-6", |c| {
        let old = c.net.held(2);
        c.load();
        let first = c.net.held_press();
        c.press(true);
        wait_for("the first press", || c.net.presses() == 1);
        let second = c.net.held_press();
        c.press(false);
        wait_for("the second press", || c.net.presses() == 2);
        first.open();
        c.taken();
        assert!(!c.shows(), "{}", c.who);
        old.open();
        c.title_from(2);
        assert!(!c.shows(), "{}", c.who);
        second.open();
        c.taken();
        assert!(!c.shows(), "{}", c.who);
    });
}

/// Off, on, off again, and the server takes neither press: it never was on.
#[test]
fn two_refused_presses_end_where_the_server_is() {
    on_every_page("press-7", |c| {
        c.net.refuses_presses();
        c.load();
        c.title_from(1);
        let first = c.net.held_press();
        c.press(true);
        wait_for("the first press", || c.net.presses() == 1);
        let second = c.net.held_press();
        c.press(false);
        wait_for("the second press", || c.net.presses() == 2);
        first.open();
        wait_for("the first reason", || c.page.says_why());
        assert!(!c.shows(), "{}", c.who);
        second.open();
        arrives();
        assert!(!c.shows(), "{}", c.who);
    });
}

/// A load that fails says nothing about the marks.
#[test]
fn a_failed_load_after_the_press_leaves_it_alone() {
    on_every_page("press-8", |c| {
        c.load();
        c.title_from(1);
        c.press(true);
        c.taken();
        c.net.net.offline.store(true, Ordering::SeqCst);
        c.load();
        arrives();
        assert!(c.shows(), "{}", c.who);
    });
}
