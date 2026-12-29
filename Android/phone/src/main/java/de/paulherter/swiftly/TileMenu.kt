package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.future.await
import org.json.JSONObject

/**
 * Long press on a tile opens the same menu everywhere (mirrors `TileMenu.swift` in Shared).
 *
 * Every movie, series and episode tile has the same list, with a preview in the tile's shape (the
 * same image, the cache answers immediately): play or resume, from the start, watched/unwatched, download, watch
 * together, and for "Continue watching" also "Go to overview" and "Remove from Continue watching".
 * The actions themselves are the existing ones.
 */
data class TileMenuRequest(
    val id: String, val name: String, val type: String,
    /** The same URL as the tile and the same shape (`landscape` 16:9, otherwise 2:3). */
    val image: String?, val landscape: Boolean,
    /** The quiet line under the preview title. */
    val row: String?,
    /** The tile is in "Continue watching". */
    val continueWatching: Boolean = false,
    /** Where the title was left (seconds); with [runtimeSeconds] the core's resume point picks "Fortsetzen" over "Abspielen" (iOS `item.resumeFrom`). */
    val resumeSeconds: Double? = null,
    /** The title's runtime (seconds): within a minute of the end there is nothing to resume. */
    val runtimeSeconds: Double? = null,
    /**
     * In the player: only the watch state. No "Play", "Download" and "Watch together": the row
     * itself already starts the episode, a download sheet would open under the player, and the
     * running player would have to give way for "Together". Same rule as `TileMenu.inPlayer`
     * on Apple.
     */
    val inPlayer: Boolean = false,
    /** After a change to the watch state, so the page catches up. */
    val afterwards: (() -> Unit)? = null,
    /**
     * The caller knows the tile's watch state (`watched`, `started`): the menu then offers only the entry that has an effect, as iOS
     * `TileMenu.entries` does. A caller that does not know keeps both entries.
     */
    val watchKnown: Boolean = false,
    val watched: Boolean = false,
    /** Playback was started (a bar on the tile): "unwatched" then also applies. */
    val started: Boolean = false,
) {
    /** A film or episode with a place to resume (iOS `item.resumeFrom`): "Fortsetzen" and "Von vorn" instead of "Abspielen". */
    val resumes: Boolean get() = type != "Series" && KernRules.resumeFrom(resumeSeconds, runtimeSeconds) != null
    /** Movies, series and episodes. Collections, people and folders have nothing to play or mark. */
    val carries: Boolean get() = type in setOf("Movie", "Series", "Episode")
}

/** Who opens a tile menu on TV (a panel, [tileMenuPanel]); the phone's tiles carry the hosted menu themselves ([tilePressMenu]). */
val LocalTileMenu = staticCompositionLocalOf<((TileMenuRequest) -> Unit)?> { null }

/**
 * What the menu offers: the same on phone and TV, except "Download" (no downloads on TV).
 * Value, text, icon.
 */
