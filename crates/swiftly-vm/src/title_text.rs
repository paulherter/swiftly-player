//! How a title is labelled on the detail and series pages: `TitleDetails.swift` of JellyfinKit
//! (runtime, resume point, remaining time, the series button) plus the small helpers both pages
//! share (image addresses, the cast tiles).
// l10n:key-fns key with

use swiftly_images::{ImageAddress, ImageKind as Art, ImageMetric, ImageSelection};
use swiftly_jellyfin::JellyfinClient;
use swiftly_l10n::{Arg, Locale, Translator};
use swiftly_model::Item;
use swiftly_net::HttpTransport;
use swiftly_playback::resume_point;

use crate::parts::{ImageKind, ImageRef};

/// Width of the head image in pixels (`AppModel.headerImageURL(for:)`).
pub(crate) const HEADER_WIDTH: i64 = 1200;
const LOGO_HEIGHT: i64 = 200;
const PERSON_HEIGHT: i64 = 220;

/// The words of the detail pages.
pub(crate) struct TitleText {
    translator: Translator,
}

/// "2 Std. 8 Min." or "94 Min." (`runtime(_:)`), for every page that words a runtime.
pub(crate) fn runtime_words(translator: &Translator, seconds: f64) -> String {
    let m = whole(seconds / 60.0);
    if m >= 60 {
        translator.t_args("%lld Std. %lld Min.", &[Arg::Int(m / 60), Arg::Int(m % 60)])
    } else {
        translator.t_args("%lld Min.", &[Arg::Int(m)])
    }
}

/// The runtime as a line, or nothing when it is unknown, zero or under one minute.
pub(crate) fn runtime_line_words(translator: &Translator, seconds: Option<f64>) -> Option<String> {
    let seconds = seconds?;
    swiftly_rules::display_rules::runtime_minutes(Some(seconds))
        .map(|_| runtime_words(translator, seconds))
}

impl TitleText {
    pub(crate) fn new(locale: Locale) -> Self {
        Self {
            translator: Translator::new(locale),
        }
    }

    pub(crate) fn locale(&self) -> Locale {
        self.translator.locale().clone()
    }

    pub(crate) fn key(&self, key: &str) -> String {
        self.translator.t(key)
    }

    /// The word under the bookmark of a title page: the short words of the action row ("Watchlist"), not the menu's
    /// "Add to Watchlist", which has no room there. The same keys as `TitleActionRow.swift` and the Android pages.
    pub(crate) fn watchlist_caption(&self, on: bool) -> String {
        self.key(if on {
            "Gemerkt (Aktionszeile)"
        } else {
            "Merken (Aktionszeile)"
        })
    }

    /// A counted phrase in the plural form the language has for `n` ("1 Staffel", "2 Staffeln").
    pub(crate) fn counted(&self, key: &str, n: i64) -> String {
        self.translator.plural(key, n, &[])
    }

    pub(crate) fn with(&self, key: &str, args: &[Arg]) -> String {
        self.translator.t_args(key, args)
    }

    /// The runtime as a line, or nothing when it is unknown, zero or under one minute
    /// (`swiftly_rules::display_rules::runtime_minutes`). Every runtime on a page goes through here.
    pub(crate) fn runtime_line(&self, seconds: Option<f64>) -> Option<String> {
        runtime_line_words(&self.translator, seconds)
    }

    /// The text of the resume button (`timeText(_:)`).
    pub(crate) fn time_text(&self, seconds: f64) -> String {
        let total = whole(seconds);
        let (h, m) = (total / 3600, (total % 3600) / 60);
        if h > 0 {
            self.with("%lld Std. %lld Min.", &[Arg::Int(h), Arg::Int(m)])
        } else {
            self.with("%lld Min.", &[Arg::Int(m)])
        }
    }

