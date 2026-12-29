//! A Swiftly Engine took the place of a Jellyfin at the same address and brought its library along. It knows the old ids of the
//! titles, but answers with its own: every download read "no longer on the server", and what was watched never came back.

#![allow(clippy::expect_used)]

use std::sync::Mutex;

use futures_executor::block_on;
use swiftly_jellyfin::ItemsQuery;
use swiftly_model::{Item, UserItemData};
use swiftly_vm::{FollowFetch, follow_fetch};

fn title(id: &str) -> Item {
    Item {
        id: id.into(),
        user_data: Some(UserItemData {
            played: Some(true),
            ..UserItemData::default()
        }),
        ..Item::default()
    }
}

/// The titles a server answers `asked` with, and the questions it got.
fn ask(asked: &[&str], known: fn(&str) -> Option<&str>) -> (FollowFetch, usize) {
    let questions = Mutex::new(0);
    let ids: Vec<String> = asked.iter().map(|id| (*id).to_owned()).collect();
    let found = block_on(follow_fetch(&ids, |q: ItemsQuery| {
        *questions.lock().expect("count") += 1;
        let mut answer: Vec<Item> = Vec::new();
        for id in &q.ids {
            if let Some(new) = known(id)
                && !answer.iter().any(|t| t.id == new)
            {
                answer.push(title(new));
            }
        }
        async move { Some(answer) }
    }))
    .expect("an answer");
    (found, questions.into_inner().expect("count"))
}

/// Red: `perl -pi -e 's/if renamed \{/if false {/' crates/swiftly-vm/src/legacy_downloads_server.rs`
#[test]
fn a_title_with_a_new_id_is_still_on_the_server() {
    // Two old ids that are one title now, one title the Engine kept, one that is gone.
    let (mut found, _) = ask(&["old-a", "old-b", "same", "gone"], |id| match id {
        "old-a" | "old-b" => Some("new"),
        "same" => Some("same"),
        _ => None,
    });
    found.available.sort();
    assert_eq!(found.available, ["old-a", "old-b", "same"]);
    assert!(["old-a", "old-b", "same"].iter().all(|id| {
        found
            .states
            .iter()
            .any(|(of, s)| of == id && s.played == Some(true))
    }));
}

/// A title deleted from a Jellyfin costs no question of its own.
/// Red: `perl -pi -e 's/if renamed \{/if true {/' crates/swiftly-vm/src/legacy_downloads_server.rs`
#[test]
fn a_deleted_title_is_gone_without_a_second_question() {
    let (found, questions) = ask(&["a", "gone"], |id| (id == "a").then_some("a"));
    assert_eq!(found.available, ["a"]);
    assert_eq!(questions, 1);
}

/// Without an answer nothing is said about any title, also when only the second question fails.
/// Red: `perl -pi -e 's/(slice::from_ref\(id\)\)\)\.await)\?/$1.unwrap_or_default()/' crates/swiftly-vm/src/legacy_downloads_server.rs`
#[test]
fn no_answer_says_nothing() {
    let ids = ["old-a".to_owned(), "old-b".to_owned()];
    assert!(block_on(follow_fetch(&ids, |_| async { None })).is_none());
    let half = follow_fetch(&ids, |q: ItemsQuery| async move {
        (q.ids.len() == 2).then(|| vec![title("new-a"), title("new-b")])
    });
    assert!(block_on(half).is_none());
}
