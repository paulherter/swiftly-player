// l10n:key-fns key title row
#![allow(missing_docs)]
//! The title, series and person calls of the old Android facade (`Kern.title`, `series`, `episodes`, `titleField`,
//! `trailers`, `person`, `episodeAfter`, `shuffleStart`, `remember`, `watched`, `metadataRefresh`) as the finished JSON the
//! Compose code parses. Built from the same client calls and text rules as `DetailVm`, `SeriesVm` and `PersonModel`.
//! Jellyfin and Emby accounts; a Plex account answers with an error here, so the Swift path stays for Plex until
//! the Plex rules are compared the same way.

use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use swiftly_images::{ImageKind as Art, ImageMetric, ImageSelection};
use swiftly_jellyfin::ItemsQuery;
use swiftly_library::ListRules;
use swiftly_library::series_state::SeasonSelectionRule;
use swiftly_library::shuffle_run::{Rng, ShuffleRun};
use swiftly_model::{Item, Person};
use swiftly_net::{ErrorKind, HttpTransport};
use swiftly_rules::display_rules::runtime_minutes;

use crate::account::AccountRef;
use crate::cache::ViewCache;
use crate::detail::{VersionOption, fetch_plan};
use crate::detail_more::{TrailerCandidate, file_excerpt, trailer_candidates};
use crate::home::{Client, Source, build_source};
use crate::host::Host;
use crate::legacy_library::{LegacyGridTile, grid_tile_sorted, keyed, unique_keys};
use crate::load_state::server_silent;
use crate::plex::{ImageAddresses, Plex};
use crate::tile::Words;
use crate::title_text::{TitleText, header_blur_hash, resume_from, still_blur_hash};
use std::future::Future;
use swiftly_cache::Scope;
use swiftly_playback::media_server::MediaServer;
use swiftly_playback::playback_plan::PlaybackPlan;
use swiftly_rules::alphabet_index::Sorting;

#[derive(Serialize)]
struct PersonOut {
    id: String,
    /// Unique within the list (see [`Self::merged`]); the shells key the cast strip on it.
    #[serde(rename = "row_key")]
    row_key: String,
    name: String,
    #[serde(rename = "rolle", skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
}

#[derive(Serialize)]
struct FileOut {
    #[serde(skip_serializing_if = "Option::is_none")]
    container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    video: Option<String>,
    #[serde(rename = "ton")]
    audio: Vec<String>,
    #[serde(rename = "untertitel")]
    subtitle: String,
    #[serde(rename = "hatUntertitel")]
    has_subtitle: bool,
}

#[derive(Serialize)]
struct VersionOut {
    id: String,
    label: String,
    /// The version a tap on Play starts (the long-press menu marks it).
    #[serde(rename = "standard")]
    is_default: bool,
}

/// The public page of a title for the share button (`ShareTitleLink.link`, HomeView.swift): TMDB's page when the item has a
/// TMDB id, else IMDb's; nothing for a title the server knows by neither.
fn share_link(item: &Item) -> Option<String> {
    let ids = item.provider_ids.as_ref()?;
    let kind = match item.type_.as_deref() {
        Some("Series") => Some("tv"),
        Some("Movie") => Some("movie"),
        _ => None,
    };
    if let (Some(kind), Some(tmdb)) = (kind, ids.get("Tmdb").filter(|v| !v.is_empty())) {
        return Some(format!("https://www.themoviedb.org/{kind}/{tmdb}"));
    }
    ids.get("Imdb")
        .filter(|v| !v.is_empty())
        .map(|imdb| format!("https://www.imdb.com/title/{imdb}"))
}

#[derive(Serialize)]
struct TitleOut {
    id: String,
    name: String,
    #[serde(rename = "typ")]
    kind: String,
    #[serde(rename = "nebenzeile")]
    secondary_line: String,
    #[serde(rename = "jahrLaufzeit")]
    year_runtime: String,
    #[serde(rename = "kopfbild", skip_serializing_if = "Option::is_none")]
    header_image: Option<String>,
    /// The BlurHash of the head picture: its stand-in, and the page's colour, in the first frame.
    #[serde(rename = "kopfbildUnschaerfe", skip_serializing_if = "Option::is_none")]
    header_blur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
    #[serde(rename = "bewertung", skip_serializing_if = "Option::is_none")]
    rating: Option<f64>,
    #[serde(rename = "freigabe", skip_serializing_if = "Option::is_none")]
    sharing: Option<String>,
    /// The title's public page for the share button (iOS `ShareTitleLink.link`): TMDB's, else IMDb's; none when the
    /// server knows the title by neither, so nobody shares a server-private address.
    #[serde(rename = "teilenLink", skip_serializing_if = "Option::is_none")]
    share_link: Option<String>,
    #[serde(rename = "planDa")]
    plan_present: bool,
    lossless: bool,
    #[serde(rename = "methode", skip_serializing_if = "Option::is_none")]
    method: Option<String>,
    #[serde(rename = "fortsetzenAb", skip_serializing_if = "Option::is_none")]
    resume_from: Option<f64>,
    #[serde(rename = "fortsetzenText", skip_serializing_if = "Option::is_none")]
    resume_text: Option<String>,
    #[serde(rename = "restzeit", skip_serializing_if = "Option::is_none")]
    remaining_time: Option<String>,
    #[serde(rename = "fortschritt", skip_serializing_if = "Option::is_none")]
    progress: Option<f64>,
    #[serde(rename = "beschreibung", skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(rename = "regie")]
    direction: Vec<String>,
    #[serde(rename = "darsteller")]
    actors: Vec<PersonOut>,
    #[serde(rename = "gemerkt")]
    remembered: bool,
    #[serde(rename = "gesehen")]
    watched: bool,
    #[serde(rename = "datei", skip_serializing_if = "Option::is_none")]
    file: Option<FileOut>,
    #[serde(rename = "kulisse", skip_serializing_if = "Option::is_none")]
    backdrop: Option<String>,
    #[serde(rename = "fassungen")]
    versions: Vec<VersionOut>,
    /// The picture the list tile of this title showed (the host's picture memory has it under this address): the head
    /// shows it until the sharp backdrop is there. Only in a seed.
    #[serde(rename = "kachelbild", skip_serializing_if = "Option::is_none")]
    tile_image: Option<String>,
    /// The proof line's answer of an earlier visit (`proof_mark`), only in a seed: the chip shows from frame 1 and the
    /// fresh plan replaces it. `planDa` stays false (the plan is still unknown).
    #[serde(rename = "beleg", skip_serializing_if = "Option::is_none")]
    proof_seed: Option<ProofSeedOut>,
    /// The player's top bar facts of this title (`kopf`, the keys of [`DetailOf::play_seed`]), handed to the play request.
    #[serde(rename = "kopf", skip_serializing_if = "Option::is_none")]
    play_head: Option<PlaySeed>,
    /// This answer is the page's seed (stored copies, no server answer yet); the host treats the playback plan as unknown.
    #[serde(rename = "vorab", skip_serializing_if = "std::ops::Not::not")]
    seed: bool,
    /// The title's TMDB id: what the Seerr screens (similar titles) ask for.
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb: Option<i64>,
}

/// The stored answer of the proof line.
#[derive(Serialize)]
struct ProofSeedOut {
    lossless: bool,
    #[serde(rename = "methode", skip_serializing_if = "Option::is_none")]
    method: Option<String>,
}

#[derive(Serialize)]
struct StateOut {
    id: String,
    #[serde(rename = "fortsetzen")]
    resume: bool,
    #[serde(rename = "restzeit", skip_serializing_if = "Option::is_none")]
    remaining_time: Option<String>,
    #[serde(rename = "fortschritt", skip_serializing_if = "Option::is_none")]
    progress: Option<f64>,
    #[serde(rename = "staffel", skip_serializing_if = "Option::is_none")]
    season: Option<i64>,
    #[serde(rename = "folge", skip_serializing_if = "Option::is_none")]
    episode: Option<i64>,
    #[serde(rename = "ab", skip_serializing_if = "Option::is_none")]
    since: Option<f64>,
    /// The player's top bar facts of this item (`kopf`, the keys of [`DetailOf::play_seed`]): the page hands them to the play
    /// request, so the bar is complete from the player's first frame without a stored copy.
    #[serde(rename = "kopf", skip_serializing_if = "Option::is_none")]
    play_head: Option<PlaySeed>,
}

