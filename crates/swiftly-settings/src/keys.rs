//! Every persisted key, with the default and the Swift `file:line` it comes from.
//!
//! Paths are relative to the repository root (`Sources/...` is the app,
//! `Packages/JellyfinKit/...` the package; `JK` below stands for
//! `Packages/JellyfinKit/Sources/JellyfinKit`). The names are the German keys devices already
//! hold; **never rename one**. `Option<T>` marks a setting without a default in Swift ("never
//! set" is a state of its own).

use crate::key::{Key, KeyInfo, Scope, SettingValue};
use std::collections::BTreeMap;

macro_rules! keys {
    ($( $(#[$m:meta])* $id:ident : $t:ty = $def:expr, $name:literal, $scope:ident, $src:literal; )*) => {
        $( $(#[$m])* pub const $id: Key<$t> = Key::new($name, { const D: <$t as SettingValue>::Const = $def; D }, Scope::$scope, $src); )*

        /// The registry of all fixed keys, in definition order.
        pub const ALL: &[KeyInfo] = &[
            $( KeyInfo {
                name: $name,
                value_type: <$t as SettingValue>::TYPE,
                default: stringify!($def),
                scope: Scope::$scope,
                source: $src,
            }, )*
        ];
    };
}

/// Whose values the device-wide profile settings hold at the moment (an account key).
pub const PROFILE_IN_FRONT: &str = "profileSlotsOwner";

keys! {
    // ---- Player and playback ----
    /// Technical badge in the player. Readers: iOS `PlayerScreen.swift:30`, mac `:66`, tvOS `:31`.
    TECHNIKSCHILD: bool = false, "technikschild", Synced, "Sources/Shared/PlaybackSettingsView.swift:120";
    /// Measure mode of the technical badge.
    TECHNIKSCHILD_MESSEN: bool = false, "technikschildMessen", Device, "Sources/Shared/TechBadge.swift:63";
    /// "Next episode" lists series whose last episode was watched again (`EnableRewatching`). Synced.
    NAECHSTE_WIEDERSCHAUEN: bool = false, "naechsteWiederschauen", Synced, "Sources/Shared/PlaybackSettingsView.swift:122";
    /// Days a series stays in "next episode" (0 to 1000, Jellyfin Web's 365). Synced.
    NAECHSTE_MAX_TAGE: i64 = 365, "naechsteMaxTage", Synced, "Sources/Shared/PlaybackSettingsView.swift:122";
    /// Skip intro and credits automatically. Synced.
    INTRO_ABSPANN_AUTO: bool = false, "introAbspannAuto", Synced, "Sources/Shared/PlaybackSettingsView.swift:122";
    /// Show the end time in the player (`PlayerEndTime.key`). Synced.
    ENDZEIT_IM_PLAYER: bool = false, "endzeitImPlayer", Synced, "Sources/Shared/PlayRequest.swift:237";
    /// Hide the "Next episode" button in the player. Autoplay and the countdown card stay as set. Synced.
    NAECHSTE_KNOPF_AUS: bool = false, "naechsteKnopfAus", Synced, "Sources/Shared/PlaybackSettingsView.swift:122";
    /// Fill the frame (crop to the screen).
    BILDFUELLEND: bool = false, "bildfuellend", Device, "Sources/iOS/PlayerScreen.swift:36";
    /// Picture format: "original", "zoom" or "fill" (`PictureMode::key`). Replaces `bildfuellend`, which is read once as "fill" when this is unset.
    BILDFORMAT: String = "original", "bildformat", Device, "Sources/iOS/PlayerScreen.swift:47";
    /// Lock landscape. Default also `AppModel.swift:674`.
    QUERFORMAT_FEST: bool = true, "querformatFest", Device, "Sources/iOS/PlayerScreen.swift:215";
    /// Rewind seconds; options `SKIP_SECONDS_LEVELS`. Store default `AppModel.swift:720`. Synced.
    ZURUECK_SEK: i64 = 10, "zurueckSek", Synced, "Sources/Shared/AppModel.swift:720";
    /// Forward seconds; options `SKIP_SECONDS_LEVELS`. Store default `AppModel.swift:721`. Synced.
    VOR_SEK: i64 = 10, "vorSek", Synced, "Sources/Shared/AppModel.swift:721";
    /// Player volume (macOS only).
    PLAYER_LAUTSTAERKE: f64 = 1.0, "playerLautstaerke", Device, "Sources/macOS/PlayerScreen.swift:85";
    /// Volume before mute (macOS only).
    PLAYER_LAUTSTAERKE_DAVOR: f64 = 1.0, "playerLautstaerkeDavor", Device, "Sources/macOS/PlayerScreen.swift:86";
    /// Always Direct Play; per server, falls back to the device-wide key (`AppModel.swift:239-240`, default `:672`).
    IMMER_DIRECT_PLAY: bool = true, "immerDirectPlay", DevicePerServer, "Sources/Shared/AppModel.swift:239";
    /// Bitrate limit in Mbit/s, 0 = unlimited; per server (`AppModel.swift:241-242`, default `:673`).
    BITRATEN_GRENZE: i64 = 0, "bitratenGrenze", DevicePerServer, "Sources/Shared/AppModel.swift:241";
    /// Bitrate limit in Mbit/s on mobile data, 0 = unlimited, -1 = as on Wi-Fi (`bitratenGrenze`); per server, this device only.
    BITRATEN_GRENZE_MOBIL: i64 = -1, "bitratenGrenzeMobil", DevicePerServer, "Sources/Shared/AppModel.swift:241 (new in Rust, no Swift key)";
    /// Match the display frame rate to the film (tvOS only).
    BILDRATE_ANPASSEN: bool = true, "bildrateAnpassen", Device, "Sources/tvOS/ProfileView.swift:15";
    /// Startup measurement (read `VLCPlayer.swift:157,159`; no writer found).
    STARTMESSUNG: bool = true, "startmessung", Device, "Sources/Shared/VLCPlayer.swift:157";
    /// Subtitle look as JSON data (`SubtitleLook`); unset = built-in look. Synced.
    UT_AUSSEHEN: Option<Vec<u8>> = (), "utAussehen", Synced, "Sources/Shared/AppModel.swift:693";
    /// Automatic subtitles: a subtitle in the wanted language when the audio is not in it. On by default; the track rule
    /// (`AUTOMATIC_SUBTITLES_DEFAULT` in `swiftly-playback`) holds the same value for hosts that read the raw store. Synced.
    UT_AUTO: bool = true, "utAuto", Synced, "Sources/Shared/AppModel.swift:683";
    /// One-time migration flag for `utAuto` (`AppModel.swift:685-688`).
    UT_AUTO_NACHGEZOGEN: bool = false, "utAutoNachgezogen", Device, "Sources/Shared/AppModel.swift:685";
    /// The accounts (their keys) for which `utAuto` is off on this device until somebody chooses: those that were signed in when
    /// the app took over from 1.0.9, which had automatic subtitles off as it came. No choice of a person's, so it stays on the
    /// device and is never sent to the account; whoever signs in later has the app's default.
    UT_AUTO_AUS_FUER: Vec<String> = &[], "utAutoAusFuer", Device, "Sources/Shared/AppModel.swift:683 (new in Rust, no Swift key)";
    /// Audio language, empty = as the file. Synced.
    TON_SPRACHE: String = "", "tonSprache", Synced, "Sources/Shared/AppModel.swift:680";
    /// Subtitle language, empty = off or default. Synced.
    UT_SPRACHE: String = "", "utSprache", Synced, "Sources/Shared/AppModel.swift:681";
    /// Next episode automatically; **unset** follows the account (`AppModel.swift:696`). Synced.
    NAECHSTE_AUTO: Option<bool> = (), "naechsteAuto", Synced, "Sources/Shared/AppModel.swift:696";
    /// Remembered subtitle choice per title (dictionary keyed by `account|seriesId ?? id`). The
    /// value shape is not documented (see NOTES.md); held as a string map.
    UT_JE_TITEL: Option<BTreeMap<String, String>> = (), "utJeTitel", Synced, "Packages/JellyfinKit/Sources/JellyfinKit/TrackRule.swift:180";
    /// Remembered audio choice per title (same shape as `utJeTitel`).
    TON_JE_TITEL: Option<BTreeMap<String, String>> = (), "tonJeTitel", Synced, "Packages/JellyfinKit/Sources/JellyfinKit/TrackRule.swift:181";
    /// Buffer level, raw of `BufferLevel`: `normal`, `schlecht` or `sehrSchlecht`. `AppModel.swift:157,717-718`.
    PUFFERSTUFE: String = "normal", "pufferstufe", Device, "Sources/Shared/AppModel.swift:717";

    // ---- Display, home, library ----
    /// Show the title as a logo. Synced.
    TITEL_ALS_LOGO: bool = false, "titelAlsLogo", Synced, "Sources/Shared/AppearanceView.swift:19";
    /// Progress bars on tiles (`Style.swift:761`, default `AppModel.swift:675`). Synced.
    FORTSCHRITT: bool = true, "fortschritt", Synced, "Sources/Shared/Style.swift:761";
    /// Watchlist shown. Synced.
    MERKLISTE_AN: bool = true, "merklisteAn", Synced, "Sources/Shared/AppModel.swift:676";
    /// Alphabet strip in lists. Synced.
    ALPHABET_AN: bool = true, "alphabetAn", Synced, "Sources/Shared/AppModel.swift:677";
    /// Show who watched on title pages. Not synced.
    GESEHEN_VON_AN: bool = true, "gesehenVonAn", Synced, "Sources/Shared/AppModel.swift:678";
    /// Servers for "Gesehen von". Not synced.
    GESEHEN_VON_SERVER: Vec<String> = &[], "gesehenVonServer", Device, "Sources/Shared/AppModel.swift:679";
    /// New arrivals as two separate rows. Synced.
    NEU_GETRENNT: bool = true, "neuGetrennt", Synced, "Sources/Shared/AppModel.swift:699";
    /// Seerr: show the "is here" banner on Home when a request has arrived in the library (and look for arrivals at all). Synced.
    SEERR_ARRIVAL_HINT: bool = true, "seerrArrivalHint", Synced, "Sources/Shared/SeerrSettingsView.swift:1 (new in Rust, no Swift key)";
    /// The "Anfragen" switch of the profile's "Funktionen" group: off hides the Seerr entry on "Server und Abgleich" (`AppModel.showsSeerrSettings`). On by default. Not synced.
    ANFRAGEN_AN: bool = true, "anfragenAn", Device, "Sources/Shared/ProfileGroups.swift:17";
    /// Swiftly Connect: this device shows what plays on the others and is shown to them. Off: it plays for itself. Not synced.
    SWIFTLY_CONNECT: bool = true, "swiftlyConnect", Device, "Sources/Shared/ProfileGroups.swift:55";
    /// Seerr: the "Meine Anfragen" rail as a Start page section. Off until switched on. Synced.
    SEERR_REQUESTS_RAIL: bool = false, "seerrRequestsRail", Synced, "Sources/Shared/AppearanceView.swift:1 (new in Rust, no Swift key)";
    /// Seerr: ids of the arrival banners the user closed (request ids as text, newest last). Synced; the lists of two devices merge as a union (never last-writer-wins), capped at `sync::MAX_DISMISSED`.
    SEERR_ARRIVAL_DISMISSED: Vec<String> = &[], "seerrArrivalDismissed", Synced, "Sources/Shared/SeerrSettingsView.swift:1 (new in Rust, no Swift key)";
    /// Seerr: the stack of arrival banners was left open. Not synced.
    SEERR_ARRIVAL_EXPANDED: bool = false, "seerrArrivalExpanded", Device, "Sources/Shared/SeerrBridge+Library.swift:56";
    /// Home rails, `StartRail` raw values. Synced.
    START_REIHEN: Vec<String> = &[], "startReihen", Synced, "Sources/Shared/AppModel.swift:705";
    /// Hidden home rails. Synced.
    START_AUS: Vec<String> = &[], "startAus", Synced, "Sources/Shared/AppModel.swift:713";
    /// Genre rails. Synced.
    START_GENRES: Vec<String> = &[], "startGenres", Synced, "Sources/Shared/AppModel.swift:715";
    /// Genres as chips instead of rails. Synced.
    GENRE_CHIPS: bool = false, "genreChips", Synced, "Sources/Shared/AppModel.swift:714";
    /// Chosen home libraries (JSON data, `StartLibraries`); per server and synced per server (`AppModel.swift:243,716`).
    START_BIBLIOTHEKEN: Option<Vec<u8>> = (), "startBibliotheken", SyncedPerServer, "Sources/Shared/AppModel.swift:716";
    /// Libraries switched OFF on the Darstellung page (view ids), per server and profile, synced. Stores the off ones, so a new library is on.
    BIBLIOTHEKEN_AUS: Vec<String> = &[], "bibliothekenAus", SyncedPerServer, "Sources/Shared/AppearanceView.swift:1 (new in Rust, no Swift key)";
    /// The order of the libraries in the Mac, Windows and Linux sidebar (view ids, first on top), per server and profile, synced. Libraries not listed follow in server order; the hidden ones stay in `bibliothekenAus`. New.
    SEITENLEISTE_BIBLIOTHEKEN: Vec<String> = &[], "seitenleisteBibliotheken", SyncedPerServer, "Sources/macOS/MainView.swift:1211 (new in Rust, no Swift key)";
    /// Seerr: where it is (address and gateway headers, JSON `SeerrServerConfig`), stored with the media server
    /// (`seerrServer|<server>`). Each profile's own: a switch parks it, and no other profile inherits it. No session in it. Synced.
    SEERR_SERVER: Option<Vec<u8>> = (), "seerrServer", SyncedPerServer, "Sources/Shared/SeerrSettingsView.swift:1 (new in Rust, no Swift key)";
    /// Seerr: who finds it and signs in, "auto" or "manual". A profile's own choice, stored with the media server profile (synced per server),
    /// so every device of the profile opens the Seerr page in the same mode. Never a password or a Seerr token.
    SEERR_MODUS: String = "auto", "seerrModus", SyncedPerServer, "Sources/Shared/SeerrSettingsView.swift:32";
    /// DroppedNeedle (music requests): where it is (address and gateway headers, JSON `DnServerConfig`). Set up once for a media server and stored with that server
    /// (`droppedneedleServer|<server>`); the session is never in it. Synced like `seerrServer`.
    DROPPEDNEEDLE_SERVER: Option<Vec<u8>> = (), "droppedneedleServer", SyncedPerServer, "Sources/Shared/SeerrSettingsView.swift:1 (new in Rust, no Swift key)";
    /// One order for the fixed home rows, the library rows (`library:<id>`) and collection rows, per server. Synced:
    /// a profile moved its rows on one device and the other kept the old library order (only `startReihen` travelled).
    START_REIHENFOLGE: Vec<String> = &[], "startReihenfolge", SyncedPerServer, "Sources/Shared/AppModel.swift:716 (new in Rust, no Swift key)";
    /// Search history, one term per line. The per-account form is `search_history_key`.
    LETZTE_SUCHEN: String = "", "letzteSuchen", Device, "Packages/JellyfinKit/Sources/JellyfinKit/SearchHistory.swift:13";
    /// Ask for the profile at launch (tvOS); unset = on.
    ASK_PROFILE_AT_LAUNCH: bool = true, "askProfileAtLaunch", Device, "Sources/tvOS/ProfilePickerView.swift:14";
    /// Server name cache (tvOS).
    SERVER_NAMEN_CACHE: Option<BTreeMap<String, String>> = (), "serverNamenCache", Device, "Sources/tvOS/ProfilePickerView.swift:56";
    /// Remembered genre filter of the watchlist (absent = all genres).
    GATTUNG_MERKLISTE: Option<String> = (), "gattung.merkliste", Device, "Sources/Shared/WatchlistModel.swift:37";

    // ---- Downloads ----
    /// Downloads switched on. Device only (`AppModel.swift:178-186`, default `:722`).
    DOWNLOADS_AN: bool = false, "downloadsAn", Device, "Sources/Shared/AppModel.swift:722";
    /// Downloads only over Wi-Fi. Never synced (test `SettingsSyncTests.swift:91`).
    NUR_UEBER_WLAN: bool = true, "nurUeberWLAN", Device, "Sources/Shared/AppModel.swift:723";
    /// Download the next episode automatically.
    NAECHSTE_FOLGE_LADEN: bool = false, "naechsteFolgeLaden", Device, "Sources/Shared/DownloadManager.swift:265";

    // ---- Lists and deleting ----
    /// Hide series without episodes in libraries, home rows and search. On unless switched off. Read by the core
    /// (`swiftly_model::switches`), set from the settings view model.
    LEERE_SERIEN_AUSBLENDEN: bool = true, "leereSerienAusblenden", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";
    /// Lock "Vom Server löschen" (children, guests, shared devices). Read by the core (`swiftly_model::switches`).
    LOESCHEN_SPERREN: bool = false, "loeschenSperren", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";
    /// Show the episodes (and seasons) the server lists without a file, dimmed and not playable. Off unless switched
    /// on. Read by the core (`swiftly_model::switches`), set from the settings view model.
    FEHLENDE_FOLGEN_AN: bool = false, "fehlendeFolgenAn", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";
    /// Episodes in lists show their own image instead of the series poster. Off unless switched on. Read by the
    /// core (`swiftly_model::switches`), set from the settings view model.
    FOLGENBILD_IN_LISTEN: bool = false, "folgenbildInListen", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";

    /// "Continue Watching" and "Next Up" as one row on Home (roadmap SP-050). Off unless switched on. Read by the home
    /// view model's prefs (`HomePrefs::one_row`).
    WEITERSCHAUEN_EINE_REIHE: bool = false, "weiterschauenEineReihe", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";

    /// Collection tiles use the landscape picture (Thumb or Backdrop) of the collection. Off unless switched on. Read by the
    /// core (`swiftly_model::switches`), set from the settings view model.
    SAMMLUNGEN_QUER: bool = false, "sammlungenQuer", Synced, "Sources/Shared/SettingsView.swift:50 (new in Rust, no Swift key)";

    // ---- Sync, account, misc ----
    /// Keep settings equal across devices. On by default.
    EINSTELLUNGEN_SYNC: bool = true, "einstellungenSync", Device, "Sources/Shared/SettingsSyncRun.swift:24";
    /// Milliseconds since 1970 of the last local change or adoption.
    EINSTELLUNGEN_SYNC_ZEIT: Option<f64> = (), "einstellungenSyncZeit", Device, "Sources/Shared/SettingsSyncRun.swift:25";
    /// The account the device last synced with.
    EINSTELLUNGEN_SYNC_KONTO: Option<String> = (), "einstellungenSyncKonto", Device, "Sources/Shared/SettingsSyncRun.swift:26";
    /// Milliseconds since 1970 of the server copy last seen.
    EINSTELLUNGEN_SYNC_SERVER: Option<f64> = (), "einstellungenSyncServer", Device, "Sources/Shared/SettingsSyncRun.swift:27";
    /// Milliseconds since 1970 of the last settings sync run that ended well (applied, pushed or already equal).
    EINSTELLUNGEN_SYNC_ABGEGLICHEN: Option<f64> = (), "einstellungenSyncAbgeglichen", Device, "Sources/Shared/SettingsSyncRun.swift:25 (new in Rust, no Swift key)";
    /// The last server entry (data).
    LETZTER_SERVER: Option<Vec<u8>> = (), "letzterServer", Device, "Sources/Shared/LoginModel.swift:21";
    /// Queued reports (data); semantics not documented.
    NACHMELDUNGEN: Option<Vec<u8>> = (), "nachmeldungen", Device, "Sources/Shared/AppModel.swift:2456";
    /// Per server (`host[:port]`): the answer to "this server is not encrypted, connect anyway?" as JSON `{server: "allow"|"decline"}`. Device only, never synced (u7-9, new in Rust, no Swift key).
    UNSICHERE_SERVER: String = "", "unsichereServer", Device, "Sources/Shared/LoginModel.swift:21 (new in Rust, no Swift key)";
    /// Discord indicator.
    DISCORD_ANZEIGEN: bool = false, "discordAnzeigen", Device, "Sources/Shared/AppModel.swift:719";
    /// Size of the desktop interface in percent (90, 100, 115, 130), multiplied onto the scale factor of the OS. Desktop only, this device only.
    OBERFLAECHE_GROESSE: i64 = 100, "oberflaecheGroesse", Device, "Sources/Shared/AppearanceView.swift:19 (new in Rust, no Swift key; desktop only)";
    /// The Discord hint was shown once.
    DISCORD_HINWEIS_GEZEIGT: bool = false, "discordHinweisGezeigt", Device, "Sources/Shared/AppModel.swift:2393";
    /// App version for which the rating question was last asked.
    BEWERTUNG_FASSUNG: Option<String> = (), "bewertungFassung", Device, "Sources/Shared/AppModel.swift:2383";
    /// Count of finished plays for the rating question.
    BEWERTUNG_FERTIG: i64 = 0, "bewertungFertig", Device, "Sources/Shared/AppModel.swift:2373";
    /// App version whose What's New sheet was seen (`WhatsNew.lastSeenKey`).
    WHATSNEW_LAST_SEEN: Option<String> = (), "whatsnew.lastSeen", Device, "Packages/JellyfinKit/Sources/JellyfinKit/WhatsNew.swift:81";

    // ---- Look ----
    /// Selected look (JSON data, `LookSelection`).
    LOOK_SELECTION: Option<Vec<u8>> = (), "look.selection", Device, "Sources/Shared/LookStore.swift:36";
    /// Owned looks (ids).
    LOOK_OWNED: Vec<String> = &[], "look.owned", Device, "Sources/Shared/LookStore.swift:37";
    /// Gift offers already made (`LookGiftSheet.swift:119-126`).
    LOOK_GIFT_OFFERED: Vec<String> = &[], "look.gift.offered", Device, "Sources/Shared/LookGiftSheet.swift:119";
    /// Look effects on.
    LOOK_EFFECTS: bool = true, "look.effects", Device, "Sources/Shared/LookStore.swift:39";
    /// Debug: force the seasonal look.
    LOOK_DEBUG_SEASON: bool = false, "look.debug.season", Device, "Sources/Shared/LookStore.swift:399";

    // ---- Music ----
    /// Music: highest stream quality on Wi-Fi in kbit/s, 0 = the original. A network setting, so it stays on the device.
    QUALITY_WIFI_KBPS: i64 = 0, "quality.wifi_kbps", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: highest stream quality on a mobile network in kbit/s, 0 = the original. Stays on the device.
    QUALITY_CELLULAR_KBPS: i64 = 256, "quality.cellular_kbps", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: level the loudness of songs (`loudness::level`, by album on albums). Synced.
    PLAYBACK_LOUDNESS_LEVELLING: bool = true, "playback.loudness_levelling", Synced, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: show lyrics (`MusicSource::lyrics`). Synced.
    PLAYBACK_LYRICS: bool = true, "playback.lyrics", Synced, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: when the server has no lyrics, ask LrcLib (lrclib.net) with artist, title, album and length. Synced.
    PLAYBACK_LYRICS_ONLINE: bool = true, "playback.lyrics_online", Synced, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: report plays to the server (`scrobble`: half the song or four minutes). Synced.
    PLAYBACK_SCROBBLE: bool = true, "playback.scrobble", Synced, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: seconds of crossfade between songs, 0 = off (exact gapless), at most 12. Songs that follow each other on one album never fade. Stays on the device.
    PLAYBACK_CROSSFADE_S: i64 = 0, "playback.crossfade_s", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: equalizer preset (`off`, `bass`, `treble`, `vocal`, `acoustic`, `electronic`, `headphones`, `custom`). Stays on the device: it depends on the speakers or headphones.
    PLAYBACK_EQ_PRESET: String = "off", "playback.eq_preset", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: the user's own equalizer curve, ten dB values (31 Hz to 16 kHz) separated by commas.
    PLAYBACK_EQ_CUSTOM: String = "", "playback.eq_custom", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: download only over Wi-Fi (`offline/machine.rs`). Never synced, like `nurUeberWLAN`.
    OFFLINE_WIFI_ONLY: bool = true, "offline.wifi_only", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: smart downloads keep songs on the device up to this many GB (0 = off; 5, 10, 25, 50 or 100). Disk is per device, so it never syncs.
    SMART_BUDGET_GB: i64 = 0, "smart.budget_gb", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: smart downloads load Lieblingssongs.
    SMART_FAVOURITES: bool = true, "smart.favourites", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: smart downloads load recently heard songs.
    SMART_RECENT: bool = true, "smart.recent", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: smart downloads load often heard songs.
    SMART_FREQUENT: bool = true, "smart.frequent", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: smart downloads load newly added songs.
    SMART_NEW: bool = true, "smart.new", Device, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";
    /// Music: colour the pages from the cover; off keeps them neutral. Synced.
    APPEARANCE_COVER_TINT: bool = true, "appearance.cover_tint", Synced, "Sources/Music/iOS/Settings/MusicSettingsScreen.swift:1 (new in Rust, no Swift key)";

    // ---- Support ----
    /// Support status (JSON; stored as data or string, read leniently).
    SUPPORT_STATUS: Option<Vec<u8>> = (), "support.status", Device, "Packages/JellyfinKit/Sources/JellyfinKit/SupportStatus.swift:159";
    /// Support usage (watched seconds, first launch; JSON).
    SUPPORT_USAGE: Option<Vec<u8>> = (), "support.usage", Device, "Packages/JellyfinKit/Sources/JellyfinKit/SupportStatus.swift:160";
    /// Support prompt history (sheet dates; JSON).
    SUPPORT_PROMPT_HISTORY: Option<Vec<u8>> = (), "support.promptHistory", Device, "Packages/JellyfinKit/Sources/JellyfinKit/SupportStatus.swift:161";
    /// Kind of support: monthly, lifetime or tip (`SupportStatus.swift:164-165`).
    SUPPORT_PLAN: Option<String> = (), "support.plan", Device, "Packages/JellyfinKit/Sources/JellyfinKit/SupportStatus.swift:164";
    /// Supporter key (`SupporterKeyKeeper.keyStorageKey`).
    SUPPORT_KEY: Option<String> = (), "support.key", Device, "Packages/JellyfinKit/Sources/Direct/KeyKeeper.swift:43";
    /// When the supporter key was last checked (`SupporterKeyKeeper.checkedStorageKey`); stored type not documented.
    SUPPORT_KEY_CHECKED: Option<String> = (), "support.keyChecked", Device, "Packages/JellyfinKit/Sources/Direct/KeyKeeper.swift:44";
    /// The profile intro of the support preview was shown (`SupportFlow.swift:42,139`).
    SUPPORT_PREVIEW_PROFILE_INTRO_SHOWN: bool = false, "support.preview.profileIntroShown", Device, "Sources/Shared/SupportFlow.swift:42";
    /// Debug: simulate purchases.
    SUPPORT_DEBUG_SIMULATE_PURCHASES: bool = false, "support.debug.simulatePurchases", Device, "Sources/Shared/SupportModel.swift:164";

    // ---- Live TV (new in Rust, no Swift key; the names are never renamed) ----
    /// The last two channels played, as JSON `{last, previous}` of channel ids (Z-5), per server.
    LIVE_LETZTER_SENDER: Option<String> = (), "liveLetzterSender", DevicePerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// The live stream id the session holds open, so a crash cannot leak a tuner: closed once on the next start, per server.
    LIVE_OFFENER_STREAM: Option<String> = (), "liveOffenerStream", DevicePerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// Favourites for servers without write-back (Plex), channel ids, per server.
    LIVE_FAVORITEN_LOKAL: Vec<String> = &[], "liveFavoritenLokal", DevicePerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// Hidden channels (F-2), channel ids, per server. Synced.
    LIVE_VERSTECKT: Vec<String> = &[], "liveVersteckt", SyncedPerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// Favourites first in the channel order (F-1). Synced.
    LIVE_FAVORITEN_ZUERST: bool = true, "liveFavoritenZuerst", Synced, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// What Live TV opens with: `guide`, `letzter` or `fragen` (LT-28). Synced.
    LIVE_START: String = "guide", "liveStart", Synced, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// Live TV is on for this user (the tab layout, `app_tabs`). Synced.
    LIVE_AKTIV: bool = true, "liveAktiv", Synced, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// The "Läuft gerade" row is shown on the Start page (only while Live TV is a feature, `liveAktiv`). Synced.
    START_LIVE: bool = true, "startLive", Synced, "Sources/Shared/HomeView.swift:1 (new in Rust, no Swift key)";
    /// The active channel group id, per server.
    LIVE_GRUPPE: String = "", "liveGruppe", DevicePerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// The last chosen minimum cell width in minutes, so the first paint is right.
    LIVE_MIN_ZELLEN_MINUTEN: i64 = 0, "liveMinZellenMinuten", Device, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
    /// Channel list order: `nummer`, `name` or `zuletzt` (recently watched), per server. Synced.
    LIVE_SORTIERUNG: String = "nummer", "liveSortierung", SyncedPerServer, "Sources/Shared/LiveTvSettings.swift:1 (new in Rust, no Swift key)";
}

// ---- Key families (a name plus a variable part) ----

/// Prefix of the remembered sort order per library: `sortierung.<library name>`
/// (`Sources/Shared/LibraryModel.swift:64-80`; the watchlist uses the library name `merkliste`,
/// `WatchlistModel.swift:34-42`).
pub const SORT_PREFIX: &str = "sortierung.";
/// Prefix of the remembered filter per library: `filter.<library name>` (`LibraryModel.swift:66-68`).
pub const FILTER_PREFIX: &str = "filter.";

/// `sortierung.<library>` (value: raw of `Sorting`).
pub fn sort_key(library: &str) -> String {
    format!("{SORT_PREFIX}{library}")
}

/// `filter.<library>` (value: raw of `LibraryFilter`).
pub fn filter_key(library: &str) -> String {
    format!("{FILTER_PREFIX}{library}")
}

/// The search history key: `letzteSuchen` without an account, `letzteSuchen.<account>` with one
/// (`SearchHistory.key(account:)`, `SearchHistory.swift:19-22`).
pub fn search_history_key(account: Option<&str>) -> String {
    match account {
        Some(a) if !a.is_empty() => format!("{}.{a}", LETZTE_SUCHEN.name),
        _ => LETZTE_SUCHEN.name.to_owned(),
    }
}

/// The key of one title inside `utJeTitel` / `tonJeTitel`: `<account>|<seriesId ?? id>`, or the bare
/// id without an account (`TrackRule.title(for:account:)`, `TrackRule.swift:186-191`).
pub fn track_rule_title_key(account: Option<&str>, series_id_or_id: &str) -> String {
    match account {
        Some(a) if !a.is_empty() => format!("{a}|{series_id_or_id}"),
        _ => series_id_or_id.to_owned(),
    }
}

/// Keys a "reset all settings" leaves alone: they are not settings but connection facts (which server, which
/// certificate answers, the sync pairing), the search history, purchases and "seen once" markers, or a live session
/// that must be closed properly. Sign-in itself is not in this store at all (tokens live in the secret store).
pub const KEPT_ON_RESET: &[&str] = &[
    "letzterServer",
    "unsichereServer",
    "serverNamenCache",
    "einstellungenSyncKonto",
    "einstellungenSyncServer",
    "einstellungenSyncZeit",
    "nachmeldungen",
    "letzteSuchen",
    "discordHinweisGezeigt",
    "bewertungFassung",
    "bewertungFertig",
    "whatsnew.lastSeen",
    "look.owned",
    "look.gift.offered",
    "support.status",
    "support.usage",
    "support.promptHistory",
    "support.plan",
    "support.key",
    "support.keyChecked",
    "support.preview.profileIntroShown",
    "liveLetzterSender",
    "liveOffenerStream",
];
