package de.paulherter.swiftly

import androidx.compose.foundation.layout.RowScope
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.foundation.selection.toggleable
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.shared.Theme
import androidx.compose.animation.core.Animatable
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.smoothRoundedShape
import kotlinx.coroutines.launch
import de.paulherter.swiftly.shared.translated
import org.json.JSONArray
import kotlin.reflect.KProperty

/** A library or collection as its own home row (`StartLibrary` in the package). */
data class StartLibraryItem(val id: String, val name: String, val collection: Boolean)

/** A remembered value: Compose state, written to storage on every change. */
private class RememberValue<T>(private val store: SettingsBacking, private val key: String, private val read: () -> T, private val write: (T) -> String) {
    private val condition = mutableStateOf(read())
    /** Reads the stored value again (after a profile switch the preference file holds the new profile's value). */
    fun reload() { condition.value = read() }
    operator fun getValue(owner: Any?, characteristic: KProperty<*>): T = condition.value
    operator fun setValue(owner: Any?, characteristic: KProperty<*>, value: T) {
        condition.value = value
        store.remember(key, write(value))
    }
}

/**
 * The settings: same keys and defaults as `AppModel` on iOS (`alwaysDirectPlay`, `bitratesLimit`,
 * `startRails`, ...). The allowed values are defined in the package (`Bitrate`, `Span`,
 * `BufferLevel`, `LanguageSelection`, `StartRailsEpisode`). Downloads, Seerr and tech badge are missing
 * until they exist on Android.
 */
/** What [Settings] needs from the preference file; [Store] is the real one, the JVM test brings a map. */
interface SettingsBacking {
    fun rememberValue(key: String): String?
    fun remember(key: String, value: String)
}

class Settings(store: SettingsBacking) {
    private val a = store
    /** Every cached setting registers here, so a profile switch reloads all of them with no list of keys to keep up to date. */
    private val cached = ArrayList<RememberValue<*>>()
    private fun <T> remembered(key: String, read: () -> T, write: (T) -> String) = RememberValue(a, key, read, write).also { cached += it }
    /** After a profile switch (the core moved the new profile's values into the file): every cached setting reads its key again. */
    fun reloadAll() { cached.forEach { it.reload() }; pluginState.intValue++; librariesNewRead() }
    private fun bool(k: String, guideline: Boolean) = a.rememberValue(k)?.let { it == "1" } ?: guideline
    private fun figure(k: String, guideline: Int) = a.rememberValue(k)?.toIntOrNull() ?: guideline
    private fun list(k: String) = a.rememberValue(k)?.let { raw ->
        runCatching { JSONArray(raw).let { j -> (0 until j.length()).map { j.getString(it) } } }.getOrNull()
    } ?: emptyList()
    private val yesNo: (Boolean) -> String = { if (it) "1" else "0" }
    private val asList: (List<String>) -> String = { JSONArray(it).toString() }