#[derive(Serialize)]
struct SeasonOut {
    id: String,
    name: String,
    /// The season number (0 = specials), what the Seerr season rows are matched by.
    #[serde(rename = "nummer", skip_serializing_if = "Option::is_none")]
    number: Option<i64>,
}

#[derive(Serialize)]
struct SeriesOut {
    id: String,
    name: String,
    #[serde(rename = "jahr", skip_serializing_if = "Option::is_none")]
    year: Option<String>,
    #[serde(rename = "staffelzahl", skip_serializing_if = "Option::is_none")]
    season_count: Option<i64>,
    /// The season button shows its chevron: always (`SeasonsPart::chevron`), decided in the core for every platform.
    #[serde(rename = "staffelpfeil")]
    season_chevron: bool,
    #[serde(rename = "gattungen", skip_serializing_if = "Option::is_none")]
    genres: Option<String>,
    #[serde(rename = "kopfbild", skip_serializing_if = "Option::is_none")]
    header_image: Option<String>,
    /// The BlurHash of the head picture: its stand-in, and the page's colour, in the first frame.
    #[serde(rename = "kopfbildUnschaerfe", skip_serializing_if = "Option::is_none")]
    header_blur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    logo: Option<String>,
    #[serde(rename = "bewertung", skip_serializing_if = "Option::is_none")]
    rating: Option<f64>,
    #[serde(rename = "freigabe", skip_serializing_if = "Option::is_none")]
    sharing: Option<String>,
    /// The title's public page for the share button (iOS `ShareTitleLink.link`): TMDB's, else IMDb's; none when the
    /// server knows the title by neither, so nobody shares a server-private address.
    #[serde(rename = "teilenLink", skip_serializing_if = "Option::is_none")]
    share_link: Option<String>,
    #[serde(rename = "beschreibung", skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(rename = "gemerkt")]
    remembered: bool,
    #[serde(rename = "gesehen")]
    watched: bool,
    #[serde(rename = "planDa")]
    plan_present: bool,
    lossless: bool,
    #[serde(rename = "methode", skip_serializing_if = "Option::is_none")]
    method: Option<String>,
    #[serde(rename = "stand", skip_serializing_if = "Option::is_none")]
    state: Option<StateOut>,
    #[serde(rename = "knopftext")]
    button_text: String,
    #[serde(rename = "staffeln")]
    seasons: Vec<SeasonOut>,
    /// The seasons the player offers, the empty ones too; missing in a seed and when the server gave no seasons.
    #[serde(rename = "staffelnPlayer", skip_serializing_if = "Option::is_none")]
    player_seasons: Option<Vec<SeasonOut>>,
    /// The server gave no season list this time: `staffeln` is empty because of that, not because there is none.
    #[serde(rename = "staffelnFehlen", skip_serializing_if = "std::ops::Not::not")]
    seasons_refused: bool,
    #[serde(rename = "gewaehlt", skip_serializing_if = "Option::is_none")]
    selected: Option<String>,
    #[serde(rename = "darsteller")]
    actors: Vec<PersonOut>,
    #[serde(rename = "kulisse", skip_serializing_if = "Option::is_none")]
    backdrop: Option<String>,
    #[serde(rename = "kachelbild", skip_serializing_if = "Option::is_none")]
    tile_image: Option<String>,
    /// The proof line's answer of an earlier visit (`proof_mark`), only in a seed: the chip shows from frame 1 and the
    /// fresh plan replaces it. `planDa` stays false (the plan is still unknown).
    #[serde(rename = "beleg", skip_serializing_if = "Option::is_none")]
    proof_seed: Option<ProofSeedOut>,
    #[serde(rename = "vorab", skip_serializing_if = "std::ops::Not::not")]
    seed: bool,
    /// The series' TMDB id: what the Seerr screens (season states, season chooser) ask for.
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb: Option<i64>,
}

fn seasons_out(seasons: &[Item]) -> Vec<SeasonOut> {
    seasons
        .iter()
        .map(|s| SeasonOut {
            id: s.id.clone(),
            name: s.name.clone(),
            number: s.index_number,
        })
        .collect()
}

#[derive(Serialize)]
struct LoadSelectionEpisodeOut {
    bytes: i64,
    #[serde(rename = "gesehen")]
    watched: bool,
    id: String,
    name: String,
    ticks: i64,
}

#[derive(Serialize)]
struct EpisodeOut {
    id: String,
    #[serde(rename = "titel")]
    title: String,
    #[serde(rename = "unterzeile", skip_serializing_if = "Option::is_none")]
    subline: Option<String>,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    /// The BlurHash of the still: its stand-in until it has loaded.
    #[serde(rename = "bildUnschaerfe", skip_serializing_if = "Option::is_none")]
    image_blur: Option<String>,
    #[serde(rename = "fortschritt", skip_serializing_if = "Option::is_none")]
    progress: Option<f64>,
    #[serde(rename = "gesehen")]
    watched: bool,
    #[serde(rename = "ab", skip_serializing_if = "Option::is_none")]
    since: Option<f64>,
    name: String,
    #[serde(rename = "nummer", skip_serializing_if = "Option::is_none")]
    number: Option<i64>,
    #[serde(rename = "laufzeitMin", skip_serializing_if = "Option::is_none")]
    runtime_min: Option<i64>,
    #[serde(rename = "restzeit", skip_serializing_if = "Option::is_none")]
    remaining_time: Option<String>,
    /// The player's top bar facts of this item (`kopf`, the keys of [`DetailOf::play_seed`]): the page hands them to the play
    /// request, so the bar is complete from the player's first frame without a stored copy.
    #[serde(rename = "kopf", skip_serializing_if = "Option::is_none")]
    play_head: Option<PlaySeed>,
    /// The server lists the episode without a file ("Fehlende Folgen zeigen"): dimmed, never played.
    #[serde(rename = "fehlt", skip_serializing_if = "std::ops::Not::not")]
    missing: bool,
    /// The episode's description (the row shows two lines of it).
    #[serde(rename = "beschreibung", skip_serializing_if = "Option::is_none")]
    overview: Option<String>,
    /// The community rating in the writing of the app's language ("7,5").
    #[serde(rename = "bewertung", skip_serializing_if = "Option::is_none")]
    rating: Option<String>,
}

#[derive(Serialize)]
struct ExtraOut {
    id: String,
    #[serde(rename = "row_key")]
    row_key: String,
    name: String,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    /// The tile's second line: the poster tile's year line, like the detail model's extras (the key keeps its old name).
    #[serde(rename = "laufzeit", skip_serializing_if = "Option::is_none")]
    runtime: Option<String>,
}

#[derive(Serialize)]
struct FieldOut {
    #[serde(rename = "aehnliche")]
    similar: Vec<LegacyGridTile>,
    extras: Vec<ExtraOut>,
    /// The similar titles could not be fetched (`aehnliche` is then empty for that reason): offer to try again.
    #[serde(rename = "aehnlicheFehlt", skip_serializing_if = "std::ops::Not::not")]
    similar_failed: bool,
    /// They are missing because the server did not answer: ask again without being told, at the retry pace.
    #[serde(rename = "schweigt", skip_serializing_if = "std::ops::Not::not")]
    silent: bool,
}

#[derive(Serialize)]
struct TrailerOut {
    #[serde(rename = "art")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    #[serde(rename = "laufzeit", skip_serializing_if = "Option::is_none")]
    runtime: Option<String>,
    #[serde(rename = "adresse", skip_serializing_if = "Option::is_none")]
    address: Option<String>,
}