    /// Year, runtime and genre in one line (`Item.secondaryLine`). Series have no runtime of
    /// their own (the server delivers 0), so only a positive one counts.
    pub(crate) fn secondary_line(&self, item: &Item) -> String {
        swiftly_rules::info_line::secondary_line(
            item.production_year,
            self.runtime_line(item.runtime_seconds()).as_deref(),
            item.genres.as_deref().unwrap_or(&[]),
        )
    }

    /// The facts line of a series: year, seasons and genres (`SeriesVm`'s head line). The seasons word comes from the
    /// caller: the series page names a single loaded season, a tile only knows the count.
    pub(crate) fn series_line(
        &self,
        year: Option<i64>,
        seasons: Option<&str>,
        genres: &[String],
    ) -> String {
        swiftly_rules::info_line::secondary_line(year, seasons, genres)
    }

    /// The facts line a title's own page opens with: the series line for a series (the season count from the
    /// list answer), else year · runtime · genres. Start's hero shows exactly these words, so title and facts stand
    /// in the same place before and after a tile is opened.
    pub(crate) fn page_line(&self, item: &Item) -> String {
        if item.type_.as_deref() == Some("Series") {
            // Counted, not plain: "1 Staffel", never "1 Staffeln".
            let seasons = item
                .child_count
                .map(|n| self.translator.plural("%lld Staffeln", n, &[]));
            self.series_line(
                item.production_year,
                seasons.as_deref(),
                item.genres.as_deref().unwrap_or(&[]),
            )
        } else {
            self.secondary_line(item)
        }
    }

    /// "Noch 12 Min." or nothing (`Item.remainingTimeText`).
    pub(crate) fn remaining(&self, item: &Item) -> Option<String> {
        let total = item.runtime_seconds().filter(|t| *t > 0.0)?;
        let since = resume_from(item)?;
        let minutes = whole(((total - since) / 60.0).ceil()).max(1);
        Some(crate::live_texts::remaining_words(
            &self.translator,
            minutes,
            true,
        ))
    }

    /// The line under the Play button: the remaining time of a started title, else its runtime ("1 Std. 52 Min."),
    /// so the reserved slot is never empty. Nothing only while the runtime is not known yet.
    pub(crate) fn resume_slot(&self, item: &Item) -> Option<String> {
        self.remaining(item)
            .or_else(|| self.runtime_line(item.runtime_seconds()))
    }

    /// The label of the main button of a series page (`Item.seriesButton`).
    pub(crate) fn series_button(&self, episode: Option<&Item>, loads: bool) -> String {
        let Some(episode) = episode else {
            return self.key(if loads { "Lädt…" } else { "Keine Folgen" });
        };
        let code = episode
            .episode_code_with(&crate::tile::Words::new(self.translator.locale().clone()))
            .unwrap_or_else(|| episode.name.clone());
        let begun = episode
            .user_data
            .as_ref()
            .and_then(|d| d.playback_position_ticks)
            .unwrap_or(0)
            > 0;
        self.with(
            if begun {
                "Fortsetzen %@"
            } else {
                "Abspielen %@"
            },
            &[Arg::Str(code)],
        )
    }
}

/// A whole number from a float, clamped (`Int(capped:)`); not a number gives 0.
fn whole(value: f64) -> i64 {
    if value.is_finite() {
        value.clamp(0.0, 1_000_000_000.0) as i64
    } else {
        0
    }
}

/// The second playback resumes at, or nothing (`Item.resumeFrom`).
pub(crate) fn resume_from(item: &Item) -> Option<f64> {
    resume_point::since(
        item.user_data
            .as_ref()
            .and_then(|d| d.playback_position_ticks)
            .map(|t| t as f64 / 10_000_000.0),
        item.run_time_ticks.map(|t| t as f64 / 10_000_000.0),
    )
}

/// How far the title is watched, 0 to 1, only when started (`playedPercentage > 0`).
pub(crate) fn progress(item: &Item) -> Option<f32> {
    item.watched_share().map(|s| s.clamp(0.0, 1.0) as f32)
}