    /** Never transcode. The reason for this app, so on by default. */
    var alwaysDirectPlay by remembered("immerDirectPlay", { bool("immerDirectPlay", true) }, yesNo)
    /** Mbit/s, 0 means unlimited. Applies only without forced Direct Play. */
    var bitratesLimit by remembered("bitratenGrenze", { figure("bitratenGrenze", 0) }) { it.toString() }
    /** Mbit/s on mobile data, 0 unlimited, -1 as on Wi-Fi (the core's `max_bitrate` picks between the two limits). */
    var bitratesLimitMobile by remembered("bitratenGrenzeMobil", { figure("bitratenGrenzeMobil", -1) }) { it.toString() }
    var landscapeFixed by remembered("querformatFest", { bool("querformatFest", true) }, yesNo)
    var progress by remembered("fortschritt", { bool("fortschritt", true) }, yesNo)
    /** Whether the watchlist appears: page, filter and the button on detail pages (mirrors `watchlistShown`). */
    var watchlist by remembered("merklisteAn", { bool("merklisteAn", true) }, yesNo)
    /** "Gesehen von" on title pages; off means no requests at all. Only offered where the plugin was found. */
    var watchersShow by remembered("gesehenVonAn", { bool("gesehenVonAn", true) }, yesNo)
    private val pluginState = mutableIntStateOf(0)
    private fun pluginKey() = "gesehenVonPlugin|" + serverKey()
    /** `"1"`: this server has the Jelly Twiggy plugin, `"0"`: it has none (never asked again), `""`: not known yet. */
    val watchersPlugin: String get() { pluginState.intValue; return a.rememberValue(pluginKey()).orEmpty() }
    fun watchersPluginSet(there: Boolean) {
        if (watchersPlugin == (if (there) "1" else "0")) return
        a.remember(pluginKey(), if (there) "1" else "0"); pluginState.intValue++
    }
    /** The letter strip beside "By name" grids (mirrors `alphabetShown`). */
    var alphabet by remembered("alphabetAn", { bool("alphabetAn", true) }, yesNo)
    /** Empty means: as the file. */
    var audioLanguage by remembered("tonSprache", { a.rememberValue("tonSprache").orEmpty() }) { it }
    /** Empty means: off. */
    var subtitleLanguage by remembered("utSprache", { a.rememberValue("utSprache").orEmpty() }) { it }
    /** On until the user turns it off (the core's default, `AUTOMATIC_SUBTITLES_DEFAULT`). */
    var subtitleAutomatic by remembered("utAuto", { bool("utAuto", true) }, yesNo)
    /**
     * **How text subtitles look**, as the package's JSON (`SubtitleLook`, sync key `utAussehen`): seven
     * steps and switches. Empty is the default. Every rule, table and default is in the package
     * (`KernRules.subtitleLook…`); this holds the text only. Applies from the next video.
     */
    var subtitleLook by remembered("utAussehen", { a.rememberValue("utAussehen").orEmpty() }) { it }
    /** `"1"`/`"0"`, empty: never toggled, so the account applies (`nextAutomaticAccount`). */
    private var nextAutomaticSelection by remembered("naechsteAuto", { a.rememberValue("naechsteAuto").orEmpty() }) { it }
    /**
         * `EnableNextEpisodeAutoPlay` of the current account, `"1"`/`"0"`/empty. Not stored; fetched
         * fresh at each start and account switch (`SwiftlyApplication.accountPreGiftFetch`).
         */
    var nextAutomaticAccount by mutableStateOf("")
    /** Rule in the package (`Weiterschalten.gilt`): own choice before account before "on". Like `AppModel` on iOS. */
    var nextAutomatic: Boolean
        get() = KernRules.nextAutomaticApplies(nextAutomaticSelection, nextAutomaticAccount)
        set(value) { nextAutomaticSelection = if (value) "1" else "0" }
    /** "Skip intro and outro automatically"; off by default (iOS: `introAbspannAuto`). The pick is in the core (`SectionLogic.automatic`). */
    var introOutroAutomatic by remembered("introAbspannAuto", { bool("introAbspannAuto", false) }, yesNo)
    /** "Live TV" tab on or off (core key `liveAktiv`, default on, synced); the core decides the tab from it and the server (`LiveStore.setEnabled`). */
    var liveActive by remembered("liveAktiv", { bool("liveAktiv", true) }, yesNo)
    var newAccessDisconnected by remembered("neuGetrennt", { bool("neuGetrennt", true) }, yesNo)
    /** "Next episode" lists series whose last episode was watched again; on by default. Synced. */
    var nextUpRewatching by remembered("naechsteWiederschauen", { bool("naechsteWiederschauen", false) }, yesNo)
    /** Days a series stays in "next episode" (0 to 1000, Jellyfin Web's 365). Synced. */
    var nextUpMaxDays by remembered("naechsteMaxTage", { figure("naechsteMaxTage", 365) }) { it.toString() }
    var startRails by remembered("startReihen", { list("startReihen") }, asList)
    var startOut by remembered("startAus", { list("startAus") }, asList)
    var startGenres by remembered("startGenres", { list("startGenres") }, asList)
    /** Libraries switched off, per server (Apple first; the Android page for it follows). */
    var librariesOff: List<String>
        get() { librariesState.intValue; return list("bibliothekenAus|" + serverKey()) }
        set(value) { a.remember("bibliothekenAus|" + serverKey(), asList(value)); librariesState.intValue++ }
    /** The current account's server, lowercase and without trailing slash; the choice belongs to it. Set by the application. */
    var serverKey: () -> String = { "" }
    private val librariesState = mutableIntStateOf(0)
    private var librariesRuntime: List<StartLibraryItem>? = null
    private var librariesLoaded = false
    private fun librariesKey() = "startBibliotheken|" + serverKey()
    /** After an account or server switch: read the new server's choice. */
    fun librariesNewRead() { librariesLoaded = false; librariesRuntime = null; librariesState.intValue++ }
    /**
         * Libraries and collections as their own home rows, in the chosen order, per server
         * (`startLibraries|<server>`), as on Apple. Reading is tolerant: a missing key or a broken
         * entry never takes the whole choice with it. An id that no longer exists there stays and
         * just yields no row.
         */
    var startLibraries: List<StartLibraryItem>
        get() {
            librariesState.intValue
            if (!librariesLoaded) {
                librariesRuntime = a.rememberValue(librariesKey())?.let { raw ->
                    runCatching { JSONArray(raw) }.getOrNull()?.let { j ->
                        (0 until j.length()).mapNotNull { i ->
                            val o = j.optJSONObject(i) ?: return@mapNotNull null
                            val id = o.optString("id").takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                            // Old stores carry a name; it is not authoritative, the server's current name replaces it.
                            StartLibraryItem(id, "", o.optBoolean("sammlung", false))
                        }
                    }
                }?.distinctBy { it.id }
                librariesLoaded = true
            }
            return librariesRuntime.orEmpty()
        }
        set(value) {
            val clean = value.filter { it.id.isNotEmpty() }.distinctBy { it.id }
            val raw = JSONArray(clean.map { org.json.JSONObject().put("id", it.id).put("sammlung", it.collection) }).toString()
            librariesRuntime = clean; librariesLoaded = true
            a.remember(librariesKey(), raw)
            librariesState.intValue++
        }
    /** The stored choice as JSON for the core (ids and kinds only). */
    fun startLibrariesJson(): String = JSONArray(startLibraries.map {
        org.json.JSONObject().put("id", it.id).put("sammlung", it.collection) }).toString()
    /** Genres as chips above the rows instead of as rows of their own; never both. */
    var genreChips by remembered("genreChips", { bool("genreChips", false) }, yesNo)
    /** Title as logo on movie and series pages (`titleAsLogo`); off by default. */
    var titleAsLogo by remembered("titelAlsLogo", { bool("titelAlsLogo", false) }, yesNo)
    /**
     * "Leere Serien ausblenden" (`leereSerienAusblenden`, device setting, **on by default**): series without episodes stay out of
     * every list. The core applies the rule (`swiftly_model::switches`); this only stores the choice and hands it on.
     */
    var hideEmptySeries by remembered("leereSerienAusblenden", { bool("leereSerienAusblenden", true) }, yesNo)
    /**
     * "Fehlende Folgen zeigen" (`fehlendeFolgenAn`, synced, **off by default**): episodes the server lists without a file
     * show dimmed and do not play. The core applies it to the season and episode lists (`swiftly_model::switches`).
     */
    var showMissingEpisodes by remembered("fehlendeFolgenAn", { bool("fehlendeFolgenAn", false) }, yesNo)
    /** "Continue Watching and Next Up in one row" (`weiterschauenEineReihe`, synced, off by default). The Home rows read it (`Kern.home` passes it to the core, which merges the rows). */
    var continueAndNextUpOneRow by remembered("weiterschauenEineReihe", { bool("weiterschauenEineReihe", false) }, yesNo)
    /**
     * "Folgenbild in Listen" (`folgenbildInListen`, synced, **off by default**): episodes in lists show their own image
     * instead of the series poster. The core picks the image (`swiftly_model::switches`).
     */
    var episodeImagesInLists by remembered("folgenbildInListen", { bool("folgenbildInListen", false) }, yesNo)

