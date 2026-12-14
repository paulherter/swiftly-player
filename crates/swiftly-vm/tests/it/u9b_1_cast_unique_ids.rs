//! u9b-1: a person with two roles (Jellyfin lists the person once per role) must not reach the shell as two cast rows
//! with one id. The Android TV cast strip uses the id as its lazy-row key (`tv/TvSeries.kt:320`, `tv/TvTitle.kt:428`),
//! and a repeated key ends the app when the series or film page opens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::clone_on_ref_ptr)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{Script, host};
use swiftly_vm::LegacyDetail;

fn people() -> serde_json::Value {
    serde_json::json!([
        {"Id": "p1", "Name": "Romi Park", "Role": "Edward Elric", "Type": "Actor"},
        {"Id": "p1", "Name": "Romi Park", "Role": "Young Hohenheim", "Type": "Actor"},
        {"Id": "p2", "Name": "Rie Kugimiya", "Role": "Alphonse Elric", "Type": "Actor"},
        {"Id": "p3", "Name": "Seiji Mizushima", "Type": "Director"}
    ])
}

/// The cast ids of the answer for `id`; every request for another path gets an empty list.
fn cast_ids(item: serde_json::Value, id: &'static str, series: bool) -> Vec<String> {
    let body = item.to_string();
    let net = Script::new(move |r| {
        let url = r.url.to_string();
        if url
            .split('?')
            .next()
            .is_some_and(|p| p.ends_with(&format!("/Items/{id}")))
        {
            Some(body.clone())
        } else {
            Some(r#"{"Items":[],"TotalRecordCount":0}"#.into())
        }
    });
    let detail = LegacyDetail::new(&Arc::clone(&net), &host(), &account("TOKEN-A")).unwrap();
    let answer = if series {
        futures_executor::block_on(detail.series(id)).unwrap()
    } else {
        futures_executor::block_on(detail.title(id)).unwrap()
    };
    let v: serde_json::Value = serde_json::from_str(&answer).unwrap();
    v["darsteller"]
        .as_array()
        .expect("the answer has a cast list")
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect()
}

fn unique(ids: &[String]) -> usize {
    let mut u = ids.to_vec();
    u.sort();
    u.dedup();
    u.len()
}

#[test]
fn a_series_cast_row_names_a_double_role_person_once() {
    let ids = cast_ids(
        serde_json::json!({"Id": "s1", "Name": "Fullmetal Alchemist", "Type": "Series", "People": people()}),
        "s1",
        true,
    );
    assert!(
        ids.contains(&"p1".to_owned()),
        "the fixture reached the cast: {ids:?}"
    );
    assert_eq!(
        ids.len(),
        unique(&ids),
        "one id twice in the series cast row: {ids:?}"
    );
}

#[test]
fn a_film_cast_row_names_a_double_role_person_once() {
    let ids = cast_ids(
        serde_json::json!({"Id": "m1", "Name": "Conqueror of Shamballa", "Type": "Movie",
            "RunTimeTicks": 6_000_000_000_i64, "People": people()}),
        "m1",
        false,
    );
    assert!(
        ids.contains(&"p1".to_owned()),
        "the fixture reached the cast: {ids:?}"
    );
    assert_eq!(
        ids.len(),
        unique(&ids),
        "one id twice in the film cast row: {ids:?}"
    );
}
