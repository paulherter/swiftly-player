//! The one rule for "which episode plays after this one", used by every shell and every server kind.
//!
//! Order by season, then episode number. An episode without a number sorts right after the numbered one that
//! precedes it in the server's list (its server position). Specials (season 0) are never the next episode,
//! unless the running one is a special itself. The walk continues over season borders.

use crate::Item;

/// What the rule needs to know about one listed episode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeKey {
    /// The episode id.
    pub id: String,
    /// `ParentIndexNumber`: the season (0 = specials), if the server named one.
    pub season: Option<i64>,
    /// `IndexNumber`: the number inside the season, if the server named one.
    pub number: Option<i64>,
}

impl EpisodeKey {
    /// The key of a listed item.
    #[must_use]
    pub fn of(item: &Item) -> Self {
        Self {
            id: item.id.clone(),
            season: item.parent_index_number,
            number: item.index_number,
        }
    }
}

/// The listed episodes in play order: by season, then number; an unnumbered one right after its server-list
/// predecessor. Specials (season 0) come first. Returns `(season, key)` pairs, the season being the effective one.
fn play_order(listed: &[EpisodeKey]) -> Vec<(i64, &EpisodeKey)> {
    // Fill gaps from the server position: a missing season or number continues the one before it.
    let mut season = 1;
    let mut number = 0;
    let mut sorted: Vec<(i64, i64, u8, usize, &EpisodeKey)> = listed
        .iter()
        .enumerate()
        .map(|(pos, key)| {
            if key.season.is_some_and(|s| s != season) {
                number = 0;
            }
            season = key.season.unwrap_or(season);
            let (n, has) = match key.number {
                Some(n) => (n, 0),
                None => (number, 1),
            };
            number = n;
            (season, n, has, pos, key)
        })
        .collect();
    sorted.sort_by_key(|(s, n, has, pos, _)| (*s, *n, *has, *pos));
    sorted.into_iter().map(|(s, .., key)| (s, key)).collect()
}

/// The ids of `listed` in play order (see the module doc), specials first. Every shell that shows a list of
/// episodes in order (offline downloads included) takes it from here.
#[must_use]
pub fn episode_order_ids(listed: &[EpisodeKey]) -> Vec<&str> {
    play_order(listed)
        .into_iter()
        .map(|(_, key)| key.id.as_str())
        .collect()
}

/// The id of the episode after `current` in `listed` (the series' episodes in the server's order); `None` for
/// the last one, for an unknown `current`, or when only specials would follow.
#[must_use]
pub fn next_episode_id<'a>(listed: &'a [EpisodeKey], current: &str) -> Option<&'a str> {
    let sorted = play_order(listed);
    let at = sorted.iter().position(|(_, key)| key.id == current)?;
    let in_specials = sorted[at].0 == 0;
    sorted[at + 1..]
        .iter()
        .find(|(s, key)| key.id != current && (*s > 0 || in_specials))
        .map(|(_, key)| key.id.as_str())
}

/// The episode after `current` among `all` (the series' episodes in the server's order), by [`next_episode_id`].
#[must_use]
pub fn next_episode<'a>(all: &'a [Item], current: &str) -> Option<&'a Item> {
    let keys: Vec<EpisodeKey> = all.iter().map(EpisodeKey::of).collect();
    let id = next_episode_id(&keys, current)?;
    all.iter().find(|i| i.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(id: &str, season: Option<i64>, number: Option<i64>) -> EpisodeKey {
        EpisodeKey {
            id: id.into(),
            season,
            number,
        }
    }

    #[test]
    fn walks_by_number_not_by_list_order_and_over_the_season_border() {
        let l = [
            k("b", Some(1), Some(10)),
            k("a", Some(1), Some(2)),
            k("c", Some(2), Some(1)),
        ];
        assert_eq!(next_episode_id(&l, "a"), Some("b"));
        assert_eq!(next_episode_id(&l, "b"), Some("c"));
        assert_eq!(next_episode_id(&l, "c"), None);
        assert_eq!(next_episode_id(&l, "zz"), None);
    }

    #[test]
    fn unnumbered_follows_its_list_neighbour_and_specials_stay_out() {
        let l = [
            k("a", Some(1), Some(1)),
            k("x", None, None),
            k("s", Some(0), Some(1)),
            k("c", Some(1), Some(2)),
        ];
        assert_eq!(next_episode_id(&l, "a"), Some("x"));
        assert_eq!(next_episode_id(&l, "x"), Some("c"));
        assert_eq!(next_episode_id(&l, "s"), Some("a"));
    }

    #[test]
    fn a_list_without_season_or_number_keeps_the_server_order() {
        let l = [k("a", None, None), k("b", None, None), k("c", None, None)];
        assert_eq!(next_episode_id(&l, "a"), Some("b"));
        assert_eq!(next_episode_id(&l, "b"), Some("c"));
        assert_eq!(next_episode_id(&l, "c"), None);
        assert_eq!(next_episode_id(&l, "zz"), None);
        assert_eq!(next_episode_id(&[], "a"), None);
    }
}