#[derive(Serialize)]
struct PersonPageOut {
    #[serde(rename = "beschreibung", skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(rename = "geboren", skip_serializing_if = "Option::is_none")]
    born: Option<String>,
    #[serde(rename = "ort", skip_serializing_if = "Option::is_none")]
    place: Option<String>,
    #[serde(rename = "bild", skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    banner: Vec<String>,
    #[serde(rename = "titel")]
    title: Vec<LegacyGridTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tmdb: Option<i64>,
    #[serde(rename = "gestoert")]
    disrupted: bool,
    /// Why the title list did not arrive ([`crate::legacy_failure_message`]'s word).
    #[serde(rename = "ausfall", skip_serializing_if = "Option::is_none")]
    failure: Option<&'static str>,
}

struct Clock(u64);
impl Rng for Clock {
    fn next_u64(&mut self) -> u64 {
        // SplitMix64, seeded from the clock.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

struct State {
    always_direct_play: bool,
    megabit: i64,
    run: Option<ShuffleRun>,
}

/// The title, series and person state of one account.
pub struct DetailOf<S> {
    pub(crate) client: Arc<S>,
    /// The account's user id (the owner of the download posts).
    pub(crate) account: String,
    pub(crate) addresses: ImageAddresses,
    pub(crate) words: Words,
    text: TitleText,
    language: String,
    state: Mutex<State>,
    /// The stored copies of the account (the page seed), when the host has a cache.
    cache: Option<(ViewCache, Scope)>,
    /// The audio streams of the titles the download calls looked at (`Kern._audioStreams`).
    pub(crate) audio_streams:
        Mutex<std::collections::HashMap<String, Vec<swiftly_model::MediaStream>>>,
    /// One pending-report pass at a time (`Kern._reportLaterRuns`).
    pub(crate) report_later_runs: std::sync::atomic::AtomicBool,
}

/// The header facts of [`DetailOf::play_seed`], keyed like the playback plan.
#[derive(Serialize)]
struct PlaySeed {
    #[serde(rename = "titel")]
    title: String,
    #[serde(rename = "untertitel")]
    subtitle: String,
    #[serde(rename = "serie", skip_serializing_if = "Option::is_none")]
    series: Option<String>,
    #[serde(rename = "itemId")]
    item_id: String,
    episode: bool,
    #[serde(rename = "serieId", skip_serializing_if = "Option::is_none")]
    series_id: Option<String>,
    #[serde(rename = "staffelId", skip_serializing_if = "Option::is_none")]
    season_id: Option<String>,
    #[serde(rename = "kopfzeile")]
    header_line: String,
    #[serde(rename = "staffelNr", skip_serializing_if = "Option::is_none")]
    season_number: Option<i64>,
    #[serde(rename = "folgeNr", skip_serializing_if = "Option::is_none")]
    episode_number: Option<i64>,
    #[serde(rename = "nebenzeile", skip_serializing_if = "Option::is_none")]
    secondary_line: Option<String>,
}

fn json<V: Serialize>(v: &V) -> Result<String, ErrorKind> {
    serde_json::to_string(v).map_err(|e| ErrorKind::Decoding(e.to_string()))
}

/// The title pages of a Jellyfin or Emby account.
pub type LegacyDetail<T> = DetailOf<Client<T>>;
/// The title pages of a Plex account (title, series, episodes, trailers, person, small writes).
pub type LegacyPlexDetail<T> = DetailOf<Plex<T>>;

/// The server calls the pages make, the same for Jellyfin and Plex.
pub trait DetailServer: Send + Sync + 'static {
    fn item(&self, id: &str) -> impl Future<Output = Result<Item, ErrorKind>> + Send;
    fn similar(
        &self,
        id: &str,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    fn extras(&self, id: &str) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    fn trailers(&self, id: &str) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    fn seasons(&self, series: &str) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    fn episodes(
        &self,
        series: &str,
        season: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send;
    /// The seasons a page lists: the real ones, plus the placeholders while "Fehlende Folgen zeigen" is on (Jellyfin and
    /// Emby; a server that has no placeholders answers as [`DetailServer::seasons`]).
    fn seasons_listing(
        &self,
        series: &str,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.seasons(series)
    }
    /// The seasons a page lists and the ones the player offers, from one answer. The player offers every season with a
    /// place on the server, also one without an episode.
    fn seasons_of_page(
        &self,
        series: &str,
    ) -> impl Future<Output = Result<(Vec<Item>, Vec<Item>), ErrorKind>> + Send {
        async {
            let seasons = self.seasons_listing(series).await?;
            Ok((seasons.clone(), seasons))
        }
    }
    /// The episodes a page lists, as [`DetailServer::seasons_listing`].
    fn episodes_listing(
        &self,
        series: &str,
        season: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Item>, ErrorKind>> + Send {
        self.episodes(series, season)
    }
    fn next_episode_series(
        &self,
        series: &str,
    ) -> impl Future<Output = Result<Option<Item>, ErrorKind>> + Send;
    fn episode_post(
        &self,
        episode: &str,
        series: &str,
    ) -> impl Future<Output = Result<Option<Item>, ErrorKind>> + Send;
    fn state_in_series(&self, series: &str) -> impl Future<Output = Option<Item>> + Send;
    /// [`DetailServer::state_in_series`] where a failed request is an error (`Ok(None)`: the series has nothing to offer).
    fn state_in_series_checked(
        &self,
        series: &str,
    ) -> impl Future<Output = Result<Option<Item>, ErrorKind>> + Send;
    fn items(
        &self,
        query: &ItemsQuery,
    ) -> impl Future<Output = Result<swiftly_model::ItemsResponse, ErrorKind>> + Send;
    fn set_watchlist(
        &self,
        id: &str,
        on: bool,
    ) -> impl Future<Output = Result<(), ErrorKind>> + Send;
    fn set_watched(&self, id: &str, on: bool)
    -> impl Future<Output = Result<(), ErrorKind>> + Send;
    fn metadata_refresh(&self, id: &str) -> impl Future<Output = Result<(), ErrorKind>> + Send;
    /// Remove a title from "Continue watching": the position goes, the watched state stays.
    fn point_back_set(&self, id: &str) -> impl Future<Output = Result<(), ErrorKind>> + Send;
    /// The picture of an episode row.
    fn episode_image(
        &self,
        item: &Item,
        max_height: i64,
    ) -> impl Future<Output = Option<String>> + Send;
    /// The play plan the title page shows (`Ok(None)`: the server names no file, a series).
    fn plan(
        &self,
        id: &str,
        max_bitrate: i64,
    ) -> impl Future<Output = Result<Option<PlaybackPlan>, ErrorKind>> + Send;
    /// The address of the file a download fetches (Plex: always the original).
    fn download_url(
        &self,
        id: &str,
        source: Option<&str>,
        quality: swiftly_rules::download_quality::DownloadQuality,
        audio_index: Option<i64>,
    ) -> impl Future<Output = Result<String, ErrorKind>> + Send;
    /// The intro/outro sections to store for offline use; `None` is no answer.
    fn segments_to_store(
        &self,
        id: &str,
    ) -> impl Future<Output = Option<Vec<swiftly_playback::sections::Segment>>> + Send;
}

impl<T: HttpTransport + 'static> DetailServer for Client<T> {
    async fn download_url(
        &self,
        id: &str,
        source: Option<&str>,
        quality: swiftly_rules::download_quality::DownloadQuality,
        audio_index: Option<i64>,
    ) -> Result<String, ErrorKind> {
        let _ = (quality, audio_index);
        // Jellyfin and Emby build their (converted) address without a request in `Core::download_address`; this one is the original.
        self.download_url(id, source, None, None)
            .map(|u| u.to_string())
    }
    async fn segments_to_store(
        &self,
        id: &str,
    ) -> Option<Vec<swiftly_playback::sections::Segment>> {
        swiftly_playback::endpoints::PlaybackEndpoints::segments_to_store(self, id).await
    }
    async fn item(&self, id: &str) -> Result<Item, ErrorKind> {
        Client::<T>::item(self, id).await
    }
    async fn similar(&self, id: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::similar(self, id, limit).await
    }
    async fn extras(&self, id: &str) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::extras(self, id).await
    }
    async fn trailers(&self, id: &str) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::trailers(self, id).await
    }
    async fn seasons(&self, series: &str) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::seasons(self, series).await
    }
    async fn episodes(&self, series: &str, season: Option<&str>) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::episodes(self, series, season).await
    }
    async fn seasons_listing(&self, series: &str) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::seasons_listing(self, series).await
    }
    async fn seasons_of_page(&self, series: &str) -> Result<(Vec<Item>, Vec<Item>), ErrorKind> {
        let with_missing = swiftly_model::switches::shows_missing_episodes();
        let all = self.seasons_answered(series, with_missing).await?;
        let listed = swiftly_model::switches::without_hollow_seasons(all.clone());
        let offered = all
            .into_iter()
            .filter(|s| !(with_missing && s.is_missing_placeholder()))
            .collect();
        Ok((listed, offered))
    }
    async fn episodes_listing(
        &self,
        series: &str,
        season: Option<&str>,
    ) -> Result<Vec<Item>, ErrorKind> {
        Client::<T>::episodes_listing(self, series, season).await
    }
    async fn next_episode_series(&self, series: &str) -> Result<Option<Item>, ErrorKind> {
        Client::<T>::next_episode_series(self, series).await
    }
    async fn episode_post(&self, episode: &str, series: &str) -> Result<Option<Item>, ErrorKind> {
        Client::<T>::episode_post(self, episode, series).await
    }
    async fn state_in_series(&self, series: &str) -> Option<Item> {
        swiftly_library::client_ext::state_in_series(self, series).await
    }
    async fn state_in_series_checked(&self, series: &str) -> Result<Option<Item>, ErrorKind> {
        swiftly_library::client_ext::state_in_series_checked(self, series).await
    }
    async fn items(&self, query: &ItemsQuery) -> Result<swiftly_model::ItemsResponse, ErrorKind> {
        Client::<T>::items(self, query).await
    }
    async fn set_watchlist(&self, id: &str, on: bool) -> Result<(), ErrorKind> {
        Client::<T>::set_watchlist(self, id, on).await
    }
    async fn set_watched(&self, id: &str, on: bool) -> Result<(), ErrorKind> {
        Client::<T>::set_watched(self, id, on).await
    }
    async fn metadata_refresh(&self, id: &str) -> Result<(), ErrorKind> {
        Client::<T>::metadata_refresh(self, id).await
    }
    async fn point_back_set(&self, id: &str) -> Result<(), ErrorKind> {
        Client::<T>::point_back_set(self, id).await
    }
    async fn episode_image(&self, item: &Item, max_height: i64) -> Option<String> {
        self.image_url(item, max_height).map(|u| u.to_string())
    }
    async fn plan(&self, id: &str, max_bitrate: i64) -> Result<Option<PlaybackPlan>, ErrorKind> {
        fetch_plan(self, id, max_bitrate, None).await
    }
}

