//! F-2: channel groups as pure filters, list order and zap order.

use crate::model::{Channel, ChannelGroup, ChannelId, GroupKind};

pub const ALL: &str = "all";
pub const FAVOURITES: &str = "favourites";

/// Group ids a channel can list in `Channel::groups` for the category groups.
const CATEGORIES: [(&str, GroupKind); 4] = [
    ("movies", GroupKind::Movies),
    ("sports", GroupKind::Sports),
    ("news", GroupKind::News),
    ("kids", GroupKind::Kids),
];

/// Server tag groups carry this prefix in `Channel::groups`.
pub const TAG_PREFIX: &str = "tag:";

/// The catalogue key of a group's title (the German wording, resolved with `Translator::t`). A
/// server tag is the server's own name and stays as it is: it is no catalogue key, so it
/// resolves to itself.
pub fn title_key(kind: &GroupKind) -> String {
    match kind {
        GroupKind::All => "Alle Sender".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::Favourites => "Favoriten".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::Movies => "Filme".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::Sports => "Sport".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::News => "Nachrichten".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::Kids => "Kinder".to_owned(), // l10n:keep (catalogue key: the host translates it)
        GroupKind::ServerTag(name) => name.clone(),
    }
}

fn group(id: &str, kind: GroupKind, count: usize) -> ChannelGroup {
    ChannelGroup {
        id: id.to_owned(),
        title_key: title_key(&kind),
        kind,
        count: u32::try_from(count).unwrap_or(u32::MAX),
    }
}

/// All, Favourites (only when one exists), then each category and server tag that has a visible
/// channel. Counts ignore hidden channels.
pub fn build_groups(channels: &[Channel]) -> Vec<ChannelGroup> {
    let visible: Vec<&Channel> = channels.iter().filter(|c| !c.hidden).collect();
    let mut out = vec![group(ALL, GroupKind::All, visible.len())];
    let favs = visible.iter().filter(|c| c.favourite).count();
    if favs > 0 {
        out.push(group(FAVOURITES, GroupKind::Favourites, favs));
    }
    for (id, kind) in CATEGORIES {
        let n = visible
            .iter()
            .filter(|c| c.groups.iter().any(|g| g == id))
            .count();
        if n > 0 {
            out.push(group(id, kind, n));
        }
    }
    let mut tags: Vec<&str> = visible
        .iter()
        .flat_map(|c| c.groups.iter())
        .filter(|g| g.starts_with(TAG_PREFIX))
        .map(String::as_str)
        .collect();
    tags.sort_unstable();
    tags.dedup();
    for tag in tags {
        let n = visible
            .iter()
            .filter(|c| c.groups.iter().any(|g| g == tag))
            .count();
        let name = tag.trim_start_matches(TAG_PREFIX).to_owned();
        out.push(group(tag, GroupKind::ServerTag(name), n));
    }
    out
}

/// Whether a visible channel belongs to the group.
pub fn matches(group: &ChannelGroup, c: &Channel) -> bool {
    match group.kind {
        GroupKind::All => true,
        GroupKind::Favourites => c.favourite,
        _ => c.groups.contains(&group.id),
    }
}

/// What a list or guide shows for a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    /// Show the empty state, never an empty grid.
    Empty,
    /// Indices into the channel slice in display (and zap) order.
    Rows(Vec<usize>),
}

/// How the channel list is ordered (setting `liveSortierung`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelSort {
    /// By channel number; channels without a number come last.
    #[default]
    Number,
    /// By name, ignoring case.
    Name,
    /// The channel tuned last first; channels never tuned follow by name.
    Recent,
}

impl ChannelSort {
    /// The value stored in the setting.
    pub fn key(self) -> &'static str {
        match self {
            Self::Number => "nummer",
            Self::Name => "name",
            Self::Recent => "zuletzt",
        }
    }

    /// The sort for a stored value; anything unknown means [`ChannelSort::Number`].
    pub fn from_key(key: &str) -> Self {
        match key {
            "name" => Self::Name,
            "zuletzt" => Self::Recent,
            _ => Self::Number,
        }
    }
}

/// Total order of two channels: favourites first when asked, then the sort, ties by name (case
/// folded, then exact) and finally by id, so equal channels never swap between runs.
/// `recent` lists channel ids, most recently tuned first.
pub fn cmp_sorted(
    a: &Channel,
    b: &Channel,
    sort: ChannelSort,
    favourites_first: bool,
    recent: &[ChannelId],
) -> std::cmp::Ordering {
    let fav = if favourites_first {
        b.favourite.cmp(&a.favourite)
    } else {
        std::cmp::Ordering::Equal
    };
    let primary = match sort {
        ChannelSort::Number => {
            let numbered = |c: &Channel| c.number.sort.0 != u32::MAX;
            numbered(b).cmp(&numbered(a)).then_with(|| {
                if numbered(a) {
                    a.number.sort.cmp(&b.number.sort)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
        }
        ChannelSort::Name => std::cmp::Ordering::Equal,
        ChannelSort::Recent => {
            let rank = |c: &Channel| {
                recent
                    .iter()
                    .position(|id| *id == c.id)
                    .unwrap_or(usize::MAX)
            };
            rank(a).cmp(&rank(b))
        }
    };
    fav.then(primary)
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.id.cmp(&b.id))
}

/// Hidden channels are excluded; the rest is ordered by `Channel::cmp_order`.
pub fn listing(channels: &[Channel], group: &ChannelGroup, favourites_first: bool) -> Listing {
    listing_sorted(channels, group, favourites_first, ChannelSort::Number, &[])
}

/// Like [`listing`] with a chosen sort (see [`cmp_sorted`]).
pub fn listing_sorted(
    channels: &[Channel],
    group: &ChannelGroup,
    favourites_first: bool,
    sort: ChannelSort,
    recent: &[ChannelId],
) -> Listing {
    let mut rows: Vec<usize> = channels
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.hidden && matches(group, c))
        .map(|(i, _)| i)
        .collect();
    rows.sort_by(|&a, &b| cmp_sorted(&channels[a], &channels[b], sort, favourites_first, recent));
    if rows.is_empty() {
        Listing::Empty
    } else {
        Listing::Rows(rows)
    }
}

/// Zapping: the channel `delta` steps from `current` in zap order, wrapping around. When
/// `current` is not in the order (hidden, other group) up goes to the first and down to the last.
pub fn zap_step(order: &[ChannelId], current: &ChannelId, delta: i32) -> Option<ChannelId> {
    let len = i64::try_from(order.len()).ok().filter(|&n| n > 0)?;
    let target = match order.iter().position(|id| id == current) {
        Some(i) => (i64::try_from(i).ok()? + i64::from(delta)).rem_euclid(len),
        None if delta >= 0 => 0,
        None => len - 1,
    };
    order.get(usize::try_from(target).ok()?).cloned()
}