internal fun tileMenuEntries(app: SwiftlyApplication, w: TileMenuRequest): List<Triple<String, String, Glyph>> = buildList {
    val isSeries = w.type == "Series"
    if (!w.inPlayer) add(Triple("abspielen", if (w.resumes) translated("Fortsetzen") else translated("Abspielen"), Glyph.Play))
    // Right under "Fortsetzen", as in `TileMenu.swift` and in the desktop's menu; the icon of the title page's "Mehr".
    if (!w.inPlayer && w.resumes) add(Triple(MORE_FROM_START, translated("Von vorn"), Glyph.Rewind))
    if (w.continueWatching) add(Triple("uebersicht", translated("Zur Übersicht"), Glyph.Info))
    // **Only the entry that has an effect**, except for series (partly watched) and started titles: an episode that was only
    // skipped through counts as started, and "unwatched" takes it out of "Continue watching" (iOS `TileMenu.entries`).
    // A caller that does not know the state keeps both entries.
    // Begun = there is a place to resume, the same fact that makes the first entry "Fortsetzen" (iOS `item.resumeFrom`).
    val begun = w.started || w.resumes
    if (!w.watchKnown || isSeries || !w.watched) add(Triple("gesehen", translated("Als gesehen markieren"), Glyph.CheckmarkCircle))
    if (!w.watchKnown || isSeries || w.watched || begun) add(Triple("ungesehen", translated("Als ungesehen markieren"), Glyph.Auge))
    // The watchlist from the tile, as on the page's button row (iOS: "Merken", or "Gemerkt" to take it off); not for episodes.
    if (!w.inPlayer && w.type != "Episode" && app.settings.watchlist) {
        // iOS reads the item's own state; here the page's copy, else the stored one the page would open with.
        val on = (app.titleCache[w.id] ?: titleSeed(app, w.id))?.remembered ?: false
        add(Triple("merken", translated(if (on) "Gemerkt" else "Merken"), if (on) Glyph.BookmarkFilled else Glyph.Bookmark))
    }
    if (!isSeries && !w.inPlayer && !app.isTv && app.settings.downloadButtonShow && app.downloads.entries(w.id) == null)
        add(Triple("laden", translated("Laden"), Glyph.LoadCircle))
    // "Abspielen auf …": the TVs in reach, for something that can start right away.
    if (!isSeries && !w.inPlayer) app.playOnChoices().forEach { add(Triple(it.first, it.second, Glyph.Tv)) }
    if (!isSeries && !w.inPlayer && app.gemeinsam.value.mayCreate) add(Triple("gemeinsam", translated("Gemeinsam schauen"), Glyph.Cluster))
    if (w.continueWatching) add(Triple("entfernen", translated("Aus Weiterschauen entfernen"), Glyph.MinusCircle))
}

/**
 * The actions are the existing ones; they outlive the menu (it is closed before the server
 * answers). After a change to the watch state the pages refresh (`watchStateChanged`).
 */
/**
 * A list with checkmarks and bars refreshes when playback ends or a tile menu changes the watch
 * state (`listenRefresh` / `nachholen` on Apple). Covered pages are not built and reload on
 * return anyway; only the top page has to do it here. The value at build time does not count.
 */
@androidx.compose.runtime.Composable
fun WatchStateChange(app: SwiftlyApplication, perform: suspend () -> Unit) {
    val counter = app.playbackEnded.intValue + app.watchStateChanged.intValue
    val beginning = androidx.compose.runtime.remember { counter }
    androidx.compose.runtime.LaunchedEffect(counter) { if (counter != beginning) perform() }
}

/** The core's hint for a refused "Aus Weiterschauen entfernen" (`HomeVm.notice`), the one sentence every system shows. */
internal const val REMOVAL_REFUSED = "Das Entfernen hat nicht geklappt."

/** Why the series did not answer; "nothing comes after this" would be a lie then. */
private fun seriesTrouble(app: SwiftlyApplication, e: Exception): String = when (val why = failureWord(e)) {
    null -> errorString(app, e)
    "offline", "server" -> errorString(app, java.io.IOException(e))
    else -> homeTrouble(app.serverAddress(), why).second
}

