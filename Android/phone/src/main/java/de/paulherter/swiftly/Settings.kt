package de.paulherter.swiftly

import androidx.compose.foundation.layout.RowScope
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.design.parts.SwiftlyDevice
import de.paulherter.swiftly.design.parts.SwiftlyGlyphSlot
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowLook
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySettingGroup
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlySwitch
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.shared.Theme
import androidx.compose.animation.core.Animatable
import de.paulherter.swiftly.shared.Motion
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
    fun reloadAll() { cached.forEach { it.reload() }; pluginState.intValue++; librariesNewRead(); StartOrderStore.version.intValue++ }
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
    /** The same as the core's settings page takes it; `null` while the account says nothing. */
    val nextAutomaticOfAccount: Boolean? get() = when (nextAutomaticAccount) { "1" -> true; "0" -> false; else -> null }
    /** Rule in the package (`Weiterschalten.gilt`): own choice before account before "on". Like `AppModel` on iOS. */
    var nextAutomatic: Boolean
        get() = KernRules.nextAutomaticApplies(nextAutomaticSelection, nextAutomaticAccount)
        set(value) { nextAutomaticSelection = if (value) "1" else "0" }
    /** "Skip intro and outro automatically"; off by default (iOS: `introAbspannAuto`). The pick is in the core (`SectionLogic.automatic`). */
    var introOutroAutomatic by remembered("introAbspannAuto", { bool("introAbspannAuto", false) }, yesNo)
    /** The Start page switch of the "Läuft gerade" row (`startLive`, synced, on by default; iOS `HomeView.liveRowOn`). */
    var startLive by remembered("startLive", { bool("startLive", true) }, yesNo)
    /** "Live TV" tab on or off (core key `liveAktiv`, default on, synced); the core decides the tab from it and the server (`LiveStore.setEnabled`). */
    var liveActive by remembered("liveAktiv", { bool("liveAktiv", true) }, yesNo)
    /**
     * **Swiftly Connect**: this device shows what plays on the others, and they show it. Off, it plays for itself; what is saved goes
     * on, and so does a running film. Kept on this device only. Written through [connectSet], which also tells the server.
     */
    var swiftlyConnect by remembered("swiftlyConnect", { bool("swiftlyConnect", true) }, yesNo)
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
    private val libraryNames = HashMap<String, String>()
    /** The server's name of a library or collection, kept for this run. */
    fun libraryNamed(id: String, name: String) { if (name.isNotEmpty()) libraryNames[id] = name }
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
                            // Old stores carry a name; it is not authoritative, the server's current name replaces it. A name
                            // already learned from the server stays, or the row would not count until Home loads again.
                            StartLibraryItem(id, libraryNames[id].orEmpty(), o.optBoolean("sammlung", false))
                        }
                    }
                }?.distinctBy { it.id }
                librariesLoaded = true
            }
            return librariesRuntime.orEmpty()
        }
        set(value) {
            val clean = value.filter { it.id.isNotEmpty() }.distinctBy { it.id }
            clean.forEach { libraryNamed(it.id, it.name) }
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
    /** Counts the times the core took its switches: what a page asked the core under the old ones (the delete entry of an open title) is asked again. */
    private val coreSwitches = mutableIntStateOf(0)
    fun coreSwitchesTaken(): Int = coreSwitches.intValue
    fun coreSwitchesTell() { coreSwitchesChanged?.invoke(); coreSwitches.intValue++ }
    /** Off by default. */
    var downloadsAn by remembered("downloadsAn", { bool("downloadsAn", false) }, yesNo)
    /**
         * `Policy.EnableContentDownloading` of the current account, `"1"`/`"0"`/empty. Not stored;
         * fetched fresh at each start and account switch (`SwiftlyApplication.accountPreGiftFetch`).
         */
    var downloadRightAccount by mutableStateOf("")
    /**
         * Whether a download button appears: switch and account permission. Rule in the package
         * (`DownloadPermission.offer`), like `AppModel.downloadButtonShow` on iOS. The tablet's
         * sidebar row follows it too (`downloadsHasEntry`). The phone's "Downloads" tab and the profile's row depend only on
         * `downloadsAn`: what is stored on the device must stay reachable even without permission.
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
        bool("liveFavoritenZuerst")?.let { a.remember("liveFavoritenZuerst", if (it) "1" else "0") }
        bool("startLive")?.let { startLive = it }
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
        if (rest) { reloadAll(); coreSwitchesTell() }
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

/** "Surround-Ton durchreichen" (`Settings.passthrough`), the same list on phone, tablet and TV. */
internal fun passthroughChoices(): List<Choice> = listOf(
    Choice("auto", translated("Automatisch")),
    Choice("off", translated("Aus (nur PCM)")),
    Choice("ac3", translated("Nur Dolby Digital")),
    Choice("all", translated("Alle erzwingen (auch DTS, TrueHD)")))

/** "Dolby Vision Profil 7" (`Settings.dolbyVision7`). */
internal fun dolbyVision7Choices(): List<Choice> = listOf(Choice("auto", translated("Automatisch")), Choice("off", translated("Aus (spielt als HDR10)")))

/** The key of the buffer row in the core's settings tree and in the preference file. */
internal const val BUFFER_KEY = "pufferstufe"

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
    // The first page of a place sheet: the big title left and the X right, no way back (iOS `PushedTitle.opensPlace`).
    LocalPlaceClose.current?.let { close ->
        Row(Modifier.fillMaxWidth().then(if (top) Modifier.statusBarsPadding() else Modifier)
                .padding(start = Theme.edgeSpacing, end = Theme.edgeSpacing - 2.dp, top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp, bottom = bottom),
            verticalAlignment = Alignment.CenterVertically) {
            de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle(title, modifier = Modifier.weight(1f))
            right()
            PlaceCloseButton(close)
        }
        return
    }
    // A page deeper inside a place sheet (Profil > Wiedergabe > Untertitel): one pinned row, the round way back left, the small title in
    // the middle, the round X right: the very header the frame's `Subpage` builds there (iOS `SubpageHeader` `inPlace`).
    val deep = if (!LocalPadColumn.current) LocalPlaceDeepClose.current else null
    if (deep != null) {
        val wide = LocalWide.current
        de.paulherter.swiftly.design.parts.SwiftlyPageHeader(
            de.paulherter.swiftly.design.parts.SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
            glass = false, pinned = true, compact = de.paulherter.swiftly.design.parts.SwiftlyHeaderCompact(title),
            top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp + if (wide) PadTopRowGap else 0.dp,
            bottom = bottom, underStatusBar = wide,
            lead = { PageBack(back) },
            trail = { Row { right() }; PlaceCloseButton(deep) },
        ) { de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle(title, de.paulherter.swiftly.design.parts.SwiftlyHeaderTitleStyle.Subpage) }
        return
    }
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

/**
 * A subpage on the `Subpage` frame: the pushed header (stacked; the first page of a place sheet is the tab-like row with the X),
 * the rows scrolling under its glass. [trimFirstGroup]: a group title brings `groupTop` above it, which right under the page
 * title is too much (`firstGroupTrim`). [readAt]: in the wide layout the content stops at the reading width and stands at that
 * side, as the iPad's pages with `frame(maxWidth: Theme.readWidth)`; `null` uses the whole width. [onRefresh]: the page can be
 * pulled down to ask again.
 */
@Composable
fun SettingPage(title: String, back: () -> Unit, trimFirstGroup: Boolean = false, trimInColumn: Boolean = true,
                readAt: Alignment.Horizontal? = null, onRefresh: (suspend () -> Unit)? = null,
                /** Drawn on the page's ground, behind its rows; gets how far the page is scrolled. */
                behind: (@Composable androidx.compose.foundation.layout.BoxScope.(() -> Float) -> Unit)? = null,
                content: @Composable ColumnScope.() -> Unit) {
    val scroll = rememberScrollState()
    val density = androidx.compose.ui.platform.LocalDensity.current
    val offset by remember { derivedStateOf { scroll.value / density.density } }
    // A page in a column of the split profile (wide window) stands its first group directly under the title: every page there.
    val padColumn = LocalPadColumn.current
    val trim = if (trimFirstGroup || padColumn) Theme.firstGroupTrim else 0.dp
    // [trimInColumn] = false: the page's first group keeps its full gap under the column title (the iPad's "Konto").
    val columnTrim = if (trimInColumn) trim else 0.dp
    Subpage(PushedTitle(title, back, opensPlace = true), { offset }) { top ->
        val rows: @Composable () -> Unit = {
        Column(Modifier.fillMaxSize()
                   .verticalScroll(scroll, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).navigationBarsPadding().padding(bottom = 40.dp)
                   .layout { m, c ->
                       // Measured without the scroll's minimum height: a page shorter than the screen otherwise reports a size below
                       // that minimum, and the layout centres it, which moved its first group down by half the trim.
                       val pl = m.measure(c.copy(minHeight = 0))
                       val cut = if (padColumn) 0 else trim.roundToPx()
                       layout(pl.width, (pl.height - cut).coerceAtLeast(c.minHeight)) { pl.place(0, -cut) }
                   }) {
            Spacer(Modifier.height(if (padColumn) (top - columnTrim).coerceAtLeast(0.dp) else top))
            ReadColumn(readAt, content)
        }
        }
        Box(Modifier.fillMaxSize().background(Theme.reason)) {
            behind?.invoke(this) { offset }
            if (onRefresh == null) rows() else de.paulherter.swiftly.design.parts.SwiftlyRefreshable(onRefresh, top) { rows() }
        }
    }
}

/** The page's content, at most the reading width in the wide layout and standing at [at]; without [at] the whole width. */
@Composable
internal fun ColumnScope.ReadColumn(at: Alignment.Horizontal?, content: @Composable ColumnScope.() -> Unit) =
    Column(Modifier.align(at ?: Alignment.Start).readColumn(at != null && LocalWide.current).fillMaxWidth(), content = content)

/**
 * What the app adds to the package's one row family (`SwiftlyRow`, `SwiftlySettingGroup`, `SwiftlySwitch`), twin of `AppRow` in
 * `Sources/Shared/RowApp.swift`: the user's colours, the app's icons. No row of its own: every row is a `SwiftlyRow`, picked by mode.
 */
object AppRow {
    /** The user's look: accent and text tones follow the chosen look. */
    val look: SwiftlyRowLook
        @Composable get() = SwiftlyRowLook(title = Theme.font, value = Theme.fontQuiet, under = Theme.fontVeryQuiet, accent = Theme.accent,
            group = Theme.groupsArea, onFocus = Theme.reason, line = Theme.line, warning = Theme.warning, glyph = ::glyph)

    /** The icon of a name the part asks for ("chevron.right", "checkmark" ...). */
    fun glyph(name: String): SwiftlyGlyphSlot {
        val glyph = when (name) {
            "chevron.right" -> Glyph.AngleRight
            "chevron.up" -> Glyph.AngleUp
            "chevron.down" -> Glyph.AngleDown
            "chevron.up.chevron.down" -> Glyph.CaretUpDown
            "arrow.up.right" -> Glyph.External
            "arrow.clockwise" -> Glyph.Reload
            "checkmark" -> Glyph.Checkmark
            "heart.fill" -> Glyph.HeartFilled
            else -> Glyph.Heart
        }
        return { Symbol(glyph, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = Strength.Semibold) }
    }

    /** The icon column's glyph at the size and in the tone the row gives it; [tint] keeps its own colour (Quick Connect's accent). */
    fun icon(glyph: Glyph, tint: Color? = null): SwiftlyGlyphSlot =
        // iOS rows name outline symbols ("play", "forward.end"); only a glyph named `…Filled` is drawn solid.
        { Symbol(glyph, LocalSwiftlyGlyphSize.current.dp, color = tint ?: LocalContentColor.current, filled = glyph.name.endsWith("Filled")) }
}

/** Inside a [CardView] or [SettingGroup]: the rows draw their own hairline, so a [SeparatorLine] draws nothing there. */
private val LocalRowsInGroup = compositionLocalOf { false }

/**
 * Mirrors `CardView`: one card for rows (the package's `SwiftlySettingGroup` without a heading and without the gap above; the
 * caller sets the gap between cards).
 */
@Composable
fun CardView(content: @Composable ColumnScope.() -> Unit) {
    SwiftlySettingGroup(margin = groupMargin(), top = 0.dp, look = AppRow.look) {
        CompositionLocalProvider(LocalRowsInGroup provides true) { content() }
    }
}

/** A card stands on the page margin, in line with the title above it (iOS `SettingGroup`: `margin: Theme.margin(wide: true)` on iPad). */
@Composable
private fun groupMargin() = if (SwiftlyDevice.current == SwiftlyDevice.Tv) 0.dp else Theme.margin(LocalWide.current)

/** Mirrors `Einstellungsgruppe`/`SettingGroup`: the heading and the card below it, in the package's group. */
@Composable
fun SettingGroup(title: String, headerAction: (@Composable () -> Unit)? = null, titleFromEdge: Boolean = false, emptyLine: Boolean = false,
                 content: @Composable ColumnScope.() -> Unit) {
    // iOS `SettingGroup(title: "")` reserves an empty heading line above its card, `SettingGroup { }` none. In a wide window an empty
    // title reserves it; [emptyLine] reserves it on every width (the groups that are `title: ""` on iOS).
    val reserved = title.isEmpty() && (LocalWide.current || emptyLine)
    SwiftlySettingGroup(title = if (reserved) " " else title.ifEmpty { null }, margin = groupMargin(), look = AppRow.look, headerAction = headerAction, titleFromEdge = titleFromEdge) {
        CompositionLocalProvider(LocalRowsInGroup provides true) { content() }
    }
}

/**
 * The line between rows. In a card the rows draw it themselves (the hairline above each row, in the text column), so there it
 * draws nothing; outside a card (a list of its own) it is the full-width line.
 */
@Composable
fun SeparatorLine() {
    if (LocalRowsInGroup.current) return
    Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))
}

