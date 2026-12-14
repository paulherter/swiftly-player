//! g-cov-2: a "Merken" / "Gesehen" change the server refuses on a film or episode page must say why, in the line the
//! page shows on every shell.
//!
//! The desktop title page draws `ActionsPart.message` and nothing else (`detail_screen.rs`: `message: a.message`); it
//! never reads `toggle_error`. The series page already puts the reason into its message
//! (`series_paths.rs`: `button().message == button().toggle_error`); the film page does not, so on Linux and Windows
//! the button jumps back without a word.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host, wait_for};
use swiftly_model::Item;
use swiftly_vm::{DetailIntent, DetailVm};

fn entry() -> Item {
    serde_json::from_value(serde_json::json!({
        "Id": "f1", "Name": "Film", "Type": "Movie", "ProductionYear": 2019,
        "UserData": {"Played": false, "IsFavorite": false}
    }))
    .unwrap()
}

/// A server that refuses every watchlist and watched change and answers everything else.
fn refusing() -> Arc<Script> {
    Script::new(|r| {
        let p = r.url.path();
        if p.contains("UserFavoriteItems") || p.contains("UserPlayedItems") {
            return None;
        }
        Some("{}".into())
    })
}

fn vm(net: &Arc<Script>) -> DetailVm<Script> {
    DetailVm::new(net.clone(), host(), entry(), Some(account("TOKEN-A"))).unwrap()
}

#[test]
fn a_refused_watchlist_change_says_why_in_the_line_the_page_shows() {
    let net = refusing();
    let vm = vm(&net);
    vm.send(DetailIntent::SetWatchlist { on: true });
    wait_for("revert", || vm.actions().toggle_error.is_some());
    let a = vm.actions();
    assert!(!a.favorite, "put back");
    assert_eq!(
        a.message, a.toggle_error,
        "the title page shows `message`; after a refused \"Merken\" it must carry the reason"
    );
}

#[test]
fn a_refused_watched_change_says_why_in_the_line_the_page_shows() {
    let net = refusing();
    let vm = vm(&net);
    vm.send(DetailIntent::SetWatched { on: true });
    wait_for("revert", || vm.actions().toggle_error.is_some());
    let a = vm.actions();
    assert!(!a.watched, "put back");
    assert_eq!(
        a.message, a.toggle_error,
        "the title page shows `message`; after a refused \"Gesehen\" it must carry the reason"
    );
}