internal fun tileMenuAct(app: SwiftlyApplication, w: TileMenuRequest, was: String, open: (Destination) -> Unit) {
    val afterwards = w.afterwards
    if (app.playOnChosen(was, w.id)) return
    app.applicationRun.launch {
        when (was) {
            "abspielen", MORE_FROM_START -> {
                // Fetch fresh: the position in the list entry is often stale. For a series, the episode you are
                // on.
                val id = if (w.type != "Series") w.id else {
                    val series = try { JSONObject(withContext(Dispatchers.IO) { app.rk.series(w.id).await() }) }
                                 catch (e: CancellationException) { throw e }
                                 catch (e: Exception) { app.message.value = seriesTrouble(app, e); return@launch }
                    series.optJSONObject("stand")?.getString("id")
                        ?: run { app.message.value = translated("Danach kommt nichts mehr."); return@launch }
                }
                if (!continueWatchingAsking(app, id, fromStart = was == MORE_FROM_START)) app.message.value = translated("Der Server hat keine Datei zu diesem Titel.")
            }
            "uebersicht" -> open(Destination(w.id, w.name, w.type))
            "gesehen", "ungesehen" -> {
                val reason = withContext(Dispatchers.IO) { app.rk.watched(w.id, was == "gesehen").await() }
                if (reason.isNotEmpty()) app.message.value = errorString(app, Exception(reason)) else { app.watchStateChanged.intValue++; afterwards?.invoke() }
            }
            "entfernen" -> {
                // Gone from the row at once; the core's answer decides. A refusal puts the tile back and shows the core's hint.
                app.continueHidden.value += w.id
                val reason = withContext(Dispatchers.IO) { app.rk.fromContinueWatchingTake(w.id).await() }
                if (reason.isNotEmpty()) {
                    app.continueHidden.value -= w.id
                    AppLog.writeOut("[Weiterschauen] Entfernen abgelehnt: $reason")
                    app.message.value = translated(REMOVAL_REFUSED)
                } else { app.watchStateChanged.intValue++; afterwards?.invoke() }
            }
            "merken" -> {
                // The page's own toggle: ask the title for its state, then flip it.
                val now = runCatching { titleRead(withContext(Dispatchers.IO) { app.rk.title(w.id).await() }).remembered }.getOrNull()
                if (now == null) { app.message.value = translated("Die Fassungen konnten nicht geladen werden. Probier es gleich nochmal."); return@launch }
                val reason = withContext(Dispatchers.IO) { app.rk.remember(w.id, !now).await() }
                if (reason.isNotEmpty()) app.message.value = errorString(app, Exception(reason))
                else { app.titleCache[w.id]?.let { app.titleCache[w.id] = it.copy(remembered = !now) }; app.watchStateChanged.intValue++; afterwards?.invoke() }
            }
            "laden" -> app.downloadsCreate(listOf(w.id), w.name)
            "gemeinsam" -> sharedCreateOpen(app, w.id, w.name)
        }
    }
}

/**
 * On TV as a panel beside the held tile (menu key or long OK), without a title, as the system menu on tvOS: the same entries, the
 * devices behind one "Abspielen auf …". Focus returns to the tile (`FocusRemember`).
 */
fun tileMenuPanel(app: SwiftlyApplication, w: TileMenuRequest, open: (Destination) -> Unit) {
    if (!w.carries) return
    val beside = de.paulherter.swiftly.tv.TvPanelPlace.Beside
    val entries = de.paulherter.swiftly.tv.foldPlayOn(tileMenuEntries(app, w))
        .map { if (it.first == "ungesehen") it.copy(third = Glyph.EyeSlash) else it }
    app.sheet.value = SheetRequest("", entries.map { Choice(it.first, it.second) }, null,
        entries.associate { it.first to it.third }, tvPlace = beside) { was ->
        if (was != de.paulherter.swiftly.tv.PLAY_ON_GROUP) { tileMenuAct(app, w, was, open); return@SheetRequest }
        val devices = app.playTargets.value.map { Choice(PLAY_ON_PREFIX + it.deviceID, it.name) }
        app.sheet.value = SheetRequest("", devices, null, devices.associate { it.value to Glyph.Tv }, tvPlace = beside) { to -> tileMenuAct(app, w, to, open) }
    }
}

/**
 * The picture above the tile menu. The core guesses an untagged Primary for every item type (ub-thumbs2 #66), so a 404 or no
 * address at all shows the placeholder symbol, as on the tiles, never an empty box.
 */
@Composable
internal fun TileMenuPicture(address: String?, width: Dp, height: Dp) {
    var missing by remember(address) { mutableStateOf(address == null) }
    Box(Modifier.size(width, height), contentAlignment = androidx.compose.ui.Alignment.Center) {
        if (missing) {
            Symbol(Glyph.Film, 22.dp, color = Theme.fontVeryQuiet, modifier = Modifier.testTag("tile-picture-fallback"))
        }
        if (address != null) {
            ServerPicture(model = address, contentDescription = null, contentScale = ContentScale.Crop,
                       modifier = Modifier.fillMaxSize(), onMissing = { missing = true })
        }
    }
}