    /** "Sammlungen im Querformat" (`sammlungenQuer`, synced, **off by default**): collection tiles use the landscape picture the core sends as `breit`. */
    var landscapeCollections by remembered("sammlungenQuer", { bool("sammlungenQuer", false) }, yesNo)
    /** Told after a core-owned switch changed: the app hands the stored values to the core (`applyStoredSettings`). */
    var coreSwitchesChanged: (() -> Unit)? = null
    /** Off by default. */
    var downloadsAn by remembered("downloadsAn", { bool("downloadsAn", false) }, yesNo)
    /**
         * `Policy.EnableContentDownloading` of the current account, `"1"`/`"0"`/empty. Not stored;
         * fetched fresh at each start and account switch (`SwiftlyApplication.accountPreGiftFetch`).
         */
    var downloadRightAccount by mutableStateOf("")
    /**
         * Whether a download button appears: switch and account permission. Rule in the package
         * (`DownloadPermission.offer`), like `AppModel.downloadButtonShow` on iOS. The "Downloads" tab
         * and its settings row depend only on `downloadsAn`: what is stored on the phone must stay
         * reachable even without permission.
         */
    val downloadButtonShow: Boolean
        get() = KernRules.downloadButtonShow(downloadRightAccount, downloadsAn)
    /**
         * `Policy.EnableVideoPlaybackTranscoding` of the current account, `"1"`/`"0"`/empty. Not
         * stored; fetched fresh at each start and account switch (`SwiftlyApplication.accountPreGiftFetch`).
         */
    var convertAllowedAccount by mutableStateOf("")
    /** Without a server answer: allowed, so the quality choice stays in the player. */
    val convertAllowed: Boolean
        get() = convertAllowedAccount != "0"
    /**
         * Whether a smaller quality can be chosen when downloading (image and audio permission),
         * decided in the package (`DownloadQuality.waehlbar`). `"1"`/`"0"`, allowed without an answer.
         */
    var downloadQualityAccount by mutableStateOf("")
    val downloadQualitySelectable: Boolean
        get() = downloadQualityAccount != "0"
    /** Original files are large, so wait on mobile data. */
    /**
     * Takes values from the server (`SettingsSync` encoding: `true`/`false`, JSON lists) into the settings.
     * Only what the server sent. In the order of the list: the language comes before "automatic".
     */
    fun applySynced(values: Map<String, String>, perServer: Set<String> = emptySet(), boolKeys: Set<String> = emptySet()) {
        // Every key a line below reads is marked, so the catch-all at the end takes exactly the rest.
        val used = HashSet<String>()
        fun text(n: String) = values[n].also { used += n }
        fun bool(n: String) = text(n)?.let { if (it == "true") true else if (it == "false") false else null }
        fun lst(n: String) = text(n)?.let { raw ->
            runCatching { JSONArray(raw).let { j -> (0 until j.length()).map { j.getString(it) } } }.getOrNull()
        }
        text("tonSprache")?.let { audioLanguage = it }
        text("utSprache")?.let { subtitleLanguage = it }
        bool("utAuto")?.let { subtitleAutomatic = it }
        text("utAussehen")?.let { subtitleLook = KernRules.subtitleLookNormalise(it) }
        bool("naechsteAuto")?.let { nextAutomatic = it }
        bool("introAbspannAuto")?.let { introOutroAutomatic = it }
        bool("naechsteKnopfAus")?.let { hideNextButton = it }
        bool("endzeitImPlayer")?.let { endTimeInPlayer = it }
        text("vorSek")?.toIntOrNull()?.let { forwardSeconds = it }
        text("zurueckSek")?.toIntOrNull()?.let { backSeconds = it }
        bool("titelAlsLogo")?.let { titleAsLogo = it }
        bool("fortschritt")?.let { progress = it }
        bool("merklisteAn")?.let { watchlist = it }
        bool("alphabetAn")?.let { alphabet = it }
        bool("neuGetrennt")?.let { newAccessDisconnected = it }
        bool("naechsteWiederschauen")?.let { nextUpRewatching = it }
        text("naechsteMaxTage")?.toIntOrNull()?.let { nextUpMaxDays = it }
        bool("genreChips")?.let { genreChips = it }
        for (n in listOf("seerrArrivalHint", "seerrRequestsRail")) bool(n)?.let { a.remember(n, if (it) "1" else "0") }
        // Music: per-user switches, kept so they travel; the Music screens read them from the same keys.
        for (n in listOf("playback.loudness_levelling", "playback.lyrics", "playback.lyrics_online", "playback.scrobble", "appearance.cover_tint")) bool(n)?.let { a.remember(n, if (it) "1" else "0") }
        // Live TV: the screens come with the Live TV UI; the values are kept so they travel and apply later.
        for (n in listOf("liveFavoritenZuerst", "startLive")) bool(n)?.let { a.remember(n, if (it) "1" else "0") }
        bool("liveAktiv")?.let { liveActive = it }
        // Music: the DroppedNeedle connection travels as one JSON value; the Music screens read it from the same key.
        text("droppedneedleServer")?.let { a.remember("droppedneedleServer", it) }
        text("liveStart")?.let { a.remember("liveStart", it) }
        text("liveVersteckt")?.let { a.remember("liveVersteckt|" + serverKey(), it) }
        text("liveSortierung")?.let { a.remember("liveSortierung|" + serverKey(), it) }
        // Sidebar library order (Mac, Windows, Linux): kept so it travels; the phone has no sidebar.
        text("seitenleisteBibliotheken")?.let { a.remember("seitenleisteBibliotheken|" + serverKey(), it) }
        // Home row order (fixed, library and collection rows) of this server.
        text("startReihenfolge")?.let { a.remember("startReihenfolge|" + serverKey(), it) }
        lst("startReihen")?.let { startRails = it }
        lst("startAus")?.let { startOut = it }
        lst("startGenres")?.let { startGenres = it }
        lst("bibliothekenAus")?.let { librariesOff = it }
        text("startBibliotheken")?.let { raw ->
            runCatching {
                val j = JSONArray(raw)
                startLibraries = (0 until j.length()).mapNotNull { i ->
                    val o = j.optJSONObject(i) ?: return@mapNotNull null
                    val id = o.optString("id").takeIf { it.isNotEmpty() } ?: return@mapNotNull null
                    StartLibraryItem(id, "", o.optBoolean("sammlung", false))
                }
            }
        }
        // Catch-all: a synced key no line above handles (newer core switches) is written as the device stores it, so a
        // change on another device reaches this one without a hand-written branch per key.
        used += "seerrServer" // carried by the core adapter
        var rest = false
        for ((name, raw) in values) {
            if (name in used) continue
            val key = if (name in perServer) name + "|" + serverKey() else name
            a.remember(key, if (name in boolKeys) (if (raw == "true") "1" else "0") else raw)
            rest = true
        }
        if (rest) { reloadAll(); coreSwitchesChanged?.invoke() }
    }
    /** "Load next episode": off by default; the next episode of a watched download is loaded and the watched one removed (`naechsteFolgeLaden`). */
    var loadNextEpisode by remembered("naechsteFolgeLaden", { bool("naechsteFolgeLaden", false) }, yesNo)
    var onlyOverWLAN by remembered("nurUeberWLAN", { bool("nurUeberWLAN", true) }, yesNo)
    /**
         * Output decoded multichannel audio (AAC/FLAC 5.1, 7.1) unchanged. Off: libVLC downmixes it
         * to stereo (`--stereo-mode=1` in `PlayItem`). Off by default because some boxes (Mi Box S)
         * accept 6-channel PCM and then play silence, and nothing the device reports about its output
         * reveals which box does that (not measured: no such box at hand). Passthrough (AC3/DTS) is not
         * affected. Takes effect the next time the player opens.
         */
    var multiChannelAudio by remembered("mehrkanalTon", { bool("mehrkanalTon", false) }, yesNo)
    var bufferLevel by remembered("pufferstufe", { a.rememberValue("pufferstufe") ?: "normal" }) { it }
    /**
     * Sound as a bitstream to the receiver (Media3 `AudioCapabilities`): `auto` (what the output reports), `off` (PCM
     * only), `ac3` (Dolby Digital and Digital Plus), `all` (also DTS and TrueHD, whether the probe finds them or not).
     */
    var passthrough by remembered("durchreichen", { a.rememberValue("durchreichen") ?: "auto" }) { it }
    /** Dolby Vision profile 7 (dual layer): `auto` (the device decides) or `off` (plays the HDR10 base layer). */
    var dolbyVision7 by remembered("dolbyVision7", { a.rememberValue("dolbyVision7") ?: "auto" }) { it }
    /** Fire TV: Dolby Vision files with HDR10+ play as HDR10+ (the Dolby Vision decoder is skipped). Off by default. */
    var dolbyAsHdr10Plus by remembered("dolbyAlsHdr10Plus", { bool("dolbyAlsHdr10Plus", false) }, yesNo)
    var backSeconds by remembered("zurueckSek", { figure("zurueckSek", 10) }) { it.toString() }
    var forwardSeconds by remembered("vorSek", { figure("vorSek", 10) }) { it.toString() }
    /** Off until someone looks for it: it changes nothing about playback, it only shows what it does. */
    var techBadge by remembered("technikschild", { bool("technikschild", false) }, yesNo)
    /** "Nächste-Folge-Knopf ausblenden": only the button with the controls open; the countdown card follows "next episode automatically". */
    var hideNextButton by remembered("naechsteKnopfAus", { bool("naechsteKnopfAus", false) }, yesNo)
    /** "Endzeit im Player": "Endet um HH:MM" instead of the remaining time. Off by default, shared key with iOS. */
    var endTimeInPlayer by remembered("endzeitImPlayer", { bool("endzeitImPlayer", false) }, yesNo)
    /**
         * The measuring mode of the tech badge: all rows, no maximum height. Not a switch: a debugging
         * tool, not for viewers (mirrors `techBadgeMeasure`, a launch argument there). Set via the
         * start extra `techBadgeMeasure` (`adb shell am start ... --ez technikschildMessen true`).
         */
    var techBadgeMeasure by remembered("technikschildMessen", { bool("technikschildMessen", false) }, yesNo)
}

