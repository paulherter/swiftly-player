//! A stored Plex address on http: every client of the account waits for one search, and until it has ended no picture address
//! and no request takes the token there. At home the address itself is asked who it is, plex.tv is not needed.
//!
//! Green: `cargo test -p swiftly-vm --test it plex_route`. Red, each undone afterwards:
//! * `a_stored_start_page_shows_no_picture_from_the_old_address`:
//!   `perl -0pi -e 's/client\.with_shared_route\(/return client;\n    #[allow(unreachable_code)]\n    client.with_shared_route(/' crates/swiftly-vm/src/plex.rs`
//! * `the_clients_of_an_account_share_one_search`:
//!   `perl -pi -e 's/let shared = route_of\(account, &machine\);/let shared = SharedRoute::default();/' crates/swiftly-vm/src/plex.rs`
//! * `a_server_plex_tv_lists_on_https_never_gets_the_token_over_public_http`:
//!   `perl -pi -e 's/s\.https = https;/let _ = https;/' crates/swiftly-plex/src/shared_route.rs`
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::script::{Script, host, wait_for};
use futures_executor::block_on;
use futures_util::future::join;
use swiftly_cache::Scope;
use swiftly_jellyfin::ServerKind;
use swiftly_livetv::LiveTvProvider;
use swiftly_vm::livetv_source::{LiveCommon, LiveSource};
use swiftly_vm::{
    AccountRef, HomeIntent, HomePrefs, HomeVm, ServerClient, Status, image_addresses_for,
    make_client, plex_client_for, settled_picture,
};

const SECTIONS: &str = include_str!("../../../swiftly-plex/tests/fixtures/sections.json");
const IDENTITY: &str = include_str!("../../../swiftly-plex/tests/fixtures/identity.json");
const RESOURCES: &str = include_str!("../../../swiftly-plex/tests/fixtures/resources.json");
const FOUND: &str = "https://84-1-2-3.abc.plex.direct:32400/";

/// Every test has its own address: what an account's search ended with is kept for the whole process.
fn account(host: &str, is_local: Option<bool>) -> AccountRef {
    AccountRef {
        base_url: format!("http://{host}:32400"),
        user_id: "u1".into(),
        token: "OLDTOKEN".into(),
        server_kind: ServerKind::Plex,
        device_id: "dev-1".into(),
        plex_machine_id: Some("MACHINE1".into()),
        plex_account_token: Some("ACCOUNT".into()),
        plex_is_local: is_local,
    }
}

/// A Plex server at every address outside the home network, and plex.tv, which answers only when `listed`.
fn net(listed: bool) -> Arc<Script> {
    Script::new(move |r| {
        let (at, path) = (r.url.host_str().unwrap_or(""), r.url.path());
        if at == "clients.plex.tv" {
            return listed.then(|| RESOURCES.into());
        }
        if at.starts_with("192.168.1.") || at.starts_with("192-") || at.starts_with("10") {
            return None;
        }
        Some(match path {
            "/identity" => IDENTITY.into(),
            "/library/sections" => SECTIONS.into(),
            "/hubs/continueWatching/items" | "/library/onDeck" => {
                let title = |n: u32| {
                    format!(
                        r#"{{"ratingKey":"{n}","type":"movie","title":"Film {n}","thumb":"/library/metadata/{n}/thumb/1"}}"#
                    )
                };
                format!(
                    r#"{{"MediaContainer":{{"Metadata":[{},{},{}]}}}}"#,
                    title(10),
                    title(11),
                    title(12)
                )
            }
            _ => "{}".into(),
        })
    })
}

fn asked(net: &Script, host: &str) -> usize {
    net.count(&format!("//{host}"))
}

/// Under which names the picture caches keep them.
fn names(pictures: &[String]) -> Vec<String> {
    let name = |p: &String| swiftly_images::image_key(&p.parse().unwrap());
    pictures.iter().map(name).collect()
}

fn pictures(vm: &HomeVm<Script>) -> Vec<String> {
    let rails = vm.rails();
    let tiles = rails.rails.iter().flat_map(|r| r.tiles.iter());
    tiles
        .filter_map(|t| t.image.as_ref().map(|i| i.address.clone()))
        .collect()
}