/// The address builder of a signed-in client.
pub(crate) fn addresses<T: HttpTransport>(client: &JellyfinClient<T>) -> Option<ImageAddress> {
    client.current_session().map(|s| {
        ImageAddress::new(
            client.base_url().clone(),
            Some(s.access_token),
            client.server_kind(),
        )
    })
}

/// The head image (`AppModel.headerImageURL(for:)`); `episode` is the one that plays next
/// on a series page.
pub(crate) fn header_image(
    item: &Item,
    episode: Option<&Item>,
    addresses: &ImageAddress,
) -> Option<ImageRef> {
    ImageSelection::header_with_fallback(item, episode, addresses, HEADER_WIDTH).map(|url| {
        ImageRef {
            address: url.into(),
            kind: ImageKind::Backdrop,
            wanted_width: 1200,
            wanted_height: 675,
        }
    })
}

/// [`header_image`] for a page whose own title answer may still be on its way: until it arrived, only a picture the seed
/// names as a head picture (a backdrop or a thumbnail) counts. A seed built from a tile names none, and the poster
/// fallback would stand in the head's landscape frame as if it were the title's picture (a portrait poster cropped to
/// the middle) until the real backdrop replaced it; the page keeps the tile picture or the BlurHash in the final frame
/// instead (`tile_images`, `image_blur_hash`) and the fallback applies once the title has answered.
pub(crate) fn header_image_waiting(
    item: &Item,
    episode: Option<&Item>,
    addresses: &ImageAddress,
    answered: bool,
) -> Option<ImageRef> {
    if !answered && !head_known_while_waiting(item, episode, addresses) {
        return None;
    }
    header_image(item, episode, addresses)
}

/// Whether the head picture may be named before the title answered: the seed names a head picture (a backdrop or a
/// thumbnail), or it is a series without one whose next episode is known (the stored shape of an earlier visit) with a
/// landscape still. That still is what the answered page shows in the head, already landscape, so naming it early
/// costs nothing and lets the picture load while the page opens; only the poster fallback waits for the answer.
pub(crate) fn head_known_while_waiting(
    item: &Item,
    episode: Option<&Item>,
    addresses: &ImageAddress,
) -> bool {
    ImageSelection::header(item, addresses, HEADER_WIDTH).is_some()
        || (item.type_.as_deref() == Some("Series")
            && episode
                .is_some_and(|e| ImageSelection::landscape(e, addresses, HEADER_WIDTH).is_some()))
}

/// The BlurHash of the head picture the title would show: its backdrop, else its thumbnail, else its poster. `None`
/// while the answer carries no hashes (a list answer that did not ask for the picture types).
pub(crate) fn header_blur_hash(item: &Item) -> Option<String> {
    let hashes = item.image_blur_hashes.as_ref()?;
    let backdrop = item
        .backdrop_image_tags
        .as_ref()
        .and_then(|tags| tags.first())
        .and_then(|tag| hashes.get("Backdrop")?.get(tag));
    let of_type = |kind: &str| {
        let tag = item.image_tags.as_ref()?.get(kind)?;
        hashes.get(kind)?.get(tag)
    };
    backdrop
        .or_else(|| of_type("Thumb"))
        .or_else(|| of_type("Primary"))
        .cloned()
}

/// The BlurHash that belongs to the picture [`header_image_waiting`] names: a series without a backdrop and a thumbnail
/// shows its next episode's still, so the page takes its colour from that still and not from the poster, which is not
/// on the page. Without a hash of the still the title's own stays.
pub(crate) fn header_blur_hash_with_fallback(
    item: &Item,
    episode: Option<&Item>,
    addresses: Option<&ImageAddress>,
) -> Option<String> {
    let own_head =
        addresses.is_some_and(|a| ImageSelection::header(item, a, HEADER_WIDTH).is_some());
    if !own_head
        && item.type_.as_deref() == Some("Series")
        && let Some(hash) = episode.and_then(still_blur_hash)
    {
        return Some(hash);
    }
    header_blur_hash(item)
}