impl<T: HttpTransport + 'static> DetailServer for Plex<T> {
    async fn download_url(
        &self,
        id: &str,
        source: Option<&str>,
        quality: swiftly_rules::download_quality::DownloadQuality,
        audio_index: Option<i64>,
    ) -> Result<String, ErrorKind> {
        MediaServer::download_url(self, id, source, quality, audio_index).await
    }
    async fn segments_to_store(
        &self,
        id: &str,
    ) -> Option<Vec<swiftly_playback::sections::Segment>> {
        MediaServer::segments_to_store(self, id).await
    }
    async fn item(&self, id: &str) -> Result<Item, ErrorKind> {
        MediaServer::item(self, id).await
    }
    async fn similar(&self, id: &str, limit: i64) -> Result<Vec<Item>, ErrorKind> {
        MediaServer::similar(self, id, limit).await
    }
    async fn extras(&self, id: &str) -> Result<Vec<Item>, ErrorKind> {
        MediaServer::extras(self, id).await
    }
    async fn trailers(&self, id: &str) -> Result<Vec<Item>, ErrorKind> {
        MediaServer::trailer(self, id).await
    }
    async fn seasons(&self, series: &str) -> Result<Vec<Item>, ErrorKind> {
        MediaServer::seasons(self, series).await
    }
    async fn episodes(&self, series: &str, season: Option<&str>) -> Result<Vec<Item>, ErrorKind> {
        MediaServer::episodes(self, series, season).await
    }
    async fn next_episode_series(&self, series: &str) -> Result<Option<Item>, ErrorKind> {
        MediaServer::next_episode_series(self, series).await
    }
    async fn episode_post(&self, episode: &str, series: &str) -> Result<Option<Item>, ErrorKind> {
        MediaServer::episode_post(self, episode, series).await
    }
    async fn state_in_series(&self, series: &str) -> Option<Item> {
        MediaServer::state_in_series(self, series).await
    }
    async fn state_in_series_checked(&self, series: &str) -> Result<Option<Item>, ErrorKind> {
        MediaServer::state_in_series_checked(self, series).await
    }
    async fn items(&self, query: &ItemsQuery) -> Result<swiftly_model::ItemsResponse, ErrorKind> {
        MediaServer::items(self, query).await
    }
    async fn set_watchlist(&self, id: &str, on: bool) -> Result<(), ErrorKind> {
        MediaServer::set_watchlist(self, id, on).await
    }
    async fn set_watched(&self, id: &str, on: bool) -> Result<(), ErrorKind> {
        MediaServer::set_watched(self, id, on).await
    }
    async fn metadata_refresh(&self, id: &str) -> Result<(), ErrorKind> {
        MediaServer::metadata_refresh(self, id).await
    }
    async fn point_back_set(&self, id: &str) -> Result<(), ErrorKind> {
        MediaServer::point_back_set(self, id).await
    }
    async fn episode_image(&self, item: &Item, max_height: i64) -> Option<String> {
        MediaServer::image_url(self, item, max_height).await
    }
    async fn plan(&self, id: &str, _max_bitrate: i64) -> Result<Option<PlaybackPlan>, ErrorKind> {
        match self.plan_for(id, None, None, None).await {
            Ok(plan) => Ok(Some(plan)),
            Err(e) => match e.into_kind() {
                // Nobody answered: that says nothing about the title's versions.
                silent if server_silent(&silent) => Err(silent),
                _ => Ok(None),
            },
        }
    }
}

impl<T: HttpTransport + 'static> DetailOf<Client<T>> {
    pub fn new(transport: &Arc<T>, host: &Host, account: &AccountRef) -> Result<Self, ErrorKind> {
        let source = build_source(transport, host, account)?;
        let addresses = source
            .image_addresses()
            .ok_or(ErrorKind::NotAuthenticated)?;
        let (Source::Jellyfin(client) | Source::Engine(client, _)) = source else {
            return Err(ErrorKind::Decoding("not a Jellyfin account".into()));
        };
        Ok(Self::with(client, addresses, host, account))
    }
}

