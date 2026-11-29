//! u6a-H1: Emby writes the ids of studios as numbers (`NameLongIdPair` in Emby's API description:
//! `{"Name": string, "Id": int64}`); Jellyfin writes them as text. A title must stay readable either way.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use swiftly_model::{Item, ItemsResponse};

const EMBY_TITLE: &str =
    r#"{"Id":"8","Name":"Dune","Type":"Movie","Studios":[{"Name":"Legendary","Id":3268}]}"#;

/// The title's own page: the single-item answer carries every field.
#[test]
fn a_title_with_a_numbered_studio_opens() {
    let item: Item = serde_json::from_str(EMBY_TITLE).expect("the title is readable");
    let studios = item.studios.expect("studios");
    assert_eq!(studios[0].name.as_deref(), Some("Legendary"));
}

/// A list: the title must not go missing from it.
#[test]
fn a_title_with_a_numbered_studio_stays_in_the_list() {
    let answer = format!(
        r#"{{"Items":[{{"Id":"7","Name":"Heat","Type":"Movie"}},{EMBY_TITLE}],"TotalRecordCount":2}}"#
    );
    let list: ItemsResponse = serde_json::from_str(&answer).unwrap();
    let ids: Vec<_> = list.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, ["7", "8"]);
}