#[test]
fn a_stored_start_page_shows_no_picture_from_the_old_address() {
    let host = host();
    let open = |net: &Arc<Script>, is_local: bool| {
        let account = account("start.example.test", Some(is_local));
        let vm = HomeVm::new(
            net.clone(),
            host.clone(),
            HomePrefs::default(),
            Some(account),
        )
        .unwrap();
        vm.send(HomeIntent::Load);
        vm
    };
    let ready = |vm: &HomeVm<Script>| {
        let s = vm.status();
        s.status == Status::Ready && !s.preview && !s.refreshing
    };
    // At home once: http as ever, once the address has proven itself, and the page is kept for the next start.
    let first = net(true);
    let vm = open(&first, true);
    wait_for("the first visit", || ready(&vm));
    let at_home = pictures(&vm);
    // On http no address carries the token, also after the proof: it may be fetched later, in another network.
    assert!(!at_home.is_empty() && at_home.iter().all(|p| p.contains("held-")));
    assert!(at_home.iter().all(|p| !p.contains("OLDTOKEN")));
    let kept = names(&at_home);
    assert_eq!(asked(&first, "clients.plex.tv"), 0);

    // Away from home, plex.tv has not answered yet: the page stands, with every picture the device holds, and no token.
    let away = net(true);
    away.gate.close();
    let vm = open(&away, false);
    wait_for("the kept page", || vm.status().preview);
    assert!(vm.rails().rails.iter().any(|r| !r.tiles.is_empty()));
    let waiting = pictures(&vm);
    assert!(!waiting.is_empty());
    assert!(
        names(&waiting).iter().all(|n| kept.contains(n)),
        "the picture caches find the same pictures"
    );
    assert!(
        waiting.iter().all(|p| !p.contains("OLDTOKEN")),
        "{waiting:?}"
    );

    away.gate.open();
    wait_for("the second visit", || ready(&vm));
    let shown = pictures(&vm);
    assert!(!shown.is_empty());
    assert!(
        shown
            .iter()
            .all(|p| p.starts_with(FOUND) && p.contains("SERVERTOKEN")),
        "{shown:?}"
    );
    // A picture that is not on the device: its fetch gets the address that was found.
    let real = block_on(settled_picture(&waiting[0].parse().unwrap())).expect("settled");
    assert!(shown.contains(&real.to_string()), "{real}");
    assert_eq!(asked(&away, "start.example.test"), 0);
}

/// Server off: the addresses still name the pictures on the device, and a fetch ends without a question that carries a token.
#[test]
fn a_server_that_is_off_leaves_the_pictures_of_the_device() {
    let (net, host) = (net(true), host());
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let account = account("off.example.test", Some(true));
    let addresses = image_addresses_for(&net, &host, &account).unwrap();
    let picture = |a: swiftly_images::ImageAddress| {
        let mark = Some("/library/metadata/1/thumb/1700000000");
        let size = swiftly_images::ImageMetric::AtMostHigh(300);
        a.construct("1", swiftly_images::ImageKind::Poster, mark, size)
            .unwrap()
    };
    let held = picture(addresses.now());
    let mut stored = addresses.now();
    stored.token = Some("OLDTOKEN".into());
    assert_eq!(
        swiftly_images::image_key(&held),
        swiftly_images::image_key(&picture(stored))
    );
    assert!(
        net.seen.lock().unwrap().is_empty(),
        "an address asks nothing"
    );
    assert_eq!(block_on(settled_picture(&held)), None);
    let seen = net.seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.url.path() != "/photo/:/transcode"));
    assert!(
        seen.iter()
            .filter(|r| r.url.host_str() == Some("off.example.test"))
            .all(|r| r.header("X-Plex-Token").is_none())
    );
}

/// A picture address built at home, fetched after a change of network: the token goes in at the fetch, and only when the
/// server has just proven itself.
///
/// Red: `perl -pi -e 's/ if held \|\| r\.base\.scheme\(\) == "http" =>/ if held =>/' crates/swiftly-plex/src/client.rs`
#[test]
fn an_address_from_home_opens_nothing_in_another_network() {
    let (net, clock) = (net(true), common::Manual::at(1000.0));
    let host = swiftly_vm::Host {
        clock: clock.clone(),
        ..host()
    };
    let account = account("moved.example.test", Some(true));
    let client = make_client(&net, &host, &account).unwrap();
    assert!(block_on(views(&client)));
    let ServerClient::Plex(plex) = &client else {
        panic!("a Plex account")
    };
    let picture = plex
        .image_url_path("/library/metadata/1/thumb/1700000000", Some(300), None)
        .unwrap();
    assert!(!picture.as_str().contains("OLDTOKEN"));
    let real = block_on(settled_picture(&picture)).expect("at home");
    assert!(real.as_str().contains("OLDTOKEN"));

    // The proof has run out, and nobody at this address is the server any more.
    clock.set(4600.0);
    net.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    let before = net.seen.lock().unwrap().len();
    assert_eq!(block_on(settled_picture(&picture)), None);
    let seen = net.seen.lock().unwrap();
    assert!(seen.len() > before, "the address was asked who it is");
    assert!(
        seen[before..]
            .iter()
            .filter(|r| r.url.host_str() == Some("moved.example.test"))
            .all(|r| r.header("X-Plex-Token").is_none() && !r.url.as_str().contains("OLDTOKEN"))
    );
}

