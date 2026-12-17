//! v1 answers mapped to the core models the Jellyfin path produces, so a page cannot tell which
//! API a list came from. Pure functions; the choice of path lives with the caller.

use std::collections::HashMap;

use swiftly_model::{Item, ItemsResponse, NameId, NumberValue, Person, UserItemData};
use swiftly_proto::v1;
use swiftly_proto::v1::play::SearchResults;

use crate::ItemsQuery;

/// 100 ns ticks per millisecond.
const TICKS_PER_MS: i64 = 10_000;

/// The Jellyfin type word of a v1 kind (`None`: a kind this client does not know).
pub fn type_word(kind: v1::ItemKind) -> Option<&'static str> {
    Some(match kind {
        v1::ItemKind::Movie => "Movie",
        // l10n:keep (Jellyfin item, media and stream type words (protocol vocabulary))
        v1::ItemKind::Video => "Video",
        v1::ItemKind::Series => "Series",
        v1::ItemKind::Season => "Season",
        v1::ItemKind::Episode => "Episode",
        v1::ItemKind::Collection => "BoxSet",
        v1::ItemKind::Artist => "MusicArtist",
        v1::ItemKind::Album => "MusicAlbum",
        // l10n:keep (Jellyfin item, media and stream type words (protocol vocabulary))
        v1::ItemKind::Track => "Audio",
        v1::ItemKind::Unknown => return None,
    })
}

/// The v1 kind word (snake_case) of a Jellyfin type word.
pub fn kind_word(type_word: &str) -> Option<&'static str> {
    Some(match type_word {
        "Movie" => "movie",
        "Video" => "video",
        "Series" => "series",
        "Season" => "season",
        "Episode" => "episode",
        "BoxSet" => "collection",
        "MusicArtist" => "artist",
        "MusicAlbum" => "album",
        "Audio" => "track",
        _ => return None,
    })
}

/// Milliseconds since 1970 as the ISO text Jellyfin sends (`2020-01-02T03:04:05.0000000Z`).
pub fn iso_from_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.0000000Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn user_data(d: &v1::UserData, runtime_ms: Option<i64>) -> UserItemData {
    let percent = runtime_ms
        .filter(|r| *r > 0 && d.position_ms > 0)
        .map(|r| (d.position_ms as f64 / r as f64 * 100.0).min(100.0));
    UserItemData {
        playback_position_ticks: Some(d.position_ms * TICKS_PER_MS),
        played: Some(d.played),
        is_favorite: Some(d.is_favorite),
        played_percentage: percent,
        unplayed_item_count: d.unplayed_count.map(i64::from),
        last_played_date: d.last_played_at.map(iso_from_ms),
    }
}

/// One v1 title as the core model, as a list entry carries it. Genres, studios and tracks come
/// with [`item_with_people`] (the detail call fills them); the series name stays empty.
pub fn item(i: &v1::Item) -> Item {
    let mut out = Item::new(i.id.to_string(), i.title.clone(), type_word(i.kind));
    out.sort_name = Some(i.sort_title.clone());
    out.production_year = i.year.map(i64::from);
    out.overview = i.overview.clone();
    out.run_time_ticks = i.runtime_ms.map(|ms| ms * TICKS_PER_MS);
    out.official_rating = i.official_rating.clone();
    out.community_rating = i.community_rating;
    out.index_number = i.episode_number.map(i64::from);
    out.parent_index_number = i.season_number.map(i64::from);
    out.date_created = Some(iso_from_ms(i.added_at));
    out.media_type = match i.kind {
        // l10n:keep (Jellyfin item, media and stream type words (protocol vocabulary))
        v1::ItemKind::Movie | v1::ItemKind::Video | v1::ItemKind::Episode => Some("Video".into()),
        v1::ItemKind::Track => Some("Audio".into()),
        _ => None,
    };
    out.user_data = i.user_data.as_ref().map(|d| user_data(d, i.runtime_ms));
    // A season's or episode's parent is the series or season; Jellyfin names them apart.
    match (i.kind, &i.parent_id) {
        (v1::ItemKind::Episode, Some(p)) => out.season_id = Some(p.to_string()),
        (v1::ItemKind::Season, Some(p)) => out.series_id = Some(p.to_string()),
        _ => {}
    }
    let mut tags: HashMap<String, String> = HashMap::new();
    let mut hashes: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut put = |word: &str, r: &v1::ImageRef| {
        tags.insert(word.to_owned(), r.tag.clone());
        if let Some(h) = &r.blurhash {
            hashes
                .entry(word.to_owned())
                .or_default()
                .insert(r.tag.clone(), h.clone());
        }
    };
    if let Some(r) = i.images.get("primary").or(i.image.as_ref()) {
        put("Primary", r);
    }
    for (key, word) in [("logo", "Logo"), ("thumb", "Thumb")] {
        if let Some(r) = i.images.get(key) {
            put(word, r);
        }
    }
    if let Some(r) = i.images.get("backdrop") {
        out.backdrop_image_tags = Some(vec![r.tag.clone()]);
        if let Some(h) = &r.blurhash {
            hashes
                .entry("Backdrop".into())
                .or_default()
                .insert(r.tag.clone(), h.clone());
        }
    }
    if !tags.is_empty() {
        out.image_tags = Some(tags);
    }
    if !hashes.is_empty() {
        out.image_blur_hashes = Some(hashes);
    }
    out
}