/** A heading above a list of its own (outside a card): 20 semibold in normal case, like a section title on every other page. */
@Composable
fun GroupsTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, style = Theme.rail,
         color = Theme.font, modifier = modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.sm.dp))
}

/** Mirrors `Footer` under a group: 12 (`footnote`), very quiet. */
@Composable
fun Footer(text: String,
           // In a wide window the page's rows already stand at the card edge (as the version line), so the footer needs no second indent.
           indent: androidx.compose.ui.unit.Dp = if (LocalWide.current) Theme.edgeSpacing else Theme.edgeSpacing * 2,
           top: androidx.compose.ui.unit.Dp = SwiftlyTokens.Spacing.sm.dp) {
    Text(text, style = Theme.footnote.copy(lineHeight = 17.sp), color = Theme.fontVeryQuiet,
         modifier = Modifier.padding(horizontal = indent).padding(top = top))
}

/** A switch on its own (a sheet's option, a row with other content): the package's `SwiftlySwitch` in the user's accent. */
@Composable
fun ToggleSwitch(an: Boolean, change: (Boolean) -> Unit) {
    val jerk = rememberJerk()
    SwiftlySwitch(isOn = an, onChange = change, onFill = Theme.accent, label = translated("Ein"), tick = { jerk(Jerk.Lightweight) })
}

