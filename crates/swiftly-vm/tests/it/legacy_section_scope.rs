//! The Movies title menu leaves out the libraries that are switched off.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use common::account;
use common::script::{Script, host, list};
use swiftly_vm::LegacySection;

fn server() -> std::sync::Arc<Script> {
    Script::new(|r| {
        let path = r.url.path();
        if path.ends_with("/UserViews") {
            return Some(list(
                &[
                    serde_json::json!({"Id": "f1", "Name": "Filme", "CollectionType": "movies"}),
                    serde_json::json!({"Id": "f2", "Name": "Filme 4K", "CollectionType": "movies"}),
                ],
                2,
            ));
        }
        Some(list(&[], 0))
    })
}

fn names(json: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    v.as_array()
        .or_else(|| v["eintraege"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(|e| e["name"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_title_menu_skips_libraries_that_are_off() {
    futures_executor::block_on(async {
        let s = LegacySection::new(&server(), &host(), &account("T")).unwrap();
        let all = s.section_offering("movies", "").await.unwrap();
        assert!(names(&all).contains(&"Filme 4K".to_owned()), "{all}");
        s.set_libraries_off(vec!["f2".into()]);
        let some = s.section_offering("movies", "").await.unwrap();
        // One library left: no menu any more, and the 4K library is not in it.
        assert!(
            some.contains(r#""istMenue":false"#) && !some.contains("f2"),
            "{some}"
        );
        assert!(!names(&some).contains(&"Filme 4K".to_owned()), "{some}");
        // Every library off reads as all on: the menu is never empty.
        s.set_libraries_off(vec!["f1".into(), "f2".into()]);
        assert_eq!(s.section_offering("movies", "").await.unwrap(), all);
    });
}

#[test]
fn the_settings_page_gets_every_library_with_its_type() {
    futures_executor::block_on(async {
        let s = LegacySection::new(&server(), &host(), &account("T")).unwrap();
        // A library that is switched off is still listed: its switch has to stay reachable.
        s.set_libraries_off(vec!["f2".into()]);
        let all = s.library_views().await.unwrap();
        assert_eq!(
            all,
            vec![
                ("f1".to_owned(), "Filme".to_owned(), "movies".to_owned()),
                ("f2".to_owned(), "Filme 4K".to_owned(), "movies".to_owned()),
            ]
        );
    });
}