/// A list of titles; entries of an unknown kind are dropped, as the lenient decoder drops them.
pub fn items(list: &[v1::Item]) -> Vec<Item> {
    list.iter()
        .filter(|i| i.kind != v1::ItemKind::Unknown)
        .map(item)
        .collect()
}

/// A page as the Jellyfin `ItemsResponse`.
pub fn page(p: &v1::ItemPage) -> ItemsResponse {
    ItemsResponse {
        items: items(&p.items),
        total_record_count: i64::try_from(p.total).unwrap_or(i64::MAX),
    }
}

/// A library as the entry `UserViews` has for it.
pub fn library(l: &v1::Library) -> Item {
    let mut out = Item::new(l.id.to_string(), l.name.clone(), Some("CollectionFolder"));
    out.collection_type = match l.kind {
        v1::LibraryKind::Movies => Some("movies".into()),
        v1::LibraryKind::Shows => Some("tvshows".into()),
        v1::LibraryKind::Music => Some("music".into()),
        v1::LibraryKind::Videos => Some("homevideos".into()),
        v1::LibraryKind::Mixed | v1::LibraryKind::Unknown => None,
    };
    out
}

/// The libraries in the server's order.
pub fn libraries(list: &v1::LibraryList) -> Vec<Item> {
    list.libraries.iter().map(library).collect()
}

/// `GuestStar` from `guest_star`, `Actor` from `actor`.
fn pascal(word: &str) -> String {
    word.split('_')
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

/// Cast and crew as Jellyfin's `People`.
pub fn people(page: &v1::PeoplePage) -> Vec<Person> {
    page.people
        .iter()
        .map(|p| Person {
            id: p.id.to_string(),
            name: p.name.clone(),
            role: p.role.clone(),
            type_: Some(pascal(&p.kind)),
            primary_image_tag: p.image_tag.clone(),
        })
        .collect()
}

/// One stream of a file as the track the Jellyfin path has (`MediaStreams`).
fn stream(s: &v1::Stream) -> swiftly_model::MediaStream {
    let num = |v: Option<f64>| Some(NumberValue::new(v));
    swiftly_model::MediaStream {
        codec: s.codec.clone(),
        type_: Some(
            match s.kind {
                // l10n:keep (Jellyfin item, media and stream type words (protocol vocabulary))
                v1::StreamKind::Video => "Video",
                v1::StreamKind::Audio => "Audio",
                v1::StreamKind::Subtitle => "Subtitle",
                v1::StreamKind::Unknown => "Unknown",
            }
            .into(),
        ),
        language: s.language.clone(),
        display_title: s.display_title.clone(),
        channels: s.channels.map(i64::from),
        is_default: Some(s.is_default),
        is_forced: Some(s.is_forced),
        is_external: Some(s.is_external),
        is_hearing_impaired: Some(s.is_hearing_impaired),
        // v1 has no flag for it; the Jellyfin path states `false` for every track.
        is_original: Some(false),
        aspect_ratio: match (s.kind, s.width, s.height) {
            (v1::StreamKind::Video, Some(w), Some(h)) => Some(format!("{w}:{h}")),
            _ => None,
        },
        title: s.title.clone(),
        index: Some(i64::from(s.index)),
        height: s.height.map(i64::from),
        width: s.width.map(i64::from),
        bit_depth: s.bit_depth.map(i64::from),
        profile: s.profile.clone(),
        video_range_type_raw: s.hdr_type.clone(),
        color_transfer: s.color_transfer.clone(),
        color_primaries: s.color_primaries.clone(),
        dv_profile_raw: s.dv_profile.and_then(|p| num(Some(f64::from(p)))),
        real_frame_rate_raw: s.frame_rate.and_then(|f| num(Some(f))),
        average_frame_rate_raw: s.frame_rate.and_then(|f| num(Some(f))),
        ..swiftly_model::MediaStream::default()
    }
}

/// A file name without its extension, as Jellyfin names a version that has no label.
fn file_stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() && !ext.contains(' ') => {
            stem.to_owned()
        }
        _ => name.to_owned(),
    }
}