/// The BlurHash of an item's own primary picture (an episode's still).
pub(crate) fn still_blur_hash(item: &Item) -> Option<String> {
    let tag = item.image_tags.as_ref()?.get("Primary")?;
    item.image_blur_hashes
        .as_ref()?
        .get("Primary")?
        .get(tag)
        .cloned()
}

/// The logo for the title mark.
pub(crate) fn logo_image(item: &Item, addresses: &ImageAddress) -> Option<ImageRef> {
    ImageSelection::logo(item, addresses, LOGO_HEIGHT).map(|url| ImageRef {
        address: url.into(),
        kind: ImageKind::Poster,
        wanted_width: 400,
        wanted_height: 200,
    })
}

/// A cast member's portrait.
pub(crate) fn person_image(
    id: &str,
    mark: Option<&str>,
    addresses: &ImageAddress,
) -> Option<ImageRef> {
    mark?;
    addresses
        .construct(
            id,
            Art::Poster,
            mark,
            ImageMetric::AtMostHigh(PERSON_HEIGHT),
        )
        .map(|url| ImageRef {
            address: url.into(),
            kind: ImageKind::Poster,
            wanted_width: 147,
            wanted_height: 220,
        })
}

/// Titles without double entries (`ListRules.withoutDouble`).
pub(crate) fn without_double(items: &[Item]) -> Vec<Item> {
    swiftly_library::ListRules::without_double(items)
}

/// What `JellyfinClient.similar(itemID:toward:)` does with the raw answer: drop the title itself
/// and merge titles that live in two libraries, at most `limit`.
pub(crate) fn similar_cleaned(raw: &[Item], own: &Item, limit: usize) -> Vec<Item> {
    let own_key = swiftly_library::ListRules::title_key(own);
    let rest: Vec<Item> = raw
        .iter()
        .filter(|i| i.id != own.id && swiftly_library::ListRules::title_key(i) != own_key)
        .cloned()
        .collect();
    swiftly_library::ListRules::je_title_in_times(&rest, limit)
}

/// A user's profile picture, `edge` pixels wide (the "Gesehen von" avatars, the viewer on a stream card).
pub(crate) fn user_image(
    user_id: &str,
    tag: &str,
    addresses: &ImageAddress,
    edge: u32,
) -> Option<ImageRef> {
    addresses
        .user(user_id, Some(tag), i64::from(edge))
        .map(|url| ImageRef {
            address: url.into(),
            kind: ImageKind::Poster,
            wanted_width: edge,
            wanted_height: edge,
        })
}

/// "1 Std. 5 Min." / "42 Min.": the position in the takeover offer (`timeText` of the old core).
pub fn minutes_text(locale: Locale, seconds: f64) -> String {
    TitleText::new(locale).time_text(seconds)
}

/// What the player shows over the picture at the top left (`PlayerScreen.titleLine`, `metaText`): for an episode the
/// series and "Staffel 1 · Folge 3", for anything else the title and year, runtime and genre. The second line may be empty.
pub fn player_head(locale: Locale, item: &Item) -> (String, String) {
    let text = TitleText::new(locale);
    let episode = item.type_.as_deref() == Some("Episode");
    let title = match item.series_name.as_deref() {
        Some(series) if episode && !series.is_empty() => series.to_string(),
        _ => item.name.clone(),
    };
    let meta = if episode {
        match (item.parent_index_number, item.index_number) {
            (Some(season), Some(number)) => text.with(
                "Staffel %lld · Folge %lld",
                &[Arg::Int(season), Arg::Int(number)],
            ),
            _ => item.context_line().unwrap_or_default(),
        }
    } else {
        text.secondary_line(item)
    };
    (title, meta)
}

/// The code a card names an episode by (`episode.episodeCode`: "S1 · F4"), `None` without both numbers.
pub fn episode_code(locale: Locale, item: &Item) -> Option<String> {
    item.episode_code_with(&crate::tile::Words::new(locale))
}