/** Reads a choice list from the facade: `[{"wert","text"}]`. */
fun selectionRead(json: String): List<Choice> = JSONArray(json).let { a ->
    (0 until a.length()).map { a.getJSONObject(it).let { o -> Choice(o.getString("wert"), o.getString("text")) } }
}

/** Whether tiles show their progress bar ("Fortschritt auf Kacheln"). */
val LocalProgressShow = compositionLocalOf { true }

/** Mirrors `LibraryFilter.offered(_:watchlist:)`: the filters a page offers, without the watchlist when it is off. */
fun offeredFilters(filters: List<String>, watchlist: Boolean): List<String> =
    if (watchlist) filters else filters - "merkliste"

// MARK: Subpage building blocks

/**
 * Mirrors `SubpageHeader`: back 44, title 22 semibold, so the arrow sits equally far from the
 * edge everywhere. `right` carries the count badge, `bottom` is 18 and 0 where a value row below
 * brings its own 14. `top = false` inside a `RootHeader` that already clears the status area.
 */
@Composable
fun SubpageHeader(title: String, back: () -> Unit, bottom: Dp = 18.dp, top: Boolean = true,
                    right: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().then(if (top) Modifier.statusBarsPadding() else Modifier)
            .padding(start = Theme.backInset, end = 12.dp, bottom = bottom),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Box(Modifier.size(44.dp).tapOn(back), contentAlignment = Alignment.Center) {
            Symbol(Glyph.AngleLeft, 20.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Zurück"))
        }
        Text(title, style = Theme.subpageTitle,
             color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        right()
    }
}

/** A subpage: header, scrolling content below it down to the gesture bar. */
@Composable
fun SettingPage(title: String, back: () -> Unit, trimFirstGroup: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    // Mirrors `fadingUnderSubpageHeader`: the content runs under the header and fades there, 118 high
    // from the top edge (35 % up to 62 % of it, then to full), instead of ending in a hard edge below the title.
    var headerHeight by remember { mutableStateOf(0) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // `firstGroupTrim`: a group title brings `groupTop` above it, which right under the page title is too much.
        val trim = if (trimFirstGroup) Theme.firstGroupTrim else 0.dp
        Column(Modifier.fillMaxSize()
                   .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
                   .drawWithContent {
                       drawContent()
                       val fade = 118.dp.toPx()
                       drawRect(androidx.compose.ui.graphics.Brush.verticalGradient(
                           0f to Color.Black.copy(alpha = 0.35f), 0.62f to Color.Black.copy(alpha = 0.35f), 1f to Color.Black,
                           startY = 0f, endY = fade), size = androidx.compose.ui.geometry.Size(size.width, fade),
                           blendMode = androidx.compose.ui.graphics.BlendMode.DstIn)
                   }
                   .verticalScroll(rememberScrollState()).navigationBarsPadding().padding(bottom = 40.dp)
                   .layout { m, c ->
                       val pl = m.measure(c)
                       val cut = trim.roundToPx()
                       layout(pl.width, (pl.height - cut).coerceAtLeast(0)) { pl.place(0, -cut) }
                   }) {
            Spacer(Modifier.height(with(density) { headerHeight.toDp() }))
            content()
        }
        Box(Modifier.onSizeChanged { headerHeight = it.height }) { SubpageHeader(title, back) }
    }
}

/**
 * Mirrors `CardView`: the one allowed surface on settings pages, corner 14 (`cornerCard`) and fill
 * `groupsArea`.
 *
 * `area` (#262626) is for buttons: small objects that must stand out from the ground. A
 * settings card is the opposite, a large calm block, and the same tone looks much brighter on
 * it.
 */
@Composable
fun CardView(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).clip(smoothRoundedShape(Theme.cornerCard))
               .background(Theme.groupsArea), content = content)
}

