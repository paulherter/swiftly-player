//! The details line of the focused tile (the TV home header: year, runtime, stars, age rating,
//! description, time left, episode name). Additive: `Tile` and the `HomeVm` parts keep their
//! shapes; the host asks for one title when its tile gets the focus.

use swiftly_l10n::Locale;
use swiftly_model::Item;

use crate::detail_more::age_rating_text;
use crate::rating_text;
use crate::title_text::TitleText;

/// What the header under the focused tile shows.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TileDetails {
    /// The title's id.
    pub id: String,
    /// The facts line the title's own page opens with: year · runtime · genres, for a series year · seasons ·
    /// genres (empty when the server gave none of them). Start's hero shows it as it is.
    pub details_line: String,
    /// The description.
    pub overview: Option<String>,
    /// Community rating as "7,5".
    pub rating: Option<String>,
    /// Age rating as the page shows it ("ab 12", "PG-13").
    pub age_rating: Option<String>,
    /// "Noch 12 Min." for a started title.
    pub remaining: Option<String>,
    /// The episode's own name; only for an episode.
    pub episode_name: Option<String>,
    /// Production year (a single mark of the TV header).
    pub year: Option<i32>,
    /// Runtime in seconds when positive (the header shows it as one mark).
    pub runtime_seconds: Option<f64>,
    /// Community rating as the server gave it (the stars mark).
    pub community_rating: Option<f64>,
    /// Age rating as the server gave it, before the wording ("FSK 12", "PG-13").
    pub official_rating: Option<String>,
    /// The second playback resumes at, when the title is started.
    pub resume_seconds: Option<f64>,
    /// The provider's logo tag or path. The app builds the URL for the active account.
    pub logo_image_tag: Option<String>,
    /// The provider's series logo tag, when supplied on an episode.
    pub parent_logo_image_tag: Option<String>,
}

/// The details of one full title.
pub(crate) fn details_of(text: &TitleText, item: &Item) -> TileDetails {
    TileDetails {
        id: item.id.clone(),
        details_line: text.page_line(item),
        overview: item.overview.clone().filter(|o| !o.is_empty()),
        rating: item
            .community_rating
            .map(|r| rating_text(r, text.locale().language())),
        age_rating: age_rating_text(text, item.official_rating.clone()),
        remaining: text.remaining(item),
        episode_name: (item.type_.as_deref() == Some("Episode"))
            .then(|| item.name.clone())
            .filter(|n| !n.is_empty()),
        year: item.production_year.and_then(|y| i32::try_from(y).ok()),
        runtime_seconds: item.runtime_seconds().filter(|s| *s > 0.0),
        community_rating: item.community_rating,
        official_rating: item.official_rating.clone().filter(|r| !r.is_empty()),
        resume_seconds: crate::title_text::resume_from(item),
        logo_image_tag: item
            .image_tags
            .as_ref()
            .and_then(|tags| tags.get("Logo"))
            .filter(|tag| !tag.is_empty())
            .cloned(),
        parent_logo_image_tag: item
            .parent_logo_image_tag
            .clone()
            .filter(|tag| !tag.is_empty()),
    }
}

