//! F-1: where favourites live when the server cannot hold them.
//!
//! The VM talks to a [`FavouriteStore`]; today the only implementation keeps the list in memory
//! ([`LocalFavourites`]) and the host persists it under the setting `liveFavoritenLokal`. A
//! store backed by iCloud or Google later keeps this trait.

use crate::model::{ChannelId, FavOrigin, Favourite, UtcMs};

/// A list of favourite channels in the order they were added (oldest first).
pub trait FavouriteStore {
    /// Every favourite, oldest first.
    fn all(&self) -> Vec<Favourite>;
    /// Adds a favourite; a channel that is already one keeps its place and its `since`.
    fn add(&mut self, channel: ChannelId, since: UtcMs);
    /// Removes a favourite; `false` when it was none.
    fn remove(&mut self, channel: &ChannelId) -> bool;
    /// Whether the channel is a favourite.
    fn contains(&self, channel: &ChannelId) -> bool {
        self.all().iter().any(|f| f.channel == *channel)
    }
}

/// Favourites kept on this device ([`FavOrigin::Local`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalFavourites {
    items: Vec<Favourite>,
}

impl LocalFavourites {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// A store holding the given channels, oldest first (what the setting list restores).
    pub fn from_ids(ids: impl IntoIterator<Item = ChannelId>, since: UtcMs) -> Self {
        let mut s = Self::new();
        for id in ids {
            s.add(id, since);
        }
        s
    }
}

impl FavouriteStore for LocalFavourites {
    fn all(&self) -> Vec<Favourite> {
        self.items.clone()
    }

    fn add(&mut self, channel: ChannelId, since: UtcMs) {
        if self.items.iter().all(|f| f.channel != channel) {
            self.items.push(Favourite {
                channel,
                since,
                origin: FavOrigin::Local,
            });
        }
    }

    fn remove(&mut self, channel: &ChannelId) -> bool {
        let before = self.items.len();
        self.items.retain(|f| f.channel != *channel);
        self.items.len() != before
    }

    fn contains(&self, channel: &ChannelId) -> bool {
        self.items.iter().any(|f| f.channel == *channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> ChannelId {
        ChannelId(s.to_owned())
    }

    #[test]
    fn keeps_insertion_order_and_ignores_repeats() {
        let mut s = LocalFavourites::new();
        s.add(id("b"), 1);
        s.add(id("a"), 2);
        s.add(id("b"), 3);
        let all = s.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].channel, id("b"));
        assert_eq!(all[0].since, 1);
        assert!(all.iter().all(|f| f.origin == FavOrigin::Local));
    }

    #[test]
    fn remove_reports_whether_it_was_there() {
        let mut s = LocalFavourites::from_ids([id("a")], 0);
        assert!(s.remove(&id("a")));
        assert!(!s.remove(&id("a")));
        assert!(!s.contains(&id("a")));
    }
}