/**
 * Mirrors `Gruppentitel`: 20 semibold in normal case, `lockRail`, `schriftLeise`.
 *
 * The uppercase level still exists (`Theme.group`) but only for badges: an uppercase heading
 * reads like an alarm on a page of calm rows. 10 instead of 8 below, since a gap that suits an
 * 11 pt line sticks to a 20 pt one.
 */
@Composable
fun GroupsTitle(text: String, modifier: Modifier = Modifier) {
    // Same size and color as a section title on every other page (`section`, white): same role, same look.
    Text(text, style = Theme.section,
         color = Theme.font, modifier = modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = 10.dp))
}

/** Mirrors `Einstellungsgruppe`: group title, the card below it. */
@Composable
fun SettingGroup(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column {
        // `groupTop` above, 10 + 2 below.
        GroupsTitle(title, Modifier.padding(top = Theme.groupTop, bottom = 2.dp))
        CardView(content)
    }
}

/**
 * The line between a card's rows: `SheetLine`, full width from card edge to card edge. On
 * iPhone settings cards carry the full-width line because the rounded card itself is already the
 * group.
 */
@Composable
fun SeparatorLine() {
    Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))
}

/** Mirrors `Footer` under a group: 12 (`small`), very quiet. 13 Regular is not in the type scale. */
@Composable
fun Footer(text: String) {
    Text(text, style = Theme.small.copy(lineHeight = 17.sp), color = Theme.fontVeryQuiet,
         modifier = Modifier.padding(horizontal = Theme.edgeSpacing * 2).padding(top = 8.dp))
}