/// The words for a language.
pub(crate) fn text_for(locale: Locale) -> TitleText {
    TitleText::new(locale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(json: &str) -> Item {
        serde_json::from_str(json).expect("item")
    }

    #[test]
    fn a_movie_in_progress_has_every_field() {
        let i = item(
            r#"{"Id":"m1","Name":"Heat","Type":"Movie","ProductionYear":1995,"RunTimeTicks":99000000000,
                "Overview":"A crew.","CommunityRating":8.5,"OfficialRating":"16",
                "UserData":{"PlaybackPositionTicks":36000000000}}"#,
        );
        let d = details_of(&text_for(Locale::parse("de")), &i);
        assert_eq!(d.id, "m1");
        assert!(d.details_line.starts_with("1995 · "), "{}", d.details_line);
        assert_eq!(d.overview.as_deref(), Some("A crew."));
        assert_eq!(d.rating.as_deref(), Some("8,5"));
        assert_eq!(d.age_rating.as_deref(), Some("ab 16"));
        assert_eq!(d.remaining.as_deref(), Some("Noch 1 Std. 45 Min."));
        assert_eq!(d.episode_name, None);
        assert_eq!(d.year, Some(1995));
        assert_eq!(d.runtime_seconds, Some(9900.0));
        assert_eq!(d.community_rating, Some(8.5));
        assert_eq!(d.official_rating.as_deref(), Some("16"));
        assert_eq!(d.resume_seconds, Some(3600.0));
    }

    #[test]
    fn logo_tags_survive_the_header_cache_and_old_caches_still_load() {
        let text = text_for(Locale::parse("en"));
        let movie = item(
            r#"{"Id":"m1","Name":"Film","Type":"Movie","ImageTags":{"Logo":"/library/metadata/1/logo/17"}}"#,
        );
        let episode = item(
            r#"{"Id":"e1","Name":"Pilot","Type":"Episode","SeriesId":"s1","ParentLogoImageTag":"series-logo"}"#,
        );
        let details = [details_of(&text, &movie), details_of(&text, &episode)];
        let cached = serde_json::to_string(&details).unwrap();
        let decoded: Vec<TileDetails> = serde_json::from_str(&cached).unwrap();
        let previous: TileDetails =
            serde_json::from_str(r#"{"id":"m1","details_line":"2020"}"#).unwrap();

        assert_eq!(
            decoded[0].logo_image_tag.as_deref(),
            Some("/library/metadata/1/logo/17")
        );
        assert_eq!(
            decoded[1].parent_logo_image_tag.as_deref(),
            Some("series-logo")
        );
        assert_eq!(
            (previous.logo_image_tag, previous.parent_logo_image_tag),
            (None, None)
        );
    }

    #[test]
    fn the_facts_line_is_the_one_the_title_page_opens_with() {
        let text = text_for(Locale::parse("de"));
        let movie = item(
            r#"{"Id":"m1","Name":"Nordlicht","Type":"Movie","ProductionYear":2015,"Genres":["Drama"]}"#,
        );
        assert_eq!(details_of(&text, &movie).details_line, "2015 · Drama");
        assert_eq!(
            details_of(&text, &movie).details_line,
            text.secondary_line(&movie)
        );
        let series = item(
            r#"{"Id":"s1","Name":"Hafenlichter","Type":"Series","ProductionYear":2020,"ChildCount":2,
                "Genres":["Drama","Krimi","Thriller"]}"#,
        );
        assert_eq!(
            details_of(&text, &series).details_line,
            "2020 · 2 Staffeln · Drama, Krimi"
        );
        let one = item(
            r#"{"Id":"s3","Name":"Eine","Type":"Series","ProductionYear":2022,"ChildCount":1,"Genres":["Krimi"]}"#,
        );
        assert_eq!(
            details_of(&text, &one).details_line,
            "2022 · 1 Staffel · Krimi"
        );
        let bare = item(r#"{"Id":"s2","Name":"Ohne","Type":"Series","ProductionYear":2021}"#);
        assert_eq!(details_of(&text, &bare).details_line, "2021");
    }

    #[test]
    fn an_episode_names_itself_and_a_bare_title_has_nothing() {
        let e = item(r#"{"Id":"e1","Name":"Pilot","Type":"Episode","SeriesName":"Show"}"#);
        let d = details_of(&text_for(Locale::parse("de")), &e);
        assert_eq!(d.episode_name.as_deref(), Some("Pilot"));
        assert_eq!(
            (d.overview, d.rating, d.age_rating, d.remaining),
            (None, None, None, None)
        );
        let bare =
            item(r#"{"Id":"x","Name":"X","Type":"Movie","Overview":"","OfficialRating":""}"#);
        let d = details_of(&text_for(Locale::parse("de")), &bare);
        assert_eq!(
            (d.overview, d.age_rating, d.episode_name),
            (None, None, None)
        );
    }
}