/** Mirrors `ChoiceRow`: a `SwiftlyRow(.toggle)`. `locked`: the server decides, not the switch ("Immer Direct Play" when the server does not transcode). */
@Composable
fun ChoiceRow(symbol: Glyph, title: String, under: String? = null, an: Boolean, locked: Boolean = false, change: (Boolean) -> Unit) {
    val jerk = rememberJerk()
    SwiftlyRow(SwiftlyRowMode.Toggle, title, icon = AppRow.icon(symbol), under = under, isOn = an, onIsOnChange = change,
               dimmed = locked, enabled = !locked, look = AppRow.look, tick = { jerk(Jerk.Lightweight) })
}

/**
 * Mirrors `ValueRow`: shows a value and, if tappable, leads to its picker (`.navigation`). Dimmed when it does not apply, and
 * then it is no button and carries no chevron. `inPlace`: the row acts on this page and shows the reload mark instead of a chevron.
 */
@Composable
fun ValueRow(symbol: Glyph, title: String, under: String? = null, value: String? = null, dimmedDown: Boolean = false,
             inPlace: Boolean = false, chevron: Boolean = false, shows: String? = null, perform: (() -> Unit)? = null) {
    val active = perform != null && !dimmedDown
    val mode = when {
        active && inPlace -> SwiftlyRowMode.Action
        (active && !inPlace) || chevron -> SwiftlyRowMode.Navigation
        else -> SwiftlyRowMode.Value
    }
    SwiftlyRow(mode, title, shownMark(shows), icon = AppRow.icon(symbol), under = under, value = value?.ifEmpty { null }, dimmed = dimmedDown,
               trailingIcon = if (active && inPlace) AppRow.glyph("arrow.clockwise") else null,
               look = AppRow.look, action = if (active) perform else null)
}