#[test]
fn the_clients_of_an_account_share_one_search() {
    let (net, host) = (net(true), host());
    let account = account("shared.example.test", None);
    let pictures = image_addresses_for(&net, &host, &account).unwrap();
    assert!(waits(&pictures.now()));

    let make = || make_client(&net, &host, &account).unwrap();
    let (a, b) = (make(), make());
    assert!(waits(&a.image_addresses().unwrap()));
    let both = block_on(join(views(&a), views(&b)));
    assert_eq!(both, (true, true));
    // One made before, and one made later, know the address without asking.
    let ready = pictures.now();
    assert_eq!(
        (ready.base.as_str(), ready.token.as_deref()),
        (FOUND, Some("SERVERTOKEN"))
    );
    assert_eq!(make().base_url(), FOUND);
    assert_eq!(asked(&net, "clients.plex.tv"), 1);
    assert_eq!(asked(&net, "shared.example.test"), 0);
}

#[test]
fn without_plex_tv_it_stays_on_the_stored_address() {
    let (net, host) = (net(false), host());
    let account = account("alone.example.test", None);
    let client = make_client(&net, &host, &account).unwrap();
    assert!(block_on(views(&client)));
    let ServerClient::Plex(plex) = &client else {
        panic!("a Plex account")
    };
    let (base, token) = plex.ready_route().expect("decided");
    assert_eq!(base.as_str(), "http://alone.example.test:32400/");
    assert_eq!(token, "OLDTOKEN");
    assert!(waits(&client.image_addresses().unwrap()));
}

#[test]
fn at_home_the_address_proves_itself_and_plex_tv_is_not_asked() {
    // Known from the account, or, where an app does not say, from the address itself.
    for (at, is_local) in [("home.example.test", Some(true)), ("192.168.7.9", None)] {
        let (net, host) = (net(true), host());
        let account = account(at, is_local);
        let pictures = image_addresses_for(&net, &host, &account).unwrap();
        assert!(waits(&pictures.now()));
        assert!(block_on(views(
            &make_client(&net, &host, &account).unwrap()
        )));
        let ready = pictures.now();
        assert_eq!(ready.base.host_str(), Some(at));
        assert!(waits(&ready));
        let picture = |token: &str| {
            format!(
                "{}photo/:/transcode?url=%2Fa&X-Plex-Token={token}",
                ready.base
            )
        };
        let held = picture(ready.token.as_deref().unwrap());
        assert_eq!(
            block_on(settled_picture(&held.parse().unwrap())).map(String::from),
            Some(picture("OLDTOKEN"))
        );
        assert_eq!(asked(&net, "clients.plex.tv"), 0);
        let seen = net.seen.lock().unwrap();
        assert_eq!(seen[0].url.path(), "/identity");
        assert_eq!(seen[0].header("X-Plex-Token"), None);
        assert_eq!(seen.len(), 2);
    }
}

/// A server at `host` that answers on http always and on https only while `secure`, and plex.tv, which lists `addresses`
/// (`local` or not) while `tv`.
struct Switches {
    secure: AtomicBool,
    tv: AtomicBool,
}

fn listed(at: &'static str, addresses: &[(&str, bool)]) -> (Arc<Script>, Arc<Switches>) {
    let list: Vec<_> = addresses
        .iter()
        .map(|(uri, local)| serde_json::json!({"uri": uri, "local": local, "relay": false}))
        .collect();
    let list =
        serde_json::json!([{"clientIdentifier": "MACHINE1", "name": "Home", "provides": "server",
        "accessToken": "SERVERTOKEN", "connections": list}])
        .to_string();
    let on = Arc::new(Switches {
        secure: AtomicBool::new(false),
        tv: AtomicBool::new(true),
    });
    let (server, switches) = (net(true), Arc::clone(&on));
    let net = Script::new(move |r| {
        if r.url.host_str() == Some("clients.plex.tv") {
            return switches.tv.load(Ordering::SeqCst).then(|| list.clone());
        }
        assert_eq!(r.url.host_str(), Some(at));
        let answers = r.url.scheme() == "http" || switches.secure.load(Ordering::SeqCst);
        answers.then(|| server.answer(r)).flatten()
    });
    (net, on)
}

