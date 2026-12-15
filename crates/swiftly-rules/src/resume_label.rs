//! The resume wording as decisions: which button label, and the "noch ..." line under a
//! continue-watching tile. The words come from the catalog ("Fortsetzen ab %@", "noch %lld
//! Min."); here only which one and with which numbers. Sources: `Item.continueWatchingRow`,
//! `Item.remainingTimeText`, the detail Play button.

/// Which label the main button wears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayLabel {
    /// "Abspielen".
    Play,
    /// "Fortsetzen ab <time>" (or "Fortsetzen" where there is no room for the time).
    ResumeAt(f64),
}

/// `resume_from`: the second playback resumes at, when the title is started.
pub fn play_label(resume_from: Option<f64>) -> PlayLabel {
    resume_from.map_or(PlayLabel::Play, PlayLabel::ResumeAt)
}

/// Whether a title counts as begun for the "Fortsetzen"/"Abspielen" pair that has no time
/// (series button, tile menu): a stored position above zero.
pub fn begun(position_ticks: Option<i64>) -> bool {
    position_ticks.unwrap_or(0) > 0
}

/// Whole hours and minutes left, rounded up, at least one minute (an unknown or negative
/// rest counts as one minute). `None` without a positive runtime or a resume point.
pub fn remaining_parts(
    total_seconds: Option<f64>,
    since_seconds: Option<f64>,
) -> Option<(i64, i64)> {
    let total = total_seconds.filter(|t| *t > 0.0)?;
    let since = since_seconds?;
    let left = total - since;
    let minutes = if left.is_finite() && left > 0.0 {
        ((left / 60.0).ceil() as i64).max(1)
    } else {
        1
    };
    Some((minutes / 60, minutes % 60))
}

/// Which "noch ..." wording the parts take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// "noch %lld Min."
    Minutes(i64),
    /// "noch %lld Std."
    Hours(i64),
    /// "noch %lld Std. %lld Min."
    HoursMinutes(i64, i64),
}

/// The shape of the rest.
pub fn rest(hours: i64, minutes: i64) -> Rest {
    if hours == 0 {
        Rest::Minutes(minutes)
    } else if minutes == 0 {
        Rest::Hours(hours)
    } else {
        Rest::HoursMinutes(hours, minutes)
    }
}

/// What leads the continue-watching line before the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLead {
    /// "S2 · F5".
    EpisodeCode(i64, i64),
    /// The year (a movie), when the caller has one.
    Year,
    /// Nothing: the rest stands alone.
    Nothing,
}

/// `continueWatchingRow` lead: an episode with both numbers leads with its code, a movie
/// with the year, everything else with nothing.
pub fn row_lead(
    item_type: Option<&str>,
    season: Option<i64>,
    episode: Option<i64>,
    has_year: bool,
) -> RowLead {
    match (item_type, season, episode) {
        (Some("Episode"), Some(s), Some(e)) => RowLead::EpisodeCode(s, e),
        (Some("Movie"), _, _) if has_year => RowLead::Year,
        _ => RowLead::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_follows_the_resume_point() {
        assert_eq!(play_label(None), PlayLabel::Play);
        assert_eq!(play_label(Some(1200.0)), PlayLabel::ResumeAt(1200.0));
    }

    #[test]
    fn begun_needs_a_position() {
        assert!(!begun(None));
        assert!(!begun(Some(0)));
        assert!(begun(Some(1)));
    }

    #[test]
    fn remaining_rounds_up_and_floors_at_one() {
        assert_eq!(remaining_parts(Some(3600.0), Some(0.0)), Some((1, 0)));
        assert_eq!(remaining_parts(Some(3600.0), Some(3599.0)), Some((0, 1)));
        assert_eq!(remaining_parts(Some(3600.0), Some(3600.0)), Some((0, 1)));
        assert_eq!(remaining_parts(Some(3600.0), Some(4000.0)), Some((0, 1)));
        assert_eq!(remaining_parts(Some(7500.0), Some(0.0)), Some((2, 5)));
        assert_eq!(remaining_parts(Some(0.0), Some(10.0)), None);
        assert_eq!(remaining_parts(None, Some(10.0)), None);
        assert_eq!(remaining_parts(Some(100.0), None), None);
    }

    #[test]
    fn rest_shapes() {
        assert_eq!(rest(0, 12), Rest::Minutes(12));
        assert_eq!(rest(2, 0), Rest::Hours(2));
        assert_eq!(rest(1, 4), Rest::HoursMinutes(1, 4));
    }

    #[test]
    fn lead_of_the_row() {
        assert_eq!(
            row_lead(Some("Episode"), Some(2), Some(5), false),
            RowLead::EpisodeCode(2, 5)
        );
        assert_eq!(
            row_lead(Some("Episode"), Some(2), None, true),
            RowLead::Nothing
        );
        assert_eq!(row_lead(Some("Movie"), None, None, true), RowLead::Year);
        assert_eq!(row_lead(Some("Movie"), None, None, false), RowLead::Nothing);
        assert_eq!(row_lead(Some("Series"), None, None, true), RowLead::Nothing);
    }
}