/** The page type that stands in the split profile's right column (iOS `profileShown`); `null` outside the split. */
val LocalProfileShown = compositionLocalOf<String?> { null }

/** The row whose page stands in the column is marked like the sidebar's chosen area: the whole row on the selected surface (iOS `ProfileLink`). */
@Composable
fun shownMark(type: String?): Modifier =
    if (type != null && LocalProfileShown.current == type) Modifier.background(de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfaceSelected.color) else Modifier

/** What a profile row shows at its right end (`ProfileTrailing`): a chevron leads on, an arrow leaves the app, nothing runs in place. */
enum class Trailing { Chevron, None, External }

/**
 * Mirrors `ProfileRow`: leads elsewhere. `characterAccent`: only the icon in accent, the title stays white (Quick Connect).
 * `count` is the mark of what waits for a manager (`SeerrCountMark`), in the warning colour.
 */
@Composable
fun ProfileRow(symbol: Glyph, title: String, under: String? = null, characterAccent: Boolean = false,
               trailing: Trailing = Trailing.Chevron, count: Int = 0, shows: String? = null, perform: () -> Unit) {
    SwiftlyRow(if (trailing == Trailing.None) SwiftlyRowMode.Action else SwiftlyRowMode.Navigation, title, shownMark(shows),
               icon = AppRow.icon(symbol, if (characterAccent) Theme.accent else null), under = under,
               external = trailing == Trailing.External, look = AppRow.look, action = perform) {
        SeerrCountMark(count)
    }
}

