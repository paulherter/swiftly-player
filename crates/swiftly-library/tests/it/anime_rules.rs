//! Anime detection: genre "Anime" in any letter case, or a library name containing "Anime".

use swiftly_library::anime::{has_anime_genre, is_anime_library_name, split_new_series};
use swiftly_model::Item;

fn with_genres(genres: Option<&[&str]>) -> Item {
    Item {
        id: "x".into(),
        genres: genres.map(|g| g.iter().map(|s| (*s).to_owned()).collect()),
        ..Item::default()
    }
}

#[test]
fn genre_matches_in_any_case_and_with_spaces() {
    for g in ["Anime", "anime", "ANIME", " Anime "] {
        assert!(has_anime_genre(&with_genres(Some(&["Drama", g]))), "{g:?}");
    }
}

#[test]
fn genre_must_be_the_whole_name() {
    assert!(!has_anime_genre(&with_genres(Some(&[
        "Animation",
        "Animated",
        "Anime Drama"
    ]))));
    assert!(!has_anime_genre(&with_genres(Some(&[]))));
    assert!(!has_anime_genre(&with_genres(None)));
}

#[test]
fn library_name_containing_anime_counts_in_any_case() {
    for n in [
        "Anime",
        "anime",
        "Meine ANIME Serien",
        "Shonen-Anime",
        "Animes",
    ] {
        assert!(is_anime_library_name(n), "{n:?}");
    }
    for n in ["", "Serien", "Animation", "Filme"] {
        assert!(!is_anime_library_name(n), "{n:?}");
    }
}

#[test]
fn split_sends_genre_library_or_everything_to_the_anime_row_and_keeps_order() {
    let mk = |id: &str, g: &[&str]| Item {
        id: id.into(),
        genres: Some(g.iter().map(|s| (*s).to_owned()).collect()),
        ..Item::default()
    };
    let items = vec![
        mk("1", &[]),
        mk("2", &["anime"]),
        mk("3", &["Drama"]),
        mk("4", &[]),
    ];
    let lib: std::collections::HashSet<String> = ["4".to_owned()].into();
    let (series, anime) = split_new_series(items.clone(), &lib, false);
    let ids = |v: &[Item]| v.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&series), ["1", "3"]);
    assert_eq!(ids(&anime), ["2", "4"]);
    let (series, anime) = split_new_series(items, &Default::default(), true);
    assert!(series.is_empty());
    assert_eq!(anime.len(), 4);
}
