//! What the info line of a title and the second line of a tile say, as decisions. Wording
//! (catalog keys, number formats) stays with the callers. Sources: `Item.secondaryLine`,
//! the proof row's age badge, `Item.newArrivalsRow`, `Item.episodeCode`.

/// The age rating as a badge: a plain number reads "ab 12", other text stands as it is,
/// empty or blank is none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgeBadge {
    /// A plain number: the caller words it "ab N".
    FromAge(String),
    /// Text such as "PG-13" or "FSK 12".
    Text(String),
}

/// See [`AgeBadge`].
pub fn age_badge(raw: Option<&str>) -> Option<AgeBadge> {
    let raw = raw.map(str::trim).filter(|r| !r.is_empty())?;
    Some(if raw.chars().all(|c| c.is_ascii_digit()) {
        AgeBadge::FromAge(raw.to_string())
    } else {
        AgeBadge::Text(raw.to_string())
    })
}

/// Year, runtime and genres in one line. `runtime_text` is the runtime already worded (or
/// `None` when it is unknown, see `display_rules::runtime_minutes`); at most two genres.
pub fn secondary_line(year: Option<i64>, runtime_text: Option<&str>, genres: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(year) = year {
        parts.push(year.to_string());
    }
    if let Some(runtime) = runtime_text {
        parts.push(runtime.to_string());
    }
    if !genres.is_empty() {
        parts.push(
            genres
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    parts.join(" · ")
}

/// The star: shown for any community rating the server gave.
pub fn star_shown(rating: Option<f64>) -> bool {
    rating.is_some()
}

/// Season and episode number of an episode code ("S1 · F3"): both or nothing.
pub fn episode_numbers(season: Option<i64>, episode: Option<i64>) -> Option<(i64, i64)> {
    Some((season?, episode?))
}

/// The second line under a "recently added" tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrivalsLine {
    /// "Staffel N".
    Season(i64),
    /// "Folge N".
    Episode(i64),
    /// "N Staffeln" (a series: Jellyfin's `ChildCount` of a series is its seasons).
    Seasons(i64),
    /// The production year.
    Year(i64),
    /// The title's own name (a season without a number).
    Name,
    /// Nothing.
    Empty,
}

/// `Item.newArrivalsRow`: an episode shows its season (else its number), a season its
/// number (else its name), a series its season count else the year, everything else the year.
/// A series once said "N neue Folgen" from `child_count`, but a series' `ChildCount` counts its seasons (reported by users), and "neu" stayed after everything was
/// watched.
pub fn arrivals_line(
    item_type: Option<&str>,
    parent_index: Option<i64>,
    index: Option<i64>,
    child_count: Option<i64>,
    year: Option<i64>,
) -> ArrivalsLine {
    let year = || year.map_or(ArrivalsLine::Empty, ArrivalsLine::Year);
    match item_type {
        Some("Episode") => match (parent_index, index) {
            (Some(s), _) => ArrivalsLine::Season(s),
            (None, Some(e)) => ArrivalsLine::Episode(e),
            _ => ArrivalsLine::Empty,
        },
        Some("Season") => index.map_or(ArrivalsLine::Name, ArrivalsLine::Season),
        Some("Series") => match child_count {
            Some(c) if c > 0 => ArrivalsLine::Seasons(c),
            _ => year(),
        },
        _ => year(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn age_number_reads_from_age() {
        assert_eq!(age_badge(Some("12")), Some(AgeBadge::FromAge("12".into())));
        assert_eq!(
            age_badge(Some("PG-13")),
            Some(AgeBadge::Text("PG-13".into()))
        );
        assert_eq!(
            age_badge(Some("FSK 12")),
            Some(AgeBadge::Text("FSK 12".into()))
        );
        assert_eq!(age_badge(Some("")), None);
        assert_eq!(age_badge(None), None);
    }

    #[test]
    fn blank_age_is_no_badge() {
        assert_eq!(age_badge(Some("   ")), None);
        assert_eq!(
            age_badge(Some(" 12 ")),
            Some(AgeBadge::FromAge("12".into()))
        );
    }

    #[test]
    fn line_year_runtime_two_genres() {
        assert_eq!(
            secondary_line(
                Some(2019),
                Some("1 Std. 52 Min."),
                &g(&["Drama", "Krimi", "Thriller"])
            ),
            "2019 · 1 Std. 52 Min. · Drama, Krimi"
        );
        assert_eq!(secondary_line(Some(2019), None, &[]), "2019");
        assert_eq!(secondary_line(None, None, &g(&["Drama"])), "Drama");
        assert_eq!(secondary_line(None, None, &[]), "");
    }

    #[test]
    fn star_for_any_rating() {
        assert!(star_shown(Some(0.0)));
        assert!(!star_shown(None));
    }

    #[test]
    fn code_needs_both_numbers() {
        assert_eq!(episode_numbers(Some(1), Some(3)), Some((1, 3)));
        assert_eq!(episode_numbers(Some(1), None), None);
        assert_eq!(episode_numbers(None, Some(3)), None);
    }

    #[test]
    fn arrivals_rows() {
        use ArrivalsLine::*;
        assert_eq!(
            arrivals_line(Some("Episode"), Some(2), Some(5), None, Some(2020)),
            Season(2)
        );
        assert_eq!(
            arrivals_line(Some("Episode"), None, Some(5), None, None),
            Episode(5)
        );
        assert_eq!(
            arrivals_line(Some("Episode"), None, None, None, Some(2020)),
            Empty
        );
        assert_eq!(
            arrivals_line(Some("Season"), None, Some(3), None, None),
            Season(3)
        );
        assert_eq!(arrivals_line(Some("Season"), None, None, None, None), Name);
        assert_eq!(
            arrivals_line(Some("Series"), None, None, Some(4), Some(2020)),
            Seasons(4)
        );
        assert_eq!(
            arrivals_line(Some("Series"), None, None, Some(0), Some(2020)),
            Year(2020)
        );
        assert_eq!(arrivals_line(Some("Series"), None, None, None, None), Empty);
        assert_eq!(
            arrivals_line(Some("Movie"), None, None, Some(9), Some(1999)),
            Year(1999)
        );
        assert_eq!(arrivals_line(None, None, None, None, None), Empty);
    }
}