/**
 * Reorder with a handle at the end of the row, the counterpart of the list in edit mode on iOS. The row follows the finger; when it
 * crosses half the height of its neighbour, the two swap. [row] builds the `SwiftlyRow` and puts [handle] into its end slot, so the
 * row's own hairline runs the full width.
 */
@Composable
fun <T> SortBar(entries: List<T>, key: (T) -> String, move: (T, Int) -> Unit,
                row: @Composable (entry: T, handle: @Composable () -> Unit) -> Unit) {
    val current by rememberUpdatedState(entries)
    var dragged by remember { mutableStateOf<String?>(null) }
    var pull by remember { mutableFloatStateOf(0f) }
    val jerk = rememberJerk()
    val run = rememberCoroutineScope()
    Column {
        entries.forEach { entryRecord ->
            val identifier = key(entryRecord)
            key(identifier) {
                var height by remember { mutableIntStateOf(1) }
                val index = entries.indexOfFirst { key(it) == identifier }
                // A row that swaps places without being dragged glides to the new one: the swap is the
                // feedback of this gesture, and a jump would look like a bug.
                val offset = remember { Animatable(0f) }
                var before by remember { mutableIntStateOf(index) }
                LaunchedEffect(index) {
                    if (index != before && dragged != identifier) {
                        offset.snapTo((before - index) * height.toFloat())
                        before = index
                        offset.animateTo(0f, tween(150, easing = Motion.soft))
                    } else before = index
                }
                Box(Modifier.fillMaxWidth().onSizeChanged { height = it.height }
                        .zIndex(if (dragged == identifier) 1f else 0f)
                        .graphicsLayer { translationY = if (dragged == identifier) pull else offset.value }
                        .background(if (dragged == identifier) Theme.raised else Color.Transparent)) {
                    row(entryRecord) {
                        Box(Modifier.size(40.dp, de.paulherter.swiftly.design.SwiftlyTokens.Size.switchHeight.dp)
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
                            contentAlignment = Alignment.CenterEnd) {
                            ReorderGrip(Theme.fontVeryQuiet)
                        }
                    }
                }
            }
        }
    }
}

/** The reorder handle of the system lists: three thin, dimmed lines, 21 wide (what the iPhone's list shows at the row end). */
@Composable
private fun ReorderGrip(color: androidx.compose.ui.graphics.Color) {
    androidx.compose.foundation.Canvas(Modifier.size(21.dp, 11.dp)) {
        val stroke = 1.5.dp.toPx()
        for (i in 0..2) {
            val y = stroke / 2f + i * (size.height - stroke) / 2f
            drawLine(color.copy(alpha = color.alpha * 0.5f), androidx.compose.ui.geometry.Offset(0f, y), androidx.compose.ui.geometry.Offset(size.width, y), stroke)
        }
    }
}
