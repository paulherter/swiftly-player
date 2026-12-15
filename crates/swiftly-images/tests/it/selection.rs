//! `ImageSelectionTests.swift` (11) and `PlexImageTests.swift` (11).

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use swiftly_images::{ImageAddress, ImageKind, ImageMetric, ImageSelection, image_key};
use swiftly_jellyfin::{ServerKind, without_secret};
use swiftly_model::Item;
use swiftly_plex::{PlexMapper, PlexMetadata};
use url::Url;

fn jellyfin() -> ImageAddress {
    ImageAddress::new(
        Url::parse("https://tv.example.de").expect("url"),
        Some("abc".into()),
        ServerKind::Jellyfin,
    )
}

fn item(json: &str) -> Item {
    serde_json::from_str(json).expect("item json")
}

/// An episode that names its series but not the series' poster tag (the same cause as a film without a `Primary`
/// tag: a catalog plugin, an endpoint that leaves the field out) still gets the series poster, untagged. Its own
/// image is a 16:9 still, so it must not win over the series poster.
#[test]
fn episode_without_series_poster_tag_gets_the_untagged_series_poster() {
    for json in [
        r#"{"Id":"e1","Name":"Folge","Type":"Episode","SeriesId":"s1"}"#,
        r#"{"Id":"e1","Name":"Folge","Type":"Episode","SeriesId":"s1","ImageTags":{"Primary":"still"}}"#,
    ] {
        let url = ImageSelection::portrait(&item(json), &jellyfin(), 480).expect("poster");
        assert!(url.path().contains("/Items/s1/Images/Primary"), "{url}");
        let q = url.query().unwrap_or_default();
        assert!(q.contains("maxHeight=480") && !q.contains("tag="), "{url}");
    }
    // The tag goes in when the server names it, and an episode without a series stays without a guess.
    let tagged = item(
        r#"{"Id":"e1","Name":"Folge","Type":"Episode","SeriesId":"s1","SeriesPrimaryImageTag":"sp"}"#,
    );
    let url = ImageSelection::portrait(&tagged, &jellyfin(), 480).expect("poster");
    assert!(
        url.path().contains("/Items/s1/") && url.query().unwrap_or_default().contains("tag=sp")
    );
    // An episode without a series has only its own image (jellyfin-web shows it too).
    let orphan = item(r#"{"Id":"e1","Name":"Folge","Type":"Episode"}"#);
    let own = ImageSelection::portrait(&orphan, &jellyfin(), 480).expect("own image");
    assert!(own.path().contains("/Items/e1/Images/Primary"), "{own}");
}

/// The head of a page never gets a guessed address: a title with no image at all (nothing tagged) shows the page's
/// placeholder, not a picture the server answers with 404. A poster the item names by a tag still serves as head.
#[test]
fn header_fallback_has_no_guess_for_a_title_without_any_image() {
    let a = jellyfin();
    for json in [
        r#"{"Id":"m1","Name":"F","Type":"Movie"}"#,
        r#"{"Id":"m1","Name":"F","Type":"Movie","ImageTags":{}}"#,
        r#"{"Id":"s1","Name":"S","Type":"Series"}"#,
        r#"{"Id":"e1","Name":"E","Type":"Episode","SeriesId":"s1"}"#,
    ] {
        let title = item(json);
        assert_eq!(
            ImageSelection::header_with_fallback(&title, None, &a, 1200),
            None,
            "{json}"
        );
    }
    let tagged = item(r#"{"Id":"m1","Name":"F","Type":"Movie","ImageTags":{"Primary":"pp"}}"#);
    let url = ImageSelection::header_with_fallback(&tagged, None, &a, 1200).expect("poster");
    assert!(url.query().unwrap_or_default().contains("tag=pp"));
}

// MARK: Landscape: the chain

#[test]
fn series_background_first() {
    let episode = item(
        r#"{"Id":"f1","Name":"Folge","SeriesId":"s1",
         "ParentBackdropItemId":"s1","ParentBackdropImageTags":["bd"],
         "ImageTags":{"Primary":"pp","Thumb":"tt"}}"#,
    );
    let hit = ImageSelection::landscape(&episode, &jellyfin(), 600).expect("hit");
    assert_eq!(hit.source, "Serienhintergrund");
    assert!(hit.url.path().contains("/Items/s1/Images/Backdrop"));
}

#[test]
fn own_background() {
    let film = item(r#"{"Id":"m1","Name":"Film","BackdropImageTags":["bd"]}"#);
    let hit = ImageSelection::landscape(&film, &jellyfin(), 600).expect("hit");
    assert_eq!(hit.source, "eigener Hintergrund");
    assert!(hit.url.path().contains("/Items/m1/Images/Backdrop"));
}

#[test]
fn episodes_still_image_last() {
    let episode =
        item(r#"{"Id":"f1","Name":"Folge","SeriesId":"s1","ImageTags":{"Primary":"pp"}}"#);
    let hit = ImageSelection::landscape(&episode, &jellyfin(), 600).expect("hit");
    assert_eq!(hit.source, "Folgenstandbild");
}

#[test]
fn film_without_background_stays_empty() {
    // Step 5 applies to episodes only: a movie poster in a 16:9 tile looks worse than nothing.
    let film = item(r#"{"Id":"m1","Name":"Film","ImageTags":{"Primary":"pp"}}"#);
    assert_eq!(ImageSelection::landscape(&film, &jellyfin(), 600), None);
}

#[test]
fn without_mark_skipped() {
    // Without a tag the image does not exist, and a guessed address looks like an empty tile.
    let episode = item(
        r#"{"Id":"f1","Name":"Folge","SeriesId":"s1","ParentBackdropItemId":"s1",
         "ImageTags":{"Thumb":"tt"}}"#,
    );
    let hit = ImageSelection::landscape(&episode, &jellyfin(), 600).expect("hit");
    assert_eq!(hit.source, "eigene Vorschau");
}

#[test]
fn nothing_there_means_nothing() {
    let empty = item(r#"{"Id":"x","Name":"Leer"}"#);
    assert_eq!(ImageSelection::landscape(&empty, &jellyfin(), 600), None);
}

// MARK: Portrait

#[test]
fn episode_shows_series_poster() {
    let episode = item(
        r#"{"Id":"f1","Name":"Folge","SeriesId":"s1","SeriesPrimaryImageTag":"sp",
         "ImageTags":{"Primary":"pp"}}"#,
    );
    let url = ImageSelection::portrait(&episode, &jellyfin(), 480).expect("url");
    assert!(url.path().contains("/Items/s1/Images/Primary"));
}

#[test]
fn episode_image_in_lists_shows_the_episodes_own_image() {
    let with_tag = item(
        r#"{"Id":"f1","Name":"Folge","Type":"Episode","SeriesId":"s1","SeriesPrimaryImageTag":"sp",
         "ImageTags":{"Primary":"pp"}}"#,
    );
    let url = ImageSelection::portrait_with_episode_image(&with_tag, &jellyfin(), 480, true)
        .expect("url");
    assert!(url.path().contains("/Items/f1/Images/Primary"));
    // Switch off: the series poster, as before.
    let url = ImageSelection::portrait_with_episode_image(&with_tag, &jellyfin(), 480, false)
        .expect("url");
    assert!(url.path().contains("/Items/s1/Images/Primary"));
    // Switch on, but the episode has no image of its own: the existing fallback.
    let bare = item(
        r#"{"Id":"f1","Name":"Folge","Type":"Episode","SeriesId":"s1","SeriesPrimaryImageTag":"sp"}"#,
    );
    let url =
        ImageSelection::portrait_with_episode_image(&bare, &jellyfin(), 480, true).expect("url");
    assert!(url.path().contains("/Items/s1/Images/Primary"));
    // A film is not touched by the switch.
    let film = item(r#"{"Id":"m1","Name":"Film","Type":"Movie","ImageTags":{"Primary":"pp"}}"#);
    let url =
        ImageSelection::portrait_with_episode_image(&film, &jellyfin(), 480, true).expect("url");
    assert!(url.path().contains("/Items/m1/Images/Primary"));
}

#[test]
fn episode_without_series_mark() {
    let episode =
        item(r#"{"Id":"f1","Name":"Folge","SeriesId":"s1","ImageTags":{"Primary":"pp"}}"#);
    let url = ImageSelection::portrait(&episode, &jellyfin(), 480).expect("url");
    assert!(url.path().contains("/Items/f1/Images/Primary"));
}

#[test]
fn film_poster() {
    let film = item(r#"{"Id":"m1","Name":"Film","ImageTags":{"Primary":"pp"}}"#);
    let url = ImageSelection::portrait(&film, &jellyfin(), 480).expect("url");
    assert!(url.path().contains("/Items/m1/Images/Primary"));
}

/// A title from a catalog plugin on an endpoint that names no `Primary` tag (Gelato-like): the poster address
/// is still built, untagged, and it is the same one the library grid gets for the same item.
#[test]
fn poster_without_primary_tag_is_untagged_not_missing() {
    for json in [
        r#"{"Id":"m1","Name":"Last Holiday","Type":"Movie"}"#,
        r#"{"Id":"m1","Name":"Last Holiday","Type":"Movie","ImageTags":{}}"#,
        r#"{"Id":"m1","Name":"Last Holiday","Type":"Movie","ImageTags":{"Backdrop":"b"}}"#,
    ] {
        let url = ImageSelection::portrait(&item(json), &jellyfin(), 480).expect("poster");
        assert!(url.path().contains("/Items/m1/Images/Primary"), "{url}");
        let q = url.query().unwrap_or_default();
        assert!(q.contains("maxHeight=480") && !q.contains("tag="), "{url}");
    }
    let series = item(r#"{"Id":"s1","Name":"S","Type":"Series"}"#);
    assert!(ImageSelection::portrait(&series, &jellyfin(), 480).is_some());
    // The tag still goes in when the server names it.
    let tagged = item(r#"{"Id":"m1","Name":"F","Type":"Movie","ImageTags":{"Primary":"pp"}}"#);
    let url = ImageSelection::portrait(&tagged, &jellyfin(), 480).expect("poster");
    assert!(url.query().unwrap_or_default().contains("tag=pp"));
    // No guess for an item that names no type at all (every Jellyfin item has one; the other types: see
    // `only_media_items_get_the_untagged_primary_guess`).
    assert_eq!(
        ImageSelection::portrait(&item(r#"{"Id":"x","Name":"X"}"#), &jellyfin(), 480),
        None
    );
}

/// ub-thumbs2: a genre (or any other) answer can hold items of every type the server has. jellyfin-web builds the
/// card address from the tag only (`src/components/cardbuilder/cardBuilder.js:328`, `getCardImageUrl`), so a DTO that
/// leaves `ImageTags` out has no picture there; this core still asks for the untagged address (the tag only keeps
/// caches honest), but only for media types that normally carry a `Primary`. Folders, views, people and genres often
/// have none (a 404), so they get no guess and the tile shows its placeholder.
#[test]
fn only_media_items_get_the_untagged_primary_guess() {
    for kind in [
        "Movie",
        "Series",
        "Season",
        "Episode",
        "Video",
        "MusicVideo",
        "BoxSet",
        "Trailer",
        "Playlist",
        "MusicAlbum",
        "MusicArtist",
        "Audio",
        "AudioBook",
        "Book",
        "Photo",
        "PhotoAlbum",
        "Program",
        "LiveTvChannel",
    ] {
        let json = format!(r#"{{"Id":"i1","Name":"N","Type":"{kind}"}}"#);
        let url = ImageSelection::portrait(&item(&json), &jellyfin(), 480)
            .unwrap_or_else(|| panic!("{kind} without ImageTags got no poster address"));
        assert!(
            url.path().contains("/Items/i1/Images/Primary"),
            "{kind}: {url}"
        );
        assert!(
            !url.query().unwrap_or_default().contains("tag="),
            "{kind}: {url}"
        );
    }
    for kind in ["Folder", "CollectionFolder", "UserView", "Person", "Genre"] {
        let json = format!(r#"{{"Id":"i1","Name":"N","Type":"{kind}"}}"#);
        assert_eq!(
            ImageSelection::portrait(&item(&json), &jellyfin(), 480),
            None,
            "{kind} must show the placeholder, not a guessed address"
        );
    }
}

/// ub-thumbs2: when the server names no `Primary` tag but does name another picture, jellyfin-web falls back in this
/// order (`cardBuilder.js:372-387`): the item's own Backdrop, its own Thumb, the parent's Thumb, the parent's Backdrop.
/// A named picture beats a guessed one (the guess may be a 404).
#[test]
fn a_named_thumb_or_backdrop_beats_the_guess_when_there_is_no_primary_tag() {
    let cases = [
        (
            r#""BackdropImageTags":["bb"]"#,
            "/Items/i1/Images/Backdrop",
            "tag=bb",
        ),
        (
            r#""ImageTags":{"Thumb":"tt"}"#,
            "/Items/i1/Images/Thumb",
            "tag=tt",
        ),
        (
            r#""ParentThumbItemId":"p1","ParentThumbImageTag":"pt""#,
            "/Items/p1/Images/Thumb",
            "tag=pt",
        ),
        (
            r#""ParentBackdropItemId":"p1","ParentBackdropImageTags":["pb"]"#,
            "/Items/p1/Images/Backdrop",
            "tag=pb",
        ),
    ];
    for (extra, path, tag) in cases {
        let json = format!(r#"{{"Id":"i1","Name":"N","Type":"Movie",{extra}}}"#);
        let url = ImageSelection::portrait(&item(&json), &jellyfin(), 480).expect(extra);
        assert!(url.path().contains(path), "{extra}: {url}");
        assert!(
            url.query().unwrap_or_default().contains(tag),
            "{extra}: {url}"
        );
    }
    // The poster itself still wins over all of them.
    let both = item(
        r#"{"Id":"i1","Name":"N","Type":"Movie","ImageTags":{"Primary":"pp","Thumb":"tt"},"BackdropImageTags":["bb"]}"#,
    );
    let url = ImageSelection::portrait(&both, &jellyfin(), 480).expect("poster");
    assert!(
        url.path().contains("/Images/Primary")
            && url.query().unwrap_or_default().contains("tag=pp")
    );
}

// MARK: Watched fraction

#[test]
fn no_bar_for_zero() {
    let unwatched = item(r#"{"Id":"x","Name":"X","UserData":{"PlayedPercentage":0}}"#);
    assert_eq!(unwatched.watched_share(), None);
}

#[test]
fn share_out_of_percent() {
    let half = item(r#"{"Id":"x","Name":"X","UserData":{"PlayedPercentage":42.5}}"#);
    assert_eq!(half.watched_share(), Some(0.425));
}

// MARK: The rest of the rules (header, logo), no Swift test existed

#[test]
fn header_chain_and_fallback() {
    let series = item(r#"{"Id":"s1","Name":"S","Type":"Series","ImageTags":{"Primary":"pp"}}"#);
    let episode =
        item(r#"{"Id":"f1","Name":"F","SeriesId":"s1","ParentBackdropImageTags":["bd"]}"#);
    let a = jellyfin();
    assert_eq!(ImageSelection::header(&series, &a, 1200), None);
    // No head image: the next episode's landscape image, else the poster at head size.
    let via_episode = ImageSelection::header_with_fallback(&series, Some(&episode), &a, 1200)
        .expect("episode image");
    assert!(via_episode.path().contains("/Items/s1/Images/Backdrop"));
    assert!(
        via_episode
            .query()
            .unwrap_or_default()
            .contains("maxWidth=1200")
    );
    let poster = ImageSelection::header_with_fallback(&series, None, &a, 1200).expect("poster");
    assert!(
        poster
            .query()
            .unwrap_or_default()
            .contains("maxHeight=1200")
    );
    // The episode's header is the series' backdrop.
    let url = ImageSelection::header(&episode, &a, 1200).expect("header");
    assert!(url.path().contains("/Items/s1/Images/Backdrop"));
}

#[test]
fn logo_of_episode_is_the_series() {
    let episode = item(r#"{"Id":"f1","Name":"F","SeriesId":"s1","ParentLogoImageTag":"lg"}"#);
    let url = ImageSelection::logo(&episode, &jellyfin(), 240).expect("logo");
    assert!(url.path().contains("/Items/s1/Images/Logo"));
    let film = item(r#"{"Id":"m1","Name":"F","ImageTags":{"Logo":"x"}}"#);
    let url = ImageSelection::logo(&film, &jellyfin(), 240).expect("logo");
    assert!(
        url.as_str()
            .contains("/Items/m1/Images/Logo?tag=x&maxHeight=240")
    );
    assert_eq!(
        ImageSelection::logo(&item(r#"{"Id":"z","Name":"Z"}"#), &jellyfin(), 240),
        None
    );
}

// MARK: PlexImageTests

fn base() -> Url {
    Url::parse("https://plex.example.de:32400").expect("url")
}

fn plex(token: &str) -> ImageAddress {
    ImageAddress::new(base(), Some(token.into()), ServerKind::Plex)
}

fn query(url: Option<&Url>) -> HashMap<String, String> {
    url.map(|u| {
        u.query_pairs()
            .map(|(n, v)| (n.into_owned(), v.into_owned()))
            .collect()
    })
    .unwrap_or_default()
}

#[test]
fn plex_poster() {
    let url = plex("TOK")
        .construct(
            "5",
            ImageKind::Poster,
            Some("/library/metadata/5/thumb/1700"),
            ImageMetric::AtMostHigh(450),
        )
        .expect("url");
    assert_eq!(url.path(), "/photo/:/transcode");
    let q = query(Some(&url));
    assert_eq!(q["url"], "/library/metadata/5/thumb/1700");
    assert_eq!(q["height"], "450");
    assert!(q.contains_key("width"));
    assert_eq!(q["upscale"], "0");
    assert_eq!(q["X-Plex-Token"], "TOK");
}

#[test]
fn plex_background() {
    let url = plex("TOK").construct(
        "5",
        ImageKind::Background,
        Some("/library/metadata/5/art/9"),
        ImageMetric::AtMostWide(1280),
    );
    let q = query(url.as_ref());
    assert_eq!(q["width"], "1280");
    assert!(q.contains_key("height"));
}

#[test]
fn plex_fallback() {
    let a = plex("TOK");
    let thumb = a.construct("5", ImageKind::Poster, None, ImageMetric::AtMostHigh(300));
    assert_eq!(query(thumb.as_ref())["url"], "/library/metadata/5/thumb");
    let art = a.construct(
        "5",
        ImageKind::Background,
        None,
        ImageMetric::AtMostWide(300),
    );
    assert_eq!(query(art.as_ref())["url"], "/library/metadata/5/art");
    assert_eq!(
        a.construct("5", ImageKind::Logo, None, ImageMetric::AtMostWide(300)),
        None
    );
}

#[test]
fn plex_absolute() {
    let full = "https://metadata-static.plex.tv/a.jpg";
    let url = plex("TOK").construct(
        "5",
        ImageKind::Poster,
        Some(full),
        ImageMetric::AtMostHigh(300),
    );
    assert_eq!(url.expect("url").as_str(), full);
}

#[test]
fn plex_user_and_key() {
    let a = plex("TOK");
    assert_eq!(a.user("x", None, 64), None);
    let mark = Some("/library/metadata/5/thumb/1");
    let url_a = a
        .construct("5", ImageKind::Poster, mark, ImageMetric::AtMostHigh(300))
        .expect("a");
    let url_b = plex("OTHER")
        .construct("5", ImageKind::Poster, mark, ImageMetric::AtMostHigh(300))
        .expect("b");
    assert!(!image_key(&url_a).contains("TOK"));
    assert_eq!(image_key(&url_a), image_key(&url_b));
    assert!(!without_secret(&url_a).contains("TOK"));
}

// MARK: Continue watching tile: always landscape

fn mapped(body: &str) -> Item {
    let json = format!("{{{body}}}");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    let metadata = PlexMetadata::parse(&value).expect("metadata");
    PlexMapper::new().item(&metadata)
}

fn pick(item: &Item) -> swiftly_images::Landscape {
    ImageSelection::landscape(item, &plex("TOK"), 640).expect("pick")
}

#[test]
fn plex_landscape_box() {
    let film = mapped(
        r#""ratingKey":"7","type":"movie","title":"F","thumb":"/library/metadata/7/thumb/1","art":"/library/metadata/7/art/2""#,
    );
    let q = query(Some(&pick(&film).url));
    assert_eq!(q["url"], "/library/metadata/7/art/2");
    assert_eq!(q["width"], "640");
    assert_eq!(q["height"], "360");
    assert_eq!(q["minSize"], "1");
}

#[test]
fn plex_film_without_background() {
    let film = mapped(
        r#""ratingKey":"7","type":"movie","title":"F","thumb":"/library/metadata/7/thumb/1""#,
    );
    let q = query(Some(&pick(&film).url));
    assert_eq!(q["url"], "/library/metadata/7/thumb/1");
    assert!(q["height"] == "360" && q["width"] == "640" && q["minSize"] == "1");
}

#[test]
fn plex_episode_without_landscape() {
    let folge = mapped(
        r#""ratingKey":"20","type":"episode","title":"E","grandparentRatingKey":"3","grandparentTitle":"S","grandparentThumb":"/library/metadata/3/thumb/5""#,
    );
    let q = query(Some(&pick(&folge).url));
    assert_eq!(q["url"], "/library/metadata/3/thumb/5");
    assert!(q["height"] == "360" && q["minSize"] == "1");
}

#[test]
fn plex_nothing_known() {
    let folge =
        mapped(r#""ratingKey":"20","type":"episode","title":"E","grandparentRatingKey":"3""#);
    let hit = pick(&folge);
    assert_eq!(hit.source, "Hintergrund ohne Pfad");
    let q = query(Some(&hit.url));
    assert_eq!(q["url"], "/library/metadata/3/art");
    assert!(q["height"] == "360" && q["minSize"] == "1");
}

#[test]
fn plex_series_art_first() {
    let folge = mapped(
        r#""ratingKey":"20","type":"episode","title":"E","thumb":"/library/metadata/20/thumb/1","grandparentRatingKey":"3","grandparentArt":"/library/metadata/3/art/9","grandparentThumb":"/library/metadata/3/thumb/5""#,
    );
    let q = query(Some(&pick(&folge).url));
    assert_eq!(q["url"], "/library/metadata/3/art/9");
    assert_eq!(q["minSize"], "1");
}

#[test]
fn jellyfin_untouched() {
    let other = ImageAddress::new(base(), Some("T".into()), ServerKind::Jellyfin);
    let film = Item {
        id: "1".into(),
        name: "x".into(),
        type_: Some("Movie".into()),
        backdrop_image_tags: Some(vec!["b".into()]),
        image_tags: None::<HashMap<String, String>>,
        ..Item::default()
    };
    let url = ImageSelection::landscape(&film, &other, 640)
        .expect("pick")
        .url;
    assert!(url.as_str().contains("maxWidth=640"));
    assert!(!url.as_str().contains("minSize"));
}

#[test]
fn episode_image_switch_with_missing_images_never_breaks_the_fallback() {
    for json in [
        r#"{"Id":"e1","Name":"F","Type":"Episode"}"#,
        r#"{"Id":"e1","Name":"F","Type":"Episode","ImageTags":{}}"#,
        r#"{"Id":"e1","Name":"F","Type":"Episode","SeriesId":"s1","ImageTags":{"Thumb":"t"}}"#,
    ] {
        let ep = item(json);
        let on = ImageSelection::portrait_with_episode_image(&ep, &jellyfin(), 480, true);
        let off = ImageSelection::portrait_with_episode_image(&ep, &jellyfin(), 480, false);
        // No own Primary tag: the switch changes nothing.
        assert_eq!(on, off, "{json}");
        if let Some(u) = on {
            assert!(
                !u.path().contains("/Items/e1/Images/Primary") || !json.contains("SeriesId"),
                "{json}"
            );
        }
    }
    // Series poster missing, own image present: on shows the own image, off does not invent a tagged one.
    let ep = item(
        r#"{"Id":"e1","Name":"F","Type":"Episode","SeriesId":"s1","ImageTags":{"Primary":"pp"}}"#,
    );
    let on = ImageSelection::portrait_with_episode_image(&ep, &jellyfin(), 480, true).expect("url");
    assert!(on.path().contains("/Items/e1/Images/Primary"));
    let off =
        ImageSelection::portrait_with_episode_image(&ep, &jellyfin(), 480, false).expect("url");
    assert!(off.path().contains("/Items/s1/Images/Primary"));
}

#[test]
fn collection_without_images_has_no_landscape_and_with_backdrop_uses_it() {
    let bare = item(r#"{"Id":"c1","Name":"Sammlung","Type":"BoxSet"}"#);
    assert_eq!(ImageSelection::landscape(&bare, &jellyfin(), 600), None);
    let poster_only =
        item(r#"{"Id":"c1","Name":"Sammlung","Type":"BoxSet","ImageTags":{"Primary":"pp"}}"#);
    assert_eq!(
        ImageSelection::landscape(&poster_only, &jellyfin(), 600),
        None
    );
    let with_back =
        item(r#"{"Id":"c1","Name":"Sammlung","Type":"BoxSet","BackdropImageTags":["bb"]}"#);
    let hit = ImageSelection::landscape(&with_back, &jellyfin(), 600).expect("hit");
    assert!(hit.url.path().contains("/Items/c1/Images/Backdrop"));
}