#[cfg(test)]
mod player_head_tests {
    use super::*;

    fn item(json: &str) -> Item {
        serde_json::from_str(json).expect("item")
    }

    #[test]
    fn an_episode_shows_its_series_and_the_season_line() {
        let ep = item(
            r#"{"Id":"1","Name":"Pilot","Type":"Episode","SeriesName":"Show","ParentIndexNumber":1,"IndexNumber":3}"#,
        );
        assert_eq!(
            player_head(Locale::parse("de"), &ep),
            ("Show".into(), "Staffel 1 · Folge 3".into())
        );
    }

    #[test]
    fn a_film_shows_year_runtime_and_genre() {
        let film = item(
            r#"{"Id":"2","Name":"Film","Type":"Movie","ProductionYear":1999,"RunTimeTicks":54000000000,"Genres":["Drama","Krimi","Western"]}"#,
        );
        assert_eq!(
            player_head(Locale::parse("de"), &film),
            ("Film".into(), "1999 · 1 Std. 30 Min. · Drama, Krimi".into())
        );
    }

    /// Test clips and unfinished metadata deliver a runtime of a few seconds. It is a number,
    /// but "0 Min." is not information: the line leaves it out, like an unknown one.
    #[test]
    fn a_runtime_under_one_minute_is_left_out_of_the_line() {
        for ticks in ["0", "120000000", "599999999"] {
            let film = item(&format!(
                r#"{{"Id":"2","Name":"Film","Type":"Movie","ProductionYear":2017,"RunTimeTicks":{ticks},"Genres":["Drama"]}}"#
            ));
            assert_eq!(
                player_head(Locale::parse("de"), &film),
                ("Film".into(), "2017 · Drama".into()),
                "ticks {ticks}"
            );
        }
        let film = item(
            r#"{"Id":"2","Name":"Film","Type":"Movie","ProductionYear":2017,"RunTimeTicks":600000000,"Genres":["Drama"]}"#,
        );
        assert_eq!(
            player_head(Locale::parse("de"), &film).1,
            "2017 · 1 Min. · Drama"
        );
    }

    #[test]
    fn the_runtime_line_is_empty_for_unknown_and_sub_minute_values() {
        let text = TitleText::new(Locale::parse("de"));
        assert_eq!(text.runtime_line(None), None);
        assert_eq!(text.runtime_line(Some(0.0)), None);
        assert_eq!(text.runtime_line(Some(-5.0)), None);
        assert_eq!(text.runtime_line(Some(f64::NAN)), None);
        assert_eq!(text.runtime_line(Some(12.0)), None);
        assert_eq!(text.runtime_line(Some(59.9)), None);
        assert_eq!(text.runtime_line(Some(60.0)).as_deref(), Some("1 Min."));
        assert_eq!(
            text.runtime_line(Some(7680.0)).as_deref(),
            Some("2 Std. 8 Min.")
        );
    }

    #[test]
    fn the_time_words_follow_the_language_of_the_app() {
        let item: Item = serde_json::from_str(
            r#"{"Id":"e","Name":"E","Type":"Episode","RunTimeTicks":36000000000,"UserData":{"PlaybackPositionTicks":24600000000}}"#,
        )
        .expect("item");
        let en = TitleText::new(Locale::parse("en"));
        let de = TitleText::new(Locale::parse("de"));
        assert_eq!(en.remaining(&item).as_deref(), Some("19 min left"));
        assert_eq!(de.remaining(&item).as_deref(), Some("Noch 19 Min."));
        assert_eq!(en.runtime_line(Some(7680.0)).as_deref(), Some("2 h 8 min"));
    }
}

#[cfg(test)]
mod header_waiting_tests {
    use super::*;
    use swiftly_jellyfin::ServerKind;

    fn addresses() -> ImageAddress {
        ImageAddress::new(
            "https://example.test".parse().expect("url"),
            Some("t".into()),
            ServerKind::Jellyfin,
        )
    }