/// The files of a title as its versions, with their tracks.
fn sources(files: &[v1::MediaFile]) -> Vec<swiftly_model::MediaSource> {
    files
        .iter()
        .map(|f| {
            let streams: Vec<swiftly_model::MediaStream> = f.streams.iter().map(stream).collect();
            let first_default = |kind: v1::StreamKind| {
                f.streams
                    .iter()
                    .find(|s| s.kind == kind && s.is_default)
                    .map(|s| i64::from(s.index))
            };
            swiftly_model::MediaSource {
                id: Some(f.id.to_string()),
                name: Some(
                    f.version_label
                        .clone()
                        .unwrap_or_else(|| file_stem(&f.name)),
                ),
                // A file is plain to play; what the client's device can do is the play plan's
                // answer. The Jellyfin route of the Engine states the same three marks.
                supports_direct_play: Some(true),
                supports_direct_stream: Some(true),
                supports_transcoding: Some(false),
                container: f.container.clone(),
                size: i64::try_from(f.size).ok(),
                run_time_ticks: f.duration_ms.map(|ms| ms * TICKS_PER_MS),
                default_audio_stream_index: first_default(v1::StreamKind::Audio),
                default_subtitle_stream_index: first_default(v1::StreamKind::Subtitle),
                media_streams: (!streams.is_empty()).then_some(streams),
                ..swiftly_model::MediaSource::default()
            }
        })
        .collect()
}

/// A title as the detail page gets it from Jellyfin: people, genres, studios, versions with their
/// tracks (audio, subtitles, HDR and Dolby Vision marks).
pub fn item_with_people(i: &v1::Item, cast: &v1::PeoplePage) -> Item {
    let mut out = item(i);
    out.people = Some(people(cast));
    // Jellyfin states both lists, empty when there are none.
    out.genres = Some(i.genres.clone());
    out.studios = Some(
        i.studios
            .iter()
            .map(|s| NameId {
                id: Some(s.id.to_string()),
                name: Some(s.name.clone()),
            })
            .collect(),
    );
    out.media_sources = Some(sources(&i.files));
    // The detail call's own fields; Jellyfin states the lists and counts even when empty.
    out.premiere_date = i.premiere_at.map(iso_from_ms);
    out.provider_ids = Some(i.provider_ids.clone().into_iter().collect());
    out.taglines = Some(i.taglines.clone());
    out.child_count = Some(i64::from(i.child_count.unwrap_or(0)));
    out.recursive_item_count = Some(i64::from(i.recursive_item_count.unwrap_or(0)));
    out.local_trailer_count = Some(i64::from(i.local_trailer_count.unwrap_or(0)));
    out.location_type = i.location_type.clone();
    out.backdrop_image_tags.get_or_insert_with(Vec::new);
    out
}

/// The series of an episode or season: its id, name and the pictures an episode borrows from it
/// (`SeriesPrimaryImageTag`, `ParentBackdrop*`, `ParentLogo*`, `ParentThumb*`).
pub fn with_series(out: &mut Item, series: &v1::Item) {
    let id = series.id.to_string();
    let tag = |key: &str| series.images.get(key).map(|r| r.tag.clone());
    out.series_id = Some(id.clone());
    out.series_name = Some(series.title.clone());
    out.series_primary_image_tag = series
        .images
        .get("primary")
        .or(series.image.as_ref())
        .map(|r| r.tag.clone());
    if let Some(t) = tag("backdrop") {
        out.parent_backdrop_image_tags = Some(vec![t]);
        out.parent_backdrop_item_id = Some(id.clone());
    }
    out.parent_logo_image_tag = tag("logo");
    if let Some(t) = tag("thumb") {
        out.parent_thumb_image_tag = Some(t);
        out.parent_thumb_item_id = Some(id);
    }
}

/// The newest additions as a list; a kind this client does not know is dropped.
pub fn latest(page: &v1::LatestPage) -> Vec<Item> {
    items(&page.items)
}

/// What a search finds, as the library search shows it: movies, then series.
pub fn search(r: &SearchResults) -> Vec<Item> {
    let mut out = items(&r.movies);
    out.extend(items(&r.series));
    out
}

/// The v1 form of a Jellyfin list query, or `None` when v1 cannot answer it the same way (then the
/// caller stays on the Jellyfin path). v1 has no sort, filter, genre or offset, and one kind.
/// `is_library` says whether an id is a library (`libraryId`) or a folder (`parentId`).
pub fn items_query(
    q: &swiftly_jellyfin::ItemsQuery,
    is_library: impl Fn(&str) -> bool,
) -> Option<ItemsQuery> {
    let plain = q.start_index == 0
        && q.filters.is_empty()
        && q.is_watched.is_none()
        && q.ids.is_empty()
        && q.person_ids.is_empty()
        && q.genres.is_empty()
        && q.years.is_empty()
        && q.sort_by == "SortName"
        && q.sort_order == "Ascending";
    if !plain || q.include_item_types.len() > 1 {
        return None;
    }
    let kind = match q.include_item_types.first() {
        Some(t) => Some(kind_word(t)?.to_owned()),
        None => None,
    };
    let mut out = ItemsQuery {
        kind,
        recursive: Some(q.recursive),
        limit: u32::try_from(q.limit).ok().filter(|l| *l > 0),
        ..ItemsQuery::default()
    };
    if let Some(p) = &q.parent_id {
        let id = p.parse::<v1::Id>().ok()?;
        if is_library(p) {
            out.library_id = Some(id);
        } else {
            out.parent_id = Some(id);
        }
    }
    Some(out)
}