/**
 * Mirrors `Schalter`: custom instead of `Switch`, since the platform one brings its own
 * dimensions and motion and looks foreign next to flat surfaces. 46 x 28, white knob 22.
 */
@Composable
fun ToggleSwitch(an: Boolean, change: (Boolean) -> Unit) {
    val status by animateFloatAsState(if (an) 1f else 0f, tween(100, easing = androidx.compose.animation.core.EaseOut), label = "schalter")
    // Off: surface `rand` (white 12 %), on: `accent`; the knob is white in both states (`ToggleSwitch`, Style.swift).
    Box(Modifier.size(46.dp, 28.dp).clip(CircleShape).background(lerp(Theme.margin, Theme.accent, status))
            // For TalkBack a switch with state, not a nameless surface.
            .toggleable(an, remember { androidx.compose.foundation.interaction.MutableInteractionSource() }, null,
                role = androidx.compose.ui.semantics.Role.Switch) { change(it) }.padding(3.dp)) {
        Box(Modifier.offset(x = 18.dp * status).size(22.dp).clip(CircleShape).background(Color.White))
    }
}

/**
 * Mirrors `RowsLayout`: icon 17 in a 20-wide column, title 15 semibold, subtitle 12
 * `schriftSehrLeise`, 14 spacing, 14 vertical.
 *
 * Title 16 and subtitle 13 are on no scale. White at 45 % for the subtitle is replaced by the
 * full value `schriftSehrLeise`, which does not tip over a poster and measures 5.78:1 on the
 * group surface.
 */