/// The requests that carried a token over http.
fn open_tokens(net: &Script) -> Vec<String> {
    let seen = net.seen.lock().unwrap();
    seen.iter()
        .filter(|r| r.url.scheme() == "http")
        .filter(|r| r.header("X-Plex-Token").is_some() || r.url.as_str().contains("TOKEN"))
        .map(|r| r.url.path().to_owned())
        .collect()
}

/// plex.tv lists the server on https, which does not answer just now, while the stored public address on http does: the start
/// page, a request, a picture and Live TV all fail, and nothing with a token goes out over http; also when plex.tv is gone
/// by the next search. Once https answers again they go there.
#[test]
fn a_server_plex_tv_lists_on_https_never_gets_the_token_over_public_http() {
    let at = "secure.example.test";
    let (net, on) = listed(
        at,
        &[
            ("https://secure.example.test:32400", false),
            ("http://secure.example.test:32400", false),
        ],
    );
    let (host, account) = (host(), account(at, Some(false)));
    let client = make_client(&net, &host, &account).unwrap();
    let ServerClient::Plex(plex) = &client else {
        panic!("a Plex account")
    };
    let picture = plex
        .image_url_path("/library/metadata/1/thumb/1", Some(300), None)
        .unwrap();
    let live = LiveSource::plex(
        plex_client_for(&net, &host, &account).unwrap().unwrap(),
        LiveCommon::new(host.clock.clone(), None, Scope::new(at, "u1")),
    );

    for tv in [true, false] {
        on.tv.store(tv, Ordering::SeqCst);
        let prefs = HomePrefs::default();
        let home = HomeVm::new(net.clone(), host.clone(), prefs, Some(account.clone())).unwrap();
        home.send(HomeIntent::Load);
        wait_for("the start page", || {
            matches!(home.status().status, Status::Ready | Status::Offline)
        });
        assert_eq!(open_tokens(&net), Vec::<String>::new(), "start page");
        assert_eq!(home.status().status, Status::Offline);
        assert!(!block_on(views(&client)));
        assert_eq!(block_on(settled_picture(&picture)), None);
        assert!(block_on(live.availability()).is_err());
        assert_eq!(plex.ready_route(), None);
        assert_eq!(open_tokens(&net), Vec::<String>::new());
    }

    on.tv.store(true, Ordering::SeqCst);
    on.secure.store(true, Ordering::SeqCst);
    assert!(block_on(views(&client)));
    let (base, token) = plex.ready_route().expect("found");
    assert_eq!((base.scheme(), token.as_str()), ("https", "SERVERTOKEN"));
    assert!(block_on(settled_picture(&picture)).is_some_and(|p| p.scheme() == "https"));
    assert_eq!(open_tokens(&net), Vec::<String>::new());
}

/// The rule goes no further: at home http stays, and so does a server plex.tv lists without any https.
#[test]
fn http_stays_at_home_and_for_a_server_without_https() {
    for (at, addresses) in [
        (
            "lan.example.test",
            &[
                ("https://lan.example.test:32400", false),
                ("http://lan.example.test:32400", true),
            ][..],
        ),
        (
            "plain.example.test",
            &[("http://plain.example.test:32400", false)][..],
        ),
    ] {
        let (net, _) = listed(at, addresses);
        let client = make_client(&net, &host(), &account(at, Some(false))).unwrap();
        assert!(block_on(views(&client)), "{at}");
        assert!(!open_tokens(&net).is_empty(), "{at}");
    }
}

fn waits(addresses: &swiftly_images::ImageAddress) -> bool {
    let token = addresses.token.as_deref();
    token.is_some_and(|t| t.starts_with(swiftly_jellyfin::HELD_TOKEN))
}

async fn views(client: &ServerClient<Script>) -> bool {
    match client {
        ServerClient::Plex(c) => c.views().await.is_ok(),
        ServerClient::Jellyfin(_) => false,
    }
}