impl<T: HttpTransport + 'static> DetailOf<Client<T>> {
    /// What the account stored of a title (the list entry and the full title of an earlier visit), `None` without a
    /// cache entry. The same seed the view models open a page from (`crate::seed`).
    fn seed_item(&self, id: &str) -> Option<Item> {
        let (cache, scope) = self.cache.as_ref()?;
        crate::seed::stored_item(id, cache, scope)
    }

    fn tile_image_of(id: &str) -> Option<String> {
        crate::seed::head_stand_ins(id)
            .into_iter()
            .next()
            .map(|i| i.address)
    }

    /// The first frame of a title page, in the shape of [`Self::title`] (without a playback plan: `planDa` false,
    /// `vorab` true): text, genres and chips from the stored copies, the head picture the tile showed in `kachelbild`.
    /// Empty text when nothing is stored. Never touches the network.
    #[must_use]
    pub fn title_seed(&self, id: &str) -> String {
        let Some(item) = self.seed_item(id) else {
            return String::new();
        };
        let mut out = self.title_out(&item, None, true);
        out.tile_image = Self::tile_image_of(id);
        out.proof_seed = self.stored_proof(&item.id, None);
        json(&out).unwrap_or_default()
    }

    /// **The player's top bar before the stream answers**: title line, meta line and episode facts of a stored title, in the
    /// keys of the playback plan (`kopfzeile`, `nebenzeile`, `staffelNr`, ...), from the same `play_display` rule the plan uses.
    /// Empty text when nothing is stored. Never touches the network.
    #[must_use]
    pub fn play_seed(&self, id: &str) -> String {
        let Some(item) = self.seed_item(id) else {
            return String::new();
        };
        json(&self.play_head(&item)).unwrap_or_default()
    }

    /// The first frame of a series page, in the shape of [`Self::series`]: the head from the stored copies, the seasons
    /// and the viewer's state from the stored shape of the page (warmed from the Home rows). Empty text without a copy.
    #[must_use]
    pub fn series_seed(&self, id: &str) -> String {
        let Some(first) = self.seed_item(id) else {
            return String::new();
        };
        // An episode opens its series, as `series` does: the seed is the series' own copy and the episode's season.
        let (series, hint_id, hint_number) = if first.type_.as_deref() == Some("Episode") {
            let Some(series) = first.series_id.as_deref().and_then(|s| self.seed_item(s)) else {
                return String::new();
            };
            (series, first.season_id.clone(), first.parent_index_number)
        } else {
            (first, None, None)
        };
        let shape = self.stored_shape(&series.id);
        let (state, seasons) = shape.map(|s| (s.state, s.seasons)).unwrap_or_default();
        let selected =
            SeasonSelectionRule::choose(&seasons, hint_id.as_deref(), hint_number, state.as_ref())
                .map(|s| s.id.clone());
        let mut out = self.series_out(&series, state.as_ref(), &seasons, selected, true);
        out.tile_image = Self::tile_image_of(id).or_else(|| Self::tile_image_of(&series.id));
        // The proof line of the episode the page offers (the state's), as the view model keeps it.
        out.proof_seed = state.as_ref().and_then(|f| self.stored_proof(&f.id, None));
        json(&out).unwrap_or_default()
    }

    /// The stored episode rows of one season, in the shape of [`Self::episodes`]; empty text when the page never saw it.
    #[must_use]
    pub fn episodes_seed(&self, series: &str, season: &str) -> String {
        let Some(shape) = self.stored_shape(series) else {
            return String::new();
        };
        let Some((_, list)) = shape.episodes.iter().find(|(id, _)| id == season) else {
            return String::new();
        };
        let images = list
            .iter()
            .map(|f| self.client.image_url(f, 220).map(|u| u.to_string()))
            .collect();
        json(&self.episode_rows(list, images)).unwrap_or_default()
    }

    fn stored_shape(&self, id: &str) -> Option<crate::series::Shape> {
        let (cache, scope) = self.cache.as_ref()?;
        cache.read_json(scope, crate::series::SHAPE, id)
    }
}

impl<T: HttpTransport + 'static> DetailOf<Plex<T>> {
    pub fn new(transport: &Arc<T>, host: &Host, account: &AccountRef) -> Result<Self, ErrorKind> {
        let source = build_source(transport, host, account)?;
        let addresses = source
            .image_addresses()
            .ok_or(ErrorKind::NotAuthenticated)?;
        let Source::Plex(client) = source else {
            return Err(ErrorKind::Decoding("not a Plex account".into()));
        };
        Ok(Self::with(client, addresses, host, account))
    }
}

