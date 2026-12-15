//! Which picture a landscape row tile tries, and in which order. The chain is the decision;
//! building the address (and the tag check that proves a picture exists) stays with the
//! image crate. Source: `ImageSelection.landscape` (Swift `ImageSelection.swift`), which is
//! now a caller of [`landscape_steps`].

/// One step of the landscape chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandscapeStep {
    /// The series' backdrop (an episode never has its own).
    SeriesBackdrop,
    /// The title's own backdrop.
    OwnBackdrop,
    /// The series' thumbnail.
    SeriesThumb,
    /// The title's own thumbnail.
    OwnThumb,
    /// The still of an episode (its primary image): weaker than a cover, hence late.
    EpisodeStill,
    /// Plex only: the poster, cut to 16:9 by the server (the series poster for an episode).
    PosterCut,
    /// Plex only: the current background, asked for without a tag.
    BackdropWithoutTag,
}

impl LandscapeStep {
    /// The log name of the step (German, as the logs always had it).
    pub fn source(self) -> &'static str {
        match self {
            Self::SeriesBackdrop => "Serienhintergrund",
            Self::OwnBackdrop => "eigener Hintergrund",
            Self::SeriesThumb => "Serienvorschau",
            Self::OwnThumb => "eigene Vorschau",
            Self::EpisodeStill => "Folgenstandbild",
            Self::PosterCut => "Poster zugeschnitten",
            Self::BackdropWithoutTag => "Hintergrund ohne Pfad",
        }
    }
}

/// The steps to try, first to last. `plex`: the server is Plex (two extra steps at the end);
/// `has_series`: the item belongs to a series (an episode), which allows the still.
pub fn landscape_steps(plex: bool, has_series: bool) -> Vec<LandscapeStep> {
    use LandscapeStep::*;
    let mut steps = vec![SeriesBackdrop, OwnBackdrop, SeriesThumb, OwnThumb];
    if has_series {
        steps.push(EpisodeStill);
    }
    if plex {
        steps.push(PosterCut);
        steps.push(BackdropWithoutTag);
    }
    steps
}

/// What a rail draws: continue watching is a landscape rail, every other row a poster rail.
pub fn rail_is_landscape(continue_watching: bool) -> bool {
    continue_watching
}

#[cfg(test)]
mod tests {
    use super::LandscapeStep::*;
    use super::*;

    #[test]
    fn jellyfin_film() {
        assert_eq!(
            landscape_steps(false, false),
            vec![SeriesBackdrop, OwnBackdrop, SeriesThumb, OwnThumb]
        );
    }

    #[test]
    fn jellyfin_episode_ends_with_the_still() {
        assert_eq!(
            landscape_steps(false, true),
            vec![
                SeriesBackdrop,
                OwnBackdrop,
                SeriesThumb,
                OwnThumb,
                EpisodeStill
            ]
        );
    }

    #[test]
    fn plex_adds_two_steps_after_the_still() {
        assert_eq!(
            landscape_steps(true, true),
            vec![
                SeriesBackdrop,
                OwnBackdrop,
                SeriesThumb,
                OwnThumb,
                EpisodeStill,
                PosterCut,
                BackdropWithoutTag
            ]
        );
        assert_eq!(landscape_steps(true, false).len(), 6);
    }

    #[test]
    fn log_names_stay() {
        assert_eq!(SeriesBackdrop.source(), "Serienhintergrund");
        assert_eq!(BackdropWithoutTag.source(), "Hintergrund ohne Pfad");
    }

    #[test]
    fn only_continue_watching_is_landscape() {
        assert!(rail_is_landscape(true));
        assert!(!rail_is_landscape(false));
    }
}