@Composable
fun RowsLayout(symbol: Glyph, title: String, under: String?, color: Color, modifier: Modifier,
                         verticalRight: Int = -1, drawColor: Color = Theme.font, right: @Composable RowScope.() -> Unit) {
    // Every row: 14 above and below, 18 left and right (`space.row-pad-v`, `space.row-pad-h`); a caller may still pass its own vertical.
    Row(modifier.fillMaxWidth().heightIn(min = Theme.rowHeight)
            .padding(horizontal = Theme.rowPadH, vertical = if (verticalRight >= 0) verticalRight.dp else Theme.rowPadV),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        // The icon stays white even when the title is dimmed, like `RowsLayout` on iPhone.
        Box(Modifier.width(Theme.rowIconWidth), contentAlignment = Alignment.Center) { Symbol(symbol, Theme.rowSymbolSize, color = drawColor) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize, fontWeight = FontWeight.Medium), color = color)
            under?.let { Text(it, style = Theme.small, color = Theme.fontVeryQuiet) }
        }
        right()
    }
}

/**
 * The chevron on the right of a row: `schriftSehrLeise`, as on Apple.
 *
 * White at 28 % measures 2.47:1, which fails even for a control glyph (3:1). Size stays 20:
 * Apple's chevron is a 13 pt glyph, while Material's `KeyboardArrowRight` includes its own
 * padding and at 20 dp draws a mark of the same height.
 */
@Composable
private fun Arrow(external: Boolean = false) {
    Symbol(if (external) Glyph.External else Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
}

/**
 * Mirrors `ChoiceRow`: toggles something; the whole row takes the tap. `locked`: the server
 * decides, not the switch, like "Immer Direct Play" when the server does not transcode.
 */
@Composable
fun ChoiceRow(symbol: Glyph, title: String, under: String? = null, an: Boolean, locked: Boolean = false, change: (Boolean) -> Unit) {
    // Locked means dimmed text, not transparent: white at 40 % over our ground gives a strong gray,
        // which looks like a button that does not respond rather than one that is still waiting.
    val color = if (locked) Theme.fontVeryQuiet else Theme.font
    RowsLayout(symbol, title, under, color, if (locked) Modifier else Modifier.pressRow { change(!an) }, drawColor = color) {
        ToggleSwitch(an, if (locked) { _: Boolean -> } else change)
    }
}

/** Mirrors `ValueRow`: shows a value and, if tappable, leads to its picker. Dimmed when it does not apply. */
@Composable
fun ValueRow(symbol: Glyph, title: String, under: String? = null, value: String? = null, dimmedDown: Boolean = false,
             inPlace: Boolean = false, chevron: Boolean = false, perform: (() -> Unit)? = null) {
    val color = if (dimmedDown) Theme.fontVeryQuiet else Theme.font
    // A button gives way (`Theme.PressButton`); dimmed it is none and carries no chevron.
    val active = perform != null && !dimmedDown
    RowsLayout(symbol, title, under, color, if (active) Modifier.pressRow(perform!!) else Modifier, drawColor = color) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            value?.let { Text(it, style = Theme.body, color = if (dimmedDown) Theme.fontVeryQuiet else Theme.font, maxLines = 1) }
            // A row that acts in place shows the reload mark instead of a chevron (`inPlace`).
            if ((active && !inPlace) || chevron) Arrow()
            if (inPlace && active) Symbol(Glyph.Reload, 13.dp, color = Theme.font, strength = Strength.Semibold)
        }
    }
}