    /// A seed built from a tile names no head picture: the poster fallback must not stand in the landscape head
    /// before the title answered (a portrait poster cropped to its middle, then replaced: "huge, distorted, first open").
    #[test]
    fn a_poster_only_seed_has_no_head_picture_until_the_title_answered() {
        let seed: Item = serde_json::from_str(
            r#"{"Id":"s1","Name":"Show","Type":"Series","ImageTags":{"Primary":"p"}}"#,
        )
        .expect("item");
        let a = addresses();
        assert!(header_image_waiting(&seed, None, &a, false).is_none());
        assert!(header_image_waiting(&seed, None, &a, true).is_some());
    }

    #[test]
    fn a_seed_that_names_a_backdrop_shows_it_at_once() {
        let seed: Item = serde_json::from_str(
            r#"{"Id":"s1","Name":"Show","Type":"Series","BackdropImageTags":["b"],"ImageTags":{"Primary":"p"}}"#,
        )
        .expect("item");
        assert!(header_image_waiting(&seed, None, &addresses(), false).is_some());
    }

    /// A series without a backdrop shows its next episode's still once answered; with that episode known from an
    /// earlier visit, the seed names the same still at once (it is landscape, no poster stands in the head).
    #[test]
    fn a_series_seed_without_backdrop_names_the_next_episodes_still() {
        let seed: Item = serde_json::from_str(
            r#"{"Id":"s1","Name":"Show","Type":"Series","ImageTags":{"Primary":"p"}}"#,
        )
        .expect("item");
        let next: Item = serde_json::from_str(
            r#"{"Id":"e1","Name":"One","Type":"Episode","SeriesId":"s1","ImageTags":{"Primary":"pe"}}"#,
        )
        .expect("item");
        let a = addresses();
        let waiting = header_image_waiting(&seed, Some(&next), &a, false).map(|i| i.address);
        assert!(waiting.is_some());
        assert_eq!(
            waiting,
            header_image_waiting(&seed, Some(&next), &a, true).map(|i| i.address)
        );
        assert!(header_image_waiting(&seed, None, &a, false).is_none());
    }

    /// The page colour comes from the picture in the head: the still of the next episode for a series without a
    /// backdrop, the backdrop where there is one, the poster while nothing else is known.
    #[test]
    fn the_blur_hash_belongs_to_the_picture_in_the_head() {
        let item = |json: &str| serde_json::from_str::<Item>(json).expect("item");
        let bare = item(
            r#"{"Id":"s1","Name":"Show","Type":"Series","ImageTags":{"Primary":"p"},"ImageBlurHashes":{"Primary":{"p":"POSTER"}}}"#,
        );
        let rich = item(
            r#"{"Id":"s1","Name":"Show","Type":"Series","BackdropImageTags":["b"],"ImageTags":{"Primary":"p"},"ImageBlurHashes":{"Backdrop":{"b":"BACKDROP"},"Primary":{"p":"POSTER"}}}"#,
        );
        let next = item(
            r#"{"Id":"e1","Name":"One","Type":"Episode","SeriesId":"s1","ImageTags":{"Primary":"pe"},"ImageBlurHashes":{"Primary":{"pe":"STILL"}}}"#,
        );
        let silent = item(
            r#"{"Id":"e1","Name":"One","Type":"Episode","SeriesId":"s1","ImageTags":{"Primary":"pe"}}"#,
        );
        let a = addresses();
        let hash = |s: &Item, e: Option<&Item>| header_blur_hash_with_fallback(s, e, Some(&a));
        assert_eq!(hash(&bare, Some(&next)).as_deref(), Some("STILL"));
        assert_eq!(hash(&rich, Some(&next)).as_deref(), Some("BACKDROP"));
        assert_eq!(hash(&bare, None).as_deref(), Some("POSTER"));
        assert_eq!(hash(&bare, Some(&silent)).as_deref(), Some("POSTER"));
    }
}
