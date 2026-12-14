//! Which new series count as anime: the rule behind the separate "new anime" home row.
//!
//! A title is anime when it carries the genre "Anime" (any letter case) or comes from a library
//! whose name contains "Anime". Pure rules, no I/O.

use std::collections::HashSet;

use swiftly_model::Item;

/// Whether the title carries the genre "Anime" (case-insensitive, whole genre name).
pub fn has_anime_genre(item: &Item) -> bool {
    item.genres
        .as_ref()
        .is_some_and(|g| g.iter().any(|n| n.trim().eq_ignore_ascii_case("anime")))
}

/// Whether a library name marks an anime library: the name contains "Anime" in any letter case.
pub fn is_anime_library_name(name: &str) -> bool {
    name.to_lowercase().contains("anime")
}

/// Splits one "new series" list into (series, anime), keeping the order. `from_anime_library`
/// holds the ids known to come from an anime library; `all_anime` says the whole list comes
/// from one (a chosen anime library).
pub fn split_new_series(
    items: Vec<Item>,
    from_anime_library: &HashSet<String>,
    all_anime: bool,
) -> (Vec<Item>, Vec<Item>) {
    items
        .into_iter()
        .partition(|i| !(all_anime || has_anime_genre(i) || from_anime_library.contains(&i.id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(id: &str, genres: &[&str]) -> Item {
        Item {
            genres: (!genres.is_empty()).then(|| genres.iter().map(|g| (*g).to_owned()).collect()),
            ..Item::new(id, id, Some("Series"))
        }
    }
    fn ids(v: &[Item]) -> Vec<&str> {
        v.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn genre_anime_in_any_case_counts() {
        assert!(has_anime_genre(&show("a", &["Drama", "anime"])));
        assert!(has_anime_genre(&show("a", &["ANIME"])));
        assert!(!has_anime_genre(&show("a", &["Animation", "Drama"])));
        assert!(!has_anime_genre(&show("a", &[])));
    }

    #[test]
    fn library_name_containing_anime_counts() {
        assert!(is_anime_library_name("Anime"));
        assert!(is_anime_library_name("Meine ANIME Serien"));
        assert!(!is_anime_library_name("Serien"));
    }

    #[test]
    fn split_keeps_order_and_sorts_by_rule() {
        let list = vec![
            show("s1", &["Drama"]),
            show("a1", &["Anime"]),
            show("s2", &[]),
            show("l1", &["Drama"]),
        ];
        let lib: HashSet<String> = ["l1".to_owned()].into();
        let (series, anime) = split_new_series(list, &lib, false);
        assert_eq!(ids(&series), ["s1", "s2"]);
        assert_eq!(ids(&anime), ["a1", "l1"]);
    }

    #[test]
    fn a_whole_anime_library_takes_everything() {
        let (series, anime) = split_new_series(
            vec![show("x", &[]), show("y", &["Drama"])],
            &HashSet::new(),
            true,
        );
        assert!(series.is_empty());
        assert_eq!(ids(&anime), ["x", "y"]);
    }

    #[test]
    fn no_anime_leaves_the_series_row_whole() {
        let (series, anime) = split_new_series(vec![show("x", &["Drama"])], &HashSet::new(), false);
        assert_eq!(ids(&series), ["x"]);
        assert!(anime.is_empty());
    }
}