/** What a profile row shows at its right end (`ProfileTrailing`): a chevron leads on, an arrow leaves the app, nothing runs in place. */
enum class Trailing { Chevron, None, External }

/**
 * Mirrors `ProfileRow`: leads elsewhere, 14 vertical like every list row. `characterAccent`: only
 * the icon in accent, the title stays white (Quick Connect); a profile page without a colored
 * dot reads lifeless.
 */
@Composable
fun ProfileRow(symbol: Glyph, title: String, under: String? = null, characterAccent: Boolean = false,
                 trailing: Trailing = Trailing.Chevron, count: Int = 0, perform: () -> Unit) {
    // `PressRow`: the row is edge to edge, so it colors the surface instead of shrinking.
    RowsLayout(symbol, title, under, Theme.font, Modifier.pressRow(perform),
                 drawColor = if (characterAccent) Theme.accent else Theme.font) {
        // The count mark (`SeerrCountMark`): what waits for a manager, in the warning color.
        if (count > 0) Text(count.toString(), style = Theme.small.copy(fontWeight = FontWeight.SemiBold), color = Theme.reason,
                            modifier = Modifier.clip(CircleShape).background(Theme.warning).padding(horizontal = 8.dp, vertical = 2.dp))
        if (trailing != Trailing.None) Arrow(external = trailing == Trailing.External)
    }
}

/**
 * Reorder with a handle on the right, the counterpart of the list in edit mode on iOS. The row
 * follows the finger; when it crosses half the height of its neighbor, the two swap.
 */
@Composable
fun <T> SortBar(entries: List<T>, key: (T) -> String, move: (T, Int) -> Unit,
                     row: @Composable (T) -> Unit) {
    val current by rememberUpdatedState(entries)
    var dragged by remember { mutableStateOf<String?>(null) }
    var pull by remember { mutableFloatStateOf(0f) }
    val jerk = rememberJerk()
    val run = rememberCoroutineScope()
    Column {
        entries.forEachIndexed { i, entryRecord ->
            val identifier = key(entryRecord)
            if (i > 0) SeparatorLine()
            key(identifier) {
                var height by remember { mutableIntStateOf(1) }
                // A row that swaps places without being dragged glides to the new one: the swap is the
                                // feedback of this gesture, and a jump would look like a bug.
                val offset = remember { Animatable(0f) }
                var before by remember { mutableIntStateOf(i) }
                LaunchedEffect(i) {
                    if (i != before && dragged != identifier) {
                        offset.snapTo((before - i) * height.toFloat())
                        before = i
                        offset.animateTo(0f, tween(150, easing = Motion.soft))
                    } else before = i
                }
                Row(Modifier.fillMaxWidth().onSizeChanged { height = it.height }
                        .zIndex(if (dragged == identifier) 1f else 0f)
                        .graphicsLayer { translationY = if (dragged == identifier) pull else offset.value }
                        .background(if (dragged == identifier) Theme.raised else Color.Transparent),
                    verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { row(entryRecord) }
                    Box(Modifier.size(44.dp).padding(end = 6.dp)
                            .pointerInput(identifier) {
                                fun release() {
                                    val rest = pull
                                    dragged = null
                                    pull = 0f
                                    // Releasing also glides into place instead of jumping.
                                    run.launch { offset.snapTo(rest); offset.animateTo(0f, tween(150, easing = Motion.soft)) }
                                }
                                detectVerticalDragGestures(
                                    onDragStart = { dragged = identifier; pull = 0f },
                                    onDragEnd = { release() },
                                    onDragCancel = { release() },
                                    onVerticalDrag = { change, d ->
                                        change.consume()
                                        pull += d
                                        val list = current
                                        val spot = list.indexOfFirst { key(it) == identifier }
                                        if (pull > height / 2f && spot in 0 until list.lastIndex) {
                                            move(list[spot], 1); pull -= height; jerk(Jerk.Lightweight)
                                        } else if (pull < -height / 2f && spot > 0) {
                                            move(list[spot], -1); pull += height; jerk(Jerk.Lightweight)
                                        }
                                    })
                            },
                        contentAlignment = Alignment.Center) {
                        Symbol(Glyph.Handle, 17.dp, color = Theme.fontVeryQuiet)
                    }
                }
            }
        }
    }
}
