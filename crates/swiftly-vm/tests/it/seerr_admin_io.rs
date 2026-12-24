//! The admin screen of Seerr over a fake server: the rights of the account arrive after the screen was first read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use futures_executor::block_on;
use swiftly_net::{Method, MockTransport};
use swiftly_seerr::{NoCookies, SeerrAccess, SeerrClient};
use swiftly_vm::{AdminTab, RequestPill, SeerrAdminScreen, SeerrHub, Shared};

/// Seerr's permission bit for an administrator: every right.
const ADMIN: i64 = 2;
/// Only the right to ask for things.
const REQUEST: i64 = 32;

fn world(perms: i64) -> Arc<MockTransport> {
    Arc::new(
        MockTransport::new()
            .route(
                "auth/me",
                200,
                &format!(r#"{{"id":2,"displayName":"demo","permissions":{perms}}}"#),
            )
            .route("settings/public", 200, "{}")
            .route("request/count", 200, r#"{"pending":1,"total":2}"#)
            .route("issue/count", 200, r#"{"open":0,"closed":0,"total":0}"#)
            .route(
                "request",
                200,
                r#"{"pageInfo":{"pages":1,"pageSize":50,"results":2,"page":1},"results":[
                {"id":50,"status":1,"mediaType":"movie","is4k":false,"requestedBy":{"id":5,"displayName":"Lena"},
                 "media":{"id":20,"tmdbId":2002,"mediaType":"movie","status":2}},
                {"id":51,"status":4,"mediaType":"movie","is4k":false,"requestedBy":{"id":5,"displayName":"Lena"},
                 "media":{"id":21,"tmdbId":2001,"mediaType":"movie","status":1}}]}"#,
            )
            .route("movie/2002", 200, r#"{"id":2002,"title":"Nordlicht","releaseDate":"2024-03-01"}"#)
            .route("movie/2001", 200, r#"{"id":2001,"title":"Nordstern","releaseDate":"2024-01-01"}"#)
            .route_method(Method::Post, "request/50/approve", 200, r#"{"id":50,"status":2}"#)
            .route_method(Method::Post, "request/50/decline", 200, r#"{"id":50,"status":3}"#),
    )
}

fn screen(world: &Arc<MockTransport>) -> Arc<SeerrAdminScreen<Shared<MockTransport>, NoCookies>> {
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        Shared(Arc::clone(world)),
    );
    SeerrAdminScreen::new(SeerrHub::new(Some(client), "de".into()))
}

fn posts(world: &MockTransport, tail: &str) -> usize {
    world
        .requests()
        .iter()
        .filter(|r| r.method == Method::Post && r.url.path().ends_with(tail))
        .count()
}

/// The cause found on the desktop: the screen made its request list on the first read, before the hub had loaded the
/// account's rights, so no row offered a verb. Whatever the screen is asked first, the rights of the account win.
#[test]
fn verbs_appear_when_the_rights_arrive_after_the_first_read() {
    let world = world(ADMIN);
    let admin = screen(&world);

    // The first frame draws before anything loaded: the rights are unknown, nothing is offered, the queue is not a tab.
    assert!(admin.requests().rows.is_empty());
    assert!(admin.tabs().is_empty());

    let info = block_on(admin.load_requests());
    let waiting = info
        .rows
        .iter()
        .find(|r| r.id == 50)
        .expect("the waiting request");
    assert!(
        waiting.can_approve && waiting.can_decline,
        "a manager gets Freigeben and Ablehnen"
    );
    let failed = info
        .rows
        .iter()
        .find(|r| r.id == 51)
        .expect("the failed request");
    assert!(
        failed.can_retry,
        "a manager gets Nochmal on a failed request"
    );
    assert_eq!(admin.first_tab(), Some(AdminTab::Requests));
}

#[test]
fn verbs_appear_when_a_pill_was_picked_before_the_rights_arrived() {
    let world = world(ADMIN);
    let admin = screen(&world);

    // A host that picks a pill first creates the list too: the load hands the rights in afterwards.
    let _ = admin.select_pill(RequestPill::All);
    let info = block_on(admin.load_requests());
    let waiting = info
        .rows
        .iter()
        .find(|r| r.id == 50)
        .expect("the waiting request");
    assert!(waiting.can_approve && waiting.can_decline);
}

#[test]
fn an_account_without_the_right_is_offered_no_verb() {
    let world = world(REQUEST);
    let admin = screen(&world);
    let _ = admin.requests();
    let info = block_on(admin.load_requests());
    assert!(
        info.rows
            .iter()
            .all(|r| !r.can_approve && !r.can_decline && !r.can_retry)
    );
    assert!(
        admin.tabs().is_empty(),
        "no admin tab without a right to manage"
    );
}

#[test]
fn approve_and_decline_send_their_calls() {
    let world = world(ADMIN);
    let admin = screen(&world);
    let _ = admin.requests();
    block_on(admin.load_requests());

    block_on(admin.approve(50));
    assert_eq!(posts(&world, "request/50/approve"), 1);
    block_on(admin.decline(50));
    assert_eq!(posts(&world, "request/50/decline"), 1);
}

/// An in-memory stash, the shape the core's cache gives the hosts.
#[derive(Default)]
struct Memory(std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>);

impl swiftly_seerr::BodyStash for Memory {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn put(&self, key: &str, body: &[u8]) {
        self.0.lock().unwrap().insert(key.to_owned(), body.to_vec());
    }
}

fn stashed(
    world: &Arc<MockTransport>,
    stash: &Arc<Memory>,
) -> Arc<SeerrAdminScreen<Shared<MockTransport>, NoCookies>> {
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        Shared(Arc::clone(world)),
    )
    .with_stash(Arc::clone(stash) as Arc<dyn swiftly_seerr::BodyStash>);
    SeerrAdminScreen::new(SeerrHub::new(Some(client), "de".into()))
}

/// The desktop's second start: the admin page paints the last answers without one call, and the live read after it
/// still reads the account (the painted state never stands in for the live session).
#[test]
fn the_admin_page_paints_from_the_stash_and_the_live_read_still_asks_seerr() {
    let stash = Arc::new(Memory::default());
    // First start: nothing stored, nothing painted, nothing touched.
    let first_world = world(ADMIN);
    let first = stashed(&first_world, &stash);
    assert!(!block_on(first.restore_all()));
    assert!(
        first.tabs().is_empty(),
        "a miss leaves the screen untouched"
    );
    block_on(first.load_all());

    // Second start: a new screen over a Seerr that is asked nothing.
    let second_world = world(ADMIN);
    let second = stashed(&second_world, &stash);
    assert!(block_on(second.restore_all()));
    assert_eq!(second_world.requests().len(), 0, "the paint went to Seerr");
    assert_eq!(second.first_tab(), Some(AdminTab::Requests));
    assert_eq!(second.requests().rows.len(), 2);

    block_on(second.load_all());
    let asked_me = second_world
        .requests()
        .iter()
        .filter(|r| r.url.path().ends_with("auth/me"))
        .count();
    assert_eq!(asked_me, 1, "the live read asks for the account once");
    // A screen that already read is not painted over.
    assert!(!block_on(second.restore_all()));
}

/// How many stored request lists there are and how many of them still name the request `id`.
fn lists_with(stash: &Memory, id: i64) -> (usize, usize) {
    let stored = stash.0.lock().unwrap();
    let lists: Vec<serde_json::Value> = stored
        .iter()
        .filter(|(key, _)| key.starts_with("request?"))
        .map(|(_, body)| serde_json::from_slice(body).unwrap())
        .collect();
    let named = lists
        .iter()
        .filter(|l| {
            l["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == id)
        })
        .count();
    (lists.len(), named)
}

/// A world whose Seerr answers "Zurückziehen" with `status`, and a stash with the queue, "Meine Anfragen" and the home block.
fn all_lists_stored(status: u16) -> (Arc<MockTransport>, Arc<Memory>) {
    let world = Arc::new(
        Arc::try_unwrap(world(ADMIN))
            .unwrap_or_else(|_| panic!("the world is shared"))
            .route_method(Method::Delete, "request/50", status, "{}"),
    );
    let stash = Arc::new(Memory::default());
    block_on(stashed(&world, &stash).load_all());
    let mine = my_list(&world, &stash);
    block_on(mine.load());
    block_on(mine.rows(swiftly_vm::HOME_REQUESTS_TAKE)).unwrap();
    assert_eq!(lists_with(&stash, 50), (3, 3));
    (world, stash)
}

fn my_list(
    world: &Arc<MockTransport>,
    stash: &Arc<Memory>,
) -> swiftly_vm::MyRequests<Shared<MockTransport>, NoCookies> {
    let client = SeerrClient::new(
        SeerrAccess::new("https://seerr.test", "connect.sid=x", &[]),
        Shared(Arc::clone(world)),
    )
    .with_stash(Arc::clone(stash) as Arc<dyn swiftly_seerr::BodyStash>);
    swiftly_vm::MyRequests::new(SeerrHub::new(Some(client), "de".into()))
}

/// F-441: a request withdrawn on the admin page was back after a new start, painted from the stored answers.
#[test]
fn a_withdrawn_request_leaves_every_stored_list() {
    let (world, stash) = all_lists_stored(204);
    // At once after a new start: the page is only painted, the account is not read yet.
    let admin = stashed(&world, &stash);
    block_on(admin.withdraw(50));
    assert_eq!(lists_with(&stash, 50), (3, 0));
    assert_eq!(lists_with(&stash, 51), (3, 3), "the others stay");
    let next = stashed(&world, &stash);
    assert!(block_on(next.restore_all()));
    let shown: Vec<i64> = next.requests().rows.iter().map(|r| r.id).collect();
    assert_eq!(shown, [51]);

    // Withdrawn in "Meine Anfragen", it leaves the queue's stored list too.
    let (world, stash) = all_lists_stored(204);
    let mine = my_list(&world, &stash);
    block_on(mine.load());
    block_on(mine.withdraw(50));
    assert_eq!(lists_with(&stash, 50), (3, 0));
}

/// Seerr refuses: nothing is taken out. The other verbs leave the request in the lists as well.
#[test]
fn a_refused_withdrawal_keeps_the_stored_lists() {
    let (world, stash) = all_lists_stored(500);
    let admin = stashed(&world, &stash);
    block_on(admin.load_all());
    block_on(admin.withdraw(50));
    assert_eq!(lists_with(&stash, 50), (3, 3));
    block_on(admin.approve(50));
    assert_eq!(lists_with(&stash, 50), (3, 3));
}

/// The request a card reads: waiting (`status` 1) or approved, asked by account `by`. The signed-in account is 2.
fn card_world(perms: i64, status: i64, by: i64) -> Arc<MockTransport> {
    Arc::new(
        MockTransport::new()
            .route(
                "auth/me",
                200,
                &format!(r#"{{"id":2,"displayName":"demo","permissions":{perms}}}"#),
            )
            .route("settings/public", 200, "{}")
            .route("request/count", 200, r#"{"pending":1,"total":1}"#)
            .route(
                "request",
                200,
                r#"{"pageInfo":{"pages":1,"pageSize":50,"results":0,"page":1},"results":[]}"#,
            )
            .route(
                "request/60",
                200,
                &format!(
                    r#"{{"id":60,"status":{status},"mediaType":"movie","is4k":false,
                    "requestedBy":{{"id":{by},"displayName":"x"}},
                    "media":{{"id":20,"tmdbId":2002,"mediaType":"movie","status":2}}}}"#
                ),
            )
            .route(
                "movie/2002",
                200,
                r#"{"id":2002,"title":"Nordlicht","releaseDate":"2024-03-01"}"#,
            ),
    )
}

/// The list offered "Zurückziehen" on an own waiting request, the opened card did not.
#[test]
fn the_card_of_an_own_waiting_request_can_withdraw_it() {
    let card = |perms, status, by| {
        let world = card_world(perms, status, by);
        let admin = screen(&world);
        block_on(admin.load_requests());
        block_on(admin.request_detail(60)).expect("the card").row
    };
    let own = card(ADMIN, 1, 2);
    assert!(own.can_withdraw, "a manager's own waiting request");
    assert!(
        own.can_approve && own.can_decline,
        "the manager's verbs stay"
    );
    assert!(card(REQUEST, 1, 2).can_withdraw, "a plain account's own");
    assert!(
        !card(ADMIN, 1, 5).can_withdraw,
        "someone else's is declined"
    );
    assert!(
        !card(ADMIN, 2, 2).can_withdraw,
        "an approved one waits no more"
    );
}