impl<S: DetailServer> DetailOf<S> {
    fn with(client: Arc<S>, addresses: ImageAddresses, host: &Host, who: &AccountRef) -> Self {
        Self {
            client,
            account: who.user_id.clone(),
            cache: host.cache.clone().map(|c| (c, ViewCache::scope(who))),
            addresses,
            words: Words::new(host.locale.clone()),
            text: TitleText::new(host.locale.clone()),
            language: host.locale.language().to_owned(),
            state: Mutex::new(State {
                always_direct_play: true,
                megabit: 0,
                run: None,
            }),
            audio_streams: Mutex::new(std::collections::HashMap::new()),
            report_later_runs: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn locked<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// `Kern.playbackSelection`: from the settings, at start and on every change.
    pub fn playback_selection(&self, always_direct_play: bool, megabit: i64) {
        self.locked(|s| {
            s.always_direct_play = always_direct_play;
            s.megabit = megabit;
        });
    }

    pub(crate) fn limit(&self) -> i64 {
        self.locked(|s| {
            swiftly_rules::playback_levels::bitrate_limit_of(s.always_direct_play, s.megabit)
        })
    }

    fn tile(&self, item: &Item) -> LegacyGridTile {
        grid_tile_sorted(item, &self.addresses.now(), &self.words, Sorting::Name)
    }

    /// One row per person: Jellyfin lists a person once per role, so the rows of one id are merged and their roles
    /// joined ("Actor · Director"). The rows keep the order of their first appearance.
    fn people_out(&self, folks: &[&Person]) -> Vec<PersonOut> {
        let mut rows: Vec<PersonOut> = Vec::new();
        for p in folks {
            let row = self.person_out(p);
            match rows.iter_mut().find(|r| r.id == row.id) {
                Some(have) => {
                    have.role = match (have.role.take(), row.role) {
                        (Some(a), Some(b)) if a != b && !a.split(" · ").any(|x| x == b) => {
                            Some(format!("{a} · {b}"))
                        }
                        (a, b) => a.or(b),
                    };
                    if have.image.is_none() {
                        have.image = row.image;
                    }
                }
                None => rows.push(row),
            }
        }
        let keys = unique_keys(rows.iter().map(|r| r.id.clone()).collect());
        for (r, k) in rows.iter_mut().zip(keys) {
            r.row_key = k;
        }
        rows
    }

    fn person_out(&self, p: &Person) -> PersonOut {
        let image = p.primary_image_tag.as_deref().and_then(|mark| {
            self.addresses
                .now()
                .construct(&p.id, Art::Poster, Some(mark), ImageMetric::AtMostHigh(220))
                .map(|u| u.to_string())
        });
        PersonOut {
            id: p.id.clone(),
            row_key: p.id.clone(),
            name: p.name.clone(),
            role: p.role.clone(),
            image,
        }
    }

    /// The head picture's address. In a seed (the title has not answered) only a picture the stored copy names as a head
    /// picture counts: a copy built from a tile names none, and its poster would stand in the landscape head (a portrait
    /// poster cut to its middle) until the real backdrop replaced it. The page keeps the tile picture or the BlurHash
    /// in the final frame instead (`kachelbild`); the poster fallback applies once the title has answered. The same
    /// rule as the view models' `title_text::header_image_waiting`.
    fn head(&self, item: &Item, episode: Option<&Item>, seed: bool) -> Option<String> {
        if seed
            && !crate::title_text::head_known_while_waiting(item, episode, &self.addresses.now())
        {
            return None;
        }
        ImageSelection::header_with_fallback(item, episode, &self.addresses.now(), 1200)
            .map(|u| u.to_string())
    }

    fn backdrop(&self, item: &Item, episode: Option<&Item>, seed: bool) -> Option<String> {
        ImageSelection::landscape(item, &self.addresses.now(), 1600)
            .map(|l| l.url.to_string())
            .or_else(|| self.head(item, episode, seed))
    }

    /// The stored proof line of `id` when it still matches the delivery rules this host asks under.
    fn stored_proof(&self, id: &str, fresh_version: Option<&str>) -> Option<ProofSeedOut> {
        let (cache, scope) = self.cache.as_ref()?;
        let mark = crate::proof_mark::read(cache, scope, id)?;
        mark.usable(id, self.limit(), fresh_version)
            .then_some(ProofSeedOut {
                lossless: mark.direct_play,
                method: mark.hint,
            })
    }

    /// Keeps the answer of a plan for the next visit's first frame.
    fn remember_proof(&self, id: &str, plan: &PlaybackPlan, version: String) {
        if let Some((cache, scope)) = &self.cache {
            let ticket = cache.ticket(scope);
            crate::proof_mark::write(cache, &ticket, id, self.limit(), plan, version);
        }
    }

    // ---- title ----------------------------------------------------------------------------------------------------

    pub async fn title(&self, id: &str) -> Result<String, ErrorKind> {
        let c = &*self.client;
        let (item, plan) = futures_util::future::join(c.item(id), c.plan(id, self.limit())).await;
        let i = item?;
        let plan = plan.ok().flatten();
        if let Some(p) = &plan {
            self.remember_proof(&i.id, p, crate::proof_mark::version_of(&i));
        }
        json(&self.title_out(&i, plan.as_ref(), false))
    }

    /// **The player's top bar of an item** (title line, meta facts, episode numbers), from the same `play_display` rule the
    /// playback plan uses. A page that lists the item hands this to the play request, so the player's bar is complete
    /// from its first frame even when the core has no stored copy yet.
    fn play_head(&self, item: &Item) -> PlaySeed {
        let d = crate::play_display::play_display(
            item,
            swiftly_model::DeliveryMethod::DirectPlay,
            None,
            None,
            None,
            self.text.locale(),
        );
        PlaySeed {
            title: item.name.clone(),
            subtitle: d.context_line,
            series: d.series,
            item_id: item.id.clone(),
            episode: d.episode,
            series_id: item.series_id.clone(),
            season_id: d.season_id,
            header_line: d.header_line,
            season_number: d.season_number,
            episode_number: d.episode_number,
            secondary_line: d.secondary_line,
        }
    }

    /// The answer of [`Self::title`] from an item and its plan; the seed passes no plan.
    fn title_out(&self, i: &Item, plan: Option<&PlaybackPlan>, seed: bool) -> TitleOut {
        let file = plan.and_then(|p| p.source.as_ref()).map(|q| {
            let excerpt = file_excerpt(&self.text, q, &self.language);
            let row = |key: &str| {
                excerpt
                    .rows
                    .iter()
                    .find(|r| r.label == self.text.key(key))
                    .map(|r| r.value.clone())
            };
            let streams = q.media_streams.as_deref().unwrap_or(&[]);
            let audio: Vec<String> = excerpt
                .rows
                .iter()
                .filter(|r| r.label == self.text.key("Ton"))
                .map(|r| r.value.clone())
                .collect();
            FileOut {
                container: row("Container"),
                video: row("Video"),
                audio,
                subtitle: row("Untertitel").unwrap_or_default(),
                has_subtitle: streams
                    .iter()
                    .any(|s| s.type_.as_deref() == Some("Subtitle")),
            }
        });
        let since = resume_from(i);
        let year_runtime = [
            i.production_year.map(|y| y.to_string()),
            self.text.runtime_line(i.runtime_seconds()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        // The same list and the same default mark as the view model's long press on Play.
        let versions = VersionOption::list(
            i.media_sources.as_deref().unwrap_or_default(),
            &self.words,
            &self.language,
            None,
        )
        .into_iter()
        .map(|o| VersionOut {
            id: o.id,
            label: o.label,
            is_default: o.is_default,
        })
        .collect();
        TitleOut {
            id: i.id.clone(),
            name: i.name.clone(),
            kind: i.type_.clone().unwrap_or_default(),
            secondary_line: self.text.secondary_line(i),
            year_runtime,
            header_image: self.head(i, None, seed),
            header_blur: header_blur_hash(i),
            logo: ImageSelection::logo(i, &self.addresses.now(), 240).map(|u| u.to_string()),
            rating: i.community_rating,
            sharing: i.official_rating.clone(),
            share_link: share_link(i),
            plan_present: plan.is_some(),
            lossless: plan.is_some_and(|p| p.is_lossless()),
            method: plan.map(|p| p.method.raw_value().to_owned()),
            resume_from: since,
            resume_text: since.map(|s| self.text.time_text(s)),
            remaining_time: self.text.resume_slot(i),
            progress: i.watched_share(),
            description: i.overview.clone(),
            direction: i.direction().into_iter().map(str::to_owned).collect(),
            actors: self.people_out(&i.actors()).into_iter().take(12).collect(),
            remembered: i
                .user_data
                .as_ref()
                .and_then(|d| d.is_favorite)
                .unwrap_or(false),
            watched: i.user_data.as_ref().and_then(|d| d.played).unwrap_or(false),
            file,
            backdrop: self.backdrop(i, None, seed),
            versions,
            tile_image: None,
            play_head: Some(self.play_head(i)),
            proof_seed: None,
            seed,
            tmdb: crate::series::tmdb_of(i),
        }
    }

    // ---- series ---------------------------------------------------------------------------------------------------

    /// The series page's answer. What it learned (the full series, its seasons, where the viewer is) is stored for the
    /// account as the view model stores it, so [`Self::series_seed`] opens the next visit complete in frame 1, also after
    /// the process was restarted.
    pub async fn series(&self, id: &str) -> Result<String, ErrorKind> {
        let c = &*self.client;
        let ticket = self
            .cache
            .as_ref()
            .map(|(cache, scope)| cache.ticket(scope));
        let first = c.item(id).await?;
        let (mut hint_id, mut hint_number) = (None, None);
        let series = if first.type_.as_deref() == Some("Episode")
            && let Some(series_id) = first.series_id.clone()
        {
            hint_id = first.season_id.clone();
            hint_number = first.parent_index_number;
            c.item(&series_id).await?
        } else {
            first
        };
        let (checked, seasons) =
            futures_util::future::join(c.state_in_series_checked(&series.id), async {
                c.seasons_of_page(&series.id).await.ok()
            })
            .await;
        let seasons_refused = seasons.is_none();
        let (seasons, offered) = seasons.unzip();
        // A failed state answer is shown as before (the lenient lookup) but never stored.
        let (state, state_known) = match checked {
            Ok(state) => (state, true),
            Err(_) => (c.state_in_series(&series.id).await, false),
        };
        if let (Some((cache, _)), Some(ticket)) = (&self.cache, &ticket) {
            cache.write_title(ticket, &series);
            if state_known && let Some(seasons) = &seasons {
                self.store_shape(ticket, &series.id, |shape| {
                    shape.seasons.clone_from(seasons);
                    shape.state.clone_from(&state);
                });
            }
        }
        let seasons = seasons.unwrap_or_default();
        let selected =
            SeasonSelectionRule::choose(&seasons, hint_id.as_deref(), hint_number, state.as_ref())
                .map(|s| s.id.clone());
        let mut out = self.series_out(&series, state.as_ref(), &seasons, selected, false);
        out.player_seasons = offered.as_deref().map(seasons_out);
        out.seasons_refused = seasons_refused;
        json(&out)
    }

    /// Changes the account's stored shape of series `id` (the one [`Self::series_seed`] and the series view model read).
    fn store_shape(
        &self,
        ticket: &swiftly_cache::Ticket,
        id: &str,
        change: impl FnOnce(&mut crate::series::Shape),
    ) {
        let Some((cache, scope)) = &self.cache else {
            return;
        };
        let mut shape = cache
            .read_json::<crate::series::Shape>(scope, crate::series::SHAPE, id)
            .unwrap_or_default();
        change(&mut shape);
        cache.write_json(ticket, crate::series::SHAPE, id, &shape);
    }

    /// The answer of [`Self::series`] from the series, the viewer's state and the seasons; the seed passes stored ones.
    fn series_out(
        &self,
        series: &Item,
        state: Option<&Item>,
        seasons: &[Item],
        selected: Option<String>,
        seed: bool,
    ) -> SeriesOut {
        let folks: Vec<&Person> = match state.map(|s| s.actors()) {
            Some(list) if !list.is_empty() => list,
            _ => series.actors(),
        };
        let genres = series
            .genres
            .as_ref()
            .filter(|g| !g.is_empty())
            .map(|g| g.iter().take(2).cloned().collect::<Vec<_>>().join(", "));
        SeriesOut {
            season_chevron: crate::series::SEASON_CHEVRON,
            id: series.id.clone(),
            name: series.name.clone(),
            year: series.production_year.map(|y| y.to_string()),
            // One season is counted like any other number ("1 Staffel"), never named: the same rule as the series page's
            // facts line (`series.rs secondary_line`), so the line Start showed does not change once the seasons load.
            season_count: if seasons.is_empty() {
                series.child_count
            } else {
                i64::try_from(seasons.len()).ok()
            },
            genres,
            header_image: self.head(series, state, seed),
            header_blur: header_blur_hash(series),
            logo: ImageSelection::logo(series, &self.addresses.now(), 240).map(|u| u.to_string()),
            rating: series.community_rating,
            sharing: series.official_rating.clone(),
            share_link: share_link(series),
            description: series.overview.clone(),
            remembered: series
                .user_data
                .as_ref()
                .and_then(|d| d.is_favorite)
                .unwrap_or(false),
            watched: series
                .user_data
                .as_ref()
                .and_then(|d| d.played)
                .unwrap_or(false),
            plan_present: false,
            lossless: false,
            method: None,
            state: state.map(|f| StateOut {
                id: f.id.clone(),
                resume: f
                    .user_data
                    .as_ref()
                    .and_then(|d| d.playback_position_ticks)
                    .unwrap_or(0)
                    > 0,
                remaining_time: self.text.resume_slot(f),
                progress: f.watched_share(),
                season: f.parent_index_number,
                episode: f.index_number,
                since: resume_from(f),
                play_head: Some(self.play_head(f)),
            }),
            button_text: self.text.series_button(state, false),
            seasons: seasons_out(seasons),
            player_seasons: None,
            seasons_refused: false,
            selected,
            actors: self.people_out(&folks),
            backdrop: self.backdrop(series, state, seed),
            tile_image: None,
            proof_seed: None,
            seed,
            tmdb: crate::series::tmdb_of(series),
        }
    }

    // ---- episodes -------------------------------------------------------------------------------------------------

    pub async fn episodes(&self, series: &str, season: &str) -> Result<String, ErrorKind> {
        let ticket = self
            .cache
            .as_ref()
            .map(|(cache, scope)| cache.ticket(scope));
        let list = self
            .client
            .episodes_listing(series, (!season.is_empty()).then_some(season))
            .await?;
        // The season's rows are kept in the series' shape, so the next visit lists them in frame 1 (`episodes_seed`).
        if let Some(ticket) = &ticket
            && !season.is_empty()
        {
            self.store_shape(ticket, series, |shape| {
                match shape.episodes.iter_mut().find(|(id, _)| id == season) {
                    Some((_, rows)) => rows.clone_from(&list),
                    None => shape.episodes.push((season.to_owned(), list.clone())),
                }
            });
        }
        let mut images = Vec::with_capacity(list.len());
        for f in &list {
            images.push(self.client.episode_image(f, 220).await);
        }
        json(&self.episode_rows(&list, images))
    }

    /// The episodes the player's episode strip lists (`Kern.playerEpisodes`): only ones with a file. A placeholder
    /// for a missing episode ("Fehlende Folgen zeigen") belongs on the series page, never in the player, where
    /// pressing it would fail to play. Same row shape as [`Self::episodes`].
    pub async fn player_episodes(&self, series: &str, season: &str) -> Result<String, ErrorKind> {
        let list: Vec<Item> = self
            .client
            .episodes(series, (!season.is_empty()).then_some(season))
            .await?
            .into_iter()
            .filter(|f| !f.is_missing_placeholder())
            .collect();
        let mut images = Vec::with_capacity(list.len());
        for f in &list {
            images.push(self.client.episode_image(f, 220).await);
        }
        json(&self.episode_rows(&list, images))
    }

    /// The rows of one season's episode list; `images` is one picture address per episode.
    fn episode_rows(&self, list: &[Item], images: Vec<Option<String>>) -> Vec<EpisodeOut> {
        list.iter()
            .zip(images)
            .map(|(f, image)| {
                let watched = f.user_data.as_ref().and_then(|d| d.played).unwrap_or(false);
                let runtime_min = runtime_minutes(f.runtime_seconds());
                let time = self
                    .text
                    .remaining(f)
                    .or_else(|| self.text.runtime_line(f.runtime_seconds()));
                EpisodeOut {
                    id: f.id.clone(),
                    title: f
                        .index_number
                        .map_or_else(|| f.name.clone(), |n| format!("{n}. {}", f.name)),
                    subline: time,
                    image,
                    image_blur: still_blur_hash(f),
                    progress: if watched { None } else { f.watched_share() },
                    watched,
                    since: resume_from(f),
                    name: f.name.clone(),
                    number: f.index_number,
                    runtime_min,
                    remaining_time: self.text.remaining(f),
                    play_head: Some(self.play_head(f)),
                    missing: f.is_missing_placeholder(),
                    overview: f.overview.clone().filter(|o| !o.is_empty()),
                    rating: f
                        .community_rating
                        .filter(|r| *r > 0.0)
                        .map(|r| crate::rating_text(r, self.text.locale().language())),
                }
            })
            .collect()
    }

    // ---- similar titles and extras, trailers ---------------------------------------------------------------------

    pub async fn title_field(&self, id: &str) -> Result<String, ErrorKind> {
        let c = &*self.client;
        let own = c.item(id).await.ok();
        let (alike, addition) = futures_util::future::join(c.similar(id, 12), c.extras(id)).await;
        let similar_failed = alike.is_err();
        let silent = alike.as_ref().is_err_and(server_silent);
        let raw = alike.unwrap_or_default();
        let similar: Vec<Item> = match &own {
            Some(own) => {
                ListRules::without_double(&crate::title_text::similar_cleaned(&raw, own, 12))
            }
            None => ListRules::without_double(&raw),
        };
        json(&FieldOut {
            similar_failed,
            silent,
            similar: keyed(similar.iter().map(|i| self.tile(i)).collect()),
            extras: {
                let extras = addition.unwrap_or_default();
                let keys = unique_keys(extras.iter().map(|e| e.id.clone()).collect());
                extras
                    .iter()
                    .zip(keys)
                    // The same tile as the detail model's extras (`client.tile`, a poster-grid tile: the primary picture and
                    // the year line), which the iPhone shows (`ExtraEntry` with `RustTileLook`): no runtime line, no backdrop.
                    .map(|(e, row_key)| {
                        let tile = self.tile(e);
                        ExtraOut {
                            id: e.id.clone(),
                            row_key,
                            name: e.name.clone(),
                            image: tile.poster,
                            runtime: tile.subline,
                        }
                    })
                    .collect()
            },
        })
    }

    pub async fn trailers(&self, id: &str, can_open_web: bool) -> String {
        let c = &*self.client;
        let candidates = if can_open_web && let Ok(item) = c.item(id).await {
            let files = c.trailers(id).await.unwrap_or_default();
            trailer_candidates(&files, item.remote_trailers.as_deref(), true)
        } else {
            let files = c.trailers(id).await.unwrap_or_default();
            trailer_candidates(&files, None, false)
        };
        let out: Vec<TrailerOut> = candidates
            .into_iter()
            .map(|cand| match cand {
                TrailerCandidate::File(t) => TrailerOut {
                    kind: "datei",
                    id: Some(t.id.clone()),
                    name: Some(t.name.clone()),
                    image: ImageSelection::landscape(&t, &self.addresses.now(), 600)
                        .map(|l| l.url.to_string()),
                    runtime: self.text.runtime_line(t.runtime_seconds()),
                    address: None,
                },
                TrailerCandidate::Web(url) => TrailerOut {
                    kind: "web",
                    id: None,
                    name: None,
                    image: None,
                    runtime: None,
                    address: Some(url.to_string()),
                },
            })
            .collect();
        serde_json::to_string(&out).unwrap_or_else(|_| "[]".into())
    }

    // ---- person ---------------------------------------------------------------------------------------------------

    pub async fn person(&self, id: &str) -> Result<String, ErrorKind> {
        let c = &*self.client;
        let (own, inquiry) = futures_util::future::join(
            async {
                DetailServer::items(
                    c,
                    &ItemsQuery {
                        limit: 60,
                        sort_by: "ProductionYear,SortName".into(),
                        sort_order: "Descending".into(),
                        recursive: true,
                        include_item_types: vec!["Movie".into(), "Series".into()],
                        person_ids: vec![id.into()],
                        ..ItemsQuery::default()
                    },
                )
                .await
                .map(|a| ListRules::without_double(&a.items))
            },
            async { c.item(id).await.ok() },
        )
        .await;
        let disrupted = own.is_err();
        let failure = own
            .as_ref()
            .err()
            .and_then(|e| crate::legacy_failure_word(&crate::legacy_failure_message(e)));
        let title = own.unwrap_or_default();
        let mut banner: Vec<String> = title
            .iter()
            .filter_map(|t| {
                ImageSelection::header(t, &self.addresses.now(), 1200).map(|u| u.to_string())
            })
            .collect();
        if banner.is_empty()
            && let Some(first) = title.first()
        {
            let mut episode: Option<Item> = None;
            if first.type_.as_deref() == Some("Series") {
                if let Ok(Some(next)) = c.next_episode_series(&first.id).await {
                    episode = Some(next);
                }
                if episode.is_none() {
                    episode = c
                        .episodes(&first.id, None)
                        .await
                        .ok()
                        .and_then(|e| e.into_iter().next());
                }
            }
            if let Some(url) = ImageSelection::header_with_fallback(
                first,
                episode.as_ref(),
                &self.addresses.now(),
                1200,
            ) {
                banner = vec![url.to_string()];
            }
        }
        let image = inquiry
            .as_ref()
            .and_then(|i| i.image_tags.as_ref())
            .and_then(|t| t.get("Primary"))
            .and_then(|mark| {
                self.addresses.now().construct(
                    id,
                    Art::Poster,
                    Some(mark.as_str()),
                    ImageMetric::AtMostHigh(300),
                )
            })
            .map(|u| u.to_string());
        let born = inquiry
            .as_ref()
            .and_then(|i| i.premiere_date.as_deref())
            .and_then(|raw| {
                let day: String = raw.chars().take(10).collect();
                let parts: Vec<i64> = day.split('-').filter_map(|p| p.parse().ok()).collect();
                (day.chars().count() >= 10 && parts.len() == 3)
                    .then(|| format!("{:04}-{:02}-{:02}", parts[0], parts[1], parts[2]))
            });
        json(&PersonPageOut {
            description: inquiry.as_ref().and_then(|i| i.overview.clone()),
            born,
            place: inquiry
                .as_ref()
                .and_then(|i| i.production_locations.as_ref())
                .and_then(|l| l.iter().find(|p| !p.is_empty()).cloned()),
            image,
            banner,
            title: keyed(title.iter().map(|t| self.tile(t)).collect()),
            tmdb: inquiry
                .as_ref()
                .and_then(|i| i.provider_ids.as_ref())
                .and_then(|m| m.get("Tmdb"))
                .and_then(|t| t.parse().ok()),
            disrupted,
            failure,
        })
    }

    // ---- the shuffled run and the small writes --------------------------------------------------------------------

    /// The episode after `episode` in the same series ("" if none follows); a shuffled run keeps its own order.
    pub async fn episode_after(&self, episode: &str, series: &str) -> String {
        let run = self.locked(|s| match &s.run {
            Some(run) if run.contains(episode) => Some(run.clone()),
            _ => {
                s.run = None;
                None
            }
        });
        if let Some(run) = run {
            return run
                .next_after(episode)
                .map(|i| i.id.clone())
                .unwrap_or_default();
        }
        self.client
            .episode_post(episode, series)
            .await
            .ok()
            .flatten()
            .map(|i| i.id)
            .unwrap_or_default()
    }

    /// "Play shuffled" on a series: mixes all episodes once and returns the first one ("" if none).
    pub async fn shuffle_start(&self, series: &str) -> String {
        let Ok(all) = self.client.episodes(series, None).await else {
            return String::new();
        };
        if all.is_empty() {
            return String::new();
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let run = ShuffleRun::mixed(all, &mut Clock(seed));
        let first = run
            .episodes
            .first()
            .map(|i| i.id.clone())
            .unwrap_or_default();
        self.locked(|s| s.run = Some(run));
        first
    }

    /// The ids of the shuffled run, in order (the player's run).
    pub fn run_ids(&self) -> Vec<String> {
        self.locked(|s| {
            s.run
                .as_ref()
                .map(|r| r.episodes.iter().map(|i| i.id.clone()).collect())
                .unwrap_or_default()
        })
    }

    async fn request(&self, result: Result<(), ErrorKind>) -> String {
        match result {
            Ok(()) => String::new(),
            Err(e) => crate::legacy_detail::error_text(&self.text, &e),
        }
    }

    pub async fn remember(&self, id: &str, on: bool) -> String {
        let done = self.client.set_watchlist(id, on).await;
        if let (Ok(()), Some((cache, scope))) = (&done, self.cache.as_ref()) {
            cache.note_remembered(scope, id, on);
        }
        self.request(done).await
    }

    pub async fn watched(&self, id: &str, on: bool) -> String {
        self.request(self.client.set_watched(id, on).await).await
    }

    pub async fn metadata_refresh(&self, id: &str) -> String {
        self.request(self.client.metadata_refresh(id).await).await
    }

    /// `Kern.fromContinueWatchingTake`: empty means done, otherwise the sentence for the failure. A refusal is
    /// always the one sentence of the home page's own removal (`HomeIntent::RemoveFromContinue`), never the
    /// server's error text, so every host shows the same hint.
    #[allow(clippy::wrong_self_convention)] // name mirrors `Kern.fromContinueWatchingTake`
    pub async fn from_continue_watching_take(&self, id: &str) -> String {
        match self.client.point_back_set(id).await {
            Ok(()) => String::new(),
            Err(_) => self.words.title("Das Entfernen hat nicht geklappt."),
        }
    }

    /// `Kern.plan`: `{"lossless":..,"methode":..}` or `{}` when the server names no plan.
    pub async fn plan_answer(&self, id: &str) -> String {
        let limit = self.limit();
        match self.client.plan(id, limit).await {
            Ok(Some(p)) => {
                self.remember_proof(id, &p, String::new());
                format!(
                    r#"{{"lossless":{},"methode":{}}}"#,
                    p.is_lossless(),
                    serde_json::to_string(p.method.raw_value()).unwrap_or_default()
                )
            }
            _ => "{}".into(),
        }
    }

    /// `Kern.loadSelectionEpisodes`: `[{"id","name","gesehen","bytes","ticks"}]`; a failed call is an error, not an empty list.
    pub async fn load_selection_episodes(
        &self,
        series: &str,
        season: &str,
    ) -> Result<String, ErrorKind> {
        let list = self
            .client
            .episodes(series, (!season.is_empty()).then_some(season))
            .await?;
        let rows: Vec<LoadSelectionEpisodeOut> = list
            .iter()
            .map(|f| LoadSelectionEpisodeOut {
                bytes: f
                    .media_sources
                    .as_ref()
                    .and_then(|m| m.first())
                    .and_then(|m| m.size)
                    .unwrap_or(0),
                id: f.id.clone(),
                name: f.name.clone(),
                watched: f.user_data.as_ref().and_then(|d| d.played).unwrap_or(false),
                ticks: f.run_time_ticks.unwrap_or(0),
            })
            .collect();
        json(&rows)
    }
}

/// `coreErrorText`: the sentence for an error.
pub(crate) fn error_text(text: &TitleText, e: &ErrorKind) -> String {
    swiftly_l10n::error_text::page_error(&swiftly_l10n::Translator::new(text.locale()), e)
}
