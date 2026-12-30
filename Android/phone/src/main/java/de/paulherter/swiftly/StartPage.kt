package de.paulherter.swiftly

import de.paulherter.swiftly.design.parts.swiftlyItemMotion
import de.paulherter.swiftly.design.parts.LaunchEntrance
import de.paulherter.swiftly.design.parts.launchRow
import de.paulherter.swiftly.design.parts.swiftlyZoomSource
import de.paulherter.swiftly.rustcore.RuleTileTarget
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.shared.Theme
import androidx.compose.foundation.layout.wrapContentWidth
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext
import androidx.compose.foundation.combinedClickable
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import org.json.JSONObject

data class Tile(val id: String, val name: String, val type: String, val subline: String?,
                  val poster: String?, val landscape: String?, val progress: Double?,
                  val mark: String? = null, val markCount: Int = 0,
                  val detailsRow: String? = null, val remainingTime: String? = null,
                  val watched: Boolean = false, val episodeName: String? = null,
                  /** Only for the Watch Next shelf on TV (`TvContinueWatchingShelf.kt`). */
                  val runtimeSeconds: Double? = null, val positionSeconds: Double? = null,
                  /** TV header only (`HeaderInfo` in `tv/TvStart.kt`): rating, certification and description of
                      the focused title, as `HeaderInfo` reads them from the full `Item` on tvOS. The phone does not read them. */
                  val rating: Double? = null, val sharing: String? = null, val description: String? = null,
                  /** TV only: the backdrop, same address as `Title.backdrop`/`Series.backdrop` (`Kern.backdrop`), so
                      home and detail page show the same image and tone. */
                  val backdrop: String? = null,
                  /** "S2 · E5 · 12 min left": the line under a Continue Watching tile (`continueWatchingRow`). */
                  val continueWatchingRow: String? = null,
                  /** The core's list key: unique within its rail. */
                  val rowKey: String = id,
                  /** The series of an episode: the TV header takes stars, age rating and logo from it. */
                  val seriesId: String? = null)
/**
 * `key` is the raw, untranslated row name from the package (`StartRail.railsTitle` in
 * `StartRails.swift`, e.g. "Weiterschauen" or "Zuletzt hinzugefügt"), `null` for genre rows.
 * `title` is already translated and only for display. The Watch Next shelf needs the raw key: it
 * stays the same in every language setting, the translated title does not.
 */
data class Rail(val title: String, val key: String?, val landscape: Boolean, val tiles: List<Tile>,
                 /** Only for a chosen library or collection: its id; the header opens it. */
                 val library: String? = null,
                 /** New movies and new series: the area (`movies`, `tvshows`) and the order the header
                     opens it in (`StartRail.libraryJump`). */
                 val jumpArt: String? = null, val jumpSorting: String? = null,
                 /** The row id in the core's Home order (`StartOrder`): a fixed row's raw value or `library:<id>`; empty for genre rows. */
                 val id: String = "")

/**
 * **Cold start (roadmap SP-022): the rows of the last session at once, with their pictures.** The last answer of `Kern.home`
 * lives in the app's private no-backup folder (the addresses carry the session, so never in the settings or a backup), one
 * file per account. It is only a preview: the load right after replaces it, and a later account never reads another's.
 */
internal object StartPreview {
    /** The first screen's rows: how many rows and tiles are preloaded. */
    private const val ROWS = 4
    private const val TILES = 6

    private fun file(app: SwiftlyApplication): java.io.File? {
        val account = app.accountId().ifEmpty { return null }
        // A stable file name from the account id (FNV-1a, as `HomeStore.file_name` does); no id in the name.
        var h = -0x340d631b7bdddcdbL
        for (b in account.toByteArray()) { h = (h xor (b.toLong() and 0xff)) * 0x100000001b3L }
        return java.io.File(app.noBackupFilesDir, "startseite-vorschau-${java.lang.Long.toHexString(h)}.json")
    }

    fun write(app: SwiftlyApplication, json: String) {
        val f = file(app) ?: return
        runCatching { val t = java.io.File(f.path + ".tmp"); t.writeText(PreviewToken.out(json, token(app))); t.renameTo(f) }
    }

    /** The stored rows, or `null` (nothing stored, unreadable, or without a tile); preloads their pictures. */
    fun read(app: SwiftlyApplication): List<Rail>? {
        val f = file(app) ?: return null
        val rails = runCatching { if (f.isFile) railsRead(PreviewToken.back(f.readText(), token(app))) else null }.getOrNull() ?: return null
        if (rails.none { it.tiles.isNotEmpty() }) return null
        preload(app, rails)
        return rails
    }

    /** The first tiles of the first rows go to Coil now, so its memory cache has them when the tiles draw. */
    fun preload(app: SwiftlyApplication, rails: List<Rail>) {
        val loader = coil3.SingletonImageLoader.get(app)
        for (rail in rails.take(ROWS)) for (k in rail.tiles.take(TILES)) {
            val address = (if (rail.landscape) k.landscape ?: k.poster else k.poster) ?: continue
            loader.enqueue(coil3.request.ImageRequest.Builder(app).data(address).build())
        }
    }

    fun delete(app: SwiftlyApplication) { file(app)?.delete() }

    /** Rows kept by an earlier version still hold the token of their account, also of one that is not in front. */
    fun clean(app: SwiftlyApplication) {
        val tokens = listedAccounts(app.store.accounts).map { it.token }.filter { it.isNotEmpty() }
        app.noBackupFilesDir.listFiles { f -> f.name.startsWith("startseite-vorschau-") && f.name.endsWith(".json") }.orEmpty().forEach { f ->
            runCatching {
                val kept = f.readText()
                val clean = tokens.fold(kept) { text, token -> PreviewToken.out(text, token) }
                if (clean != kept) { val t = java.io.File(f.path + ".neu"); t.writeText(clean); t.renameTo(f) }
            }
        }
    }

    private fun token(app: SwiftlyApplication): String = app.store.accounts?.let { KernRules.bundleActive(it) }
        ?.let { runCatching { JSONObject(it).optString("accessToken") }.getOrNull() }.orEmpty()
}

/** The stored Home rows name their pictures by address; the account's token in it stays in the vault and comes back when they are read. */
internal object PreviewToken {
    private const val MARK = "~swiftly-token~"
    fun out(json: String, token: String): String = if (token.isEmpty()) json else json.replace("=$token", "=$MARK")
    fun back(json: String, token: String): String = json.replace("=$MARK", "=$token")
}

/**
 * The finished downloads as the server's item JSON, newest first (`HomeVm.setDownloaded` on the core side): the first
 * row of the Home answer while the server does not answer. Only files that are still on the device.
 */
internal fun DownloadManager.homeItems(): Array<String> =
    entries.value.filter { it.state == "fertig" && file(it.id) != null }
        .sortedByDescending { it.created }
        .map { p ->
            JSONObject().apply {
                put("Id", p.id)
                put("Name", p.title)
                put("Type", if (p.art == "folge") "Episode" else "Movie")
                p.series?.let { put("SeriesName", it) }
                p.seriesIdentifier?.let { put("SeriesId", it) }
                p.season?.let { put("ParentIndexNumber", it) }
                p.episode?.let { put("IndexNumber", it) }
                p.runtimeTicks?.let { put("RunTimeTicks", it) }
            }.toString()
        }.toTypedArray()

/** The "Geladen" row draws the pictures kept on the device (the server's addresses do not answer offline). */
internal fun List<Rail>.withDownloadImages(app: SwiftlyApplication): List<Rail> =
    if (none { it.id == "downloaded" }) this
    else map { r ->
        if (r.id != "downloaded") r
        else r.copy(tiles = r.tiles.map { k ->
            val p = app.downloads.entries(k.id)
            val file = p?.let { app.downloads.imageFile(it.id).takeIf { f -> f.exists() }
                ?: it.seriesIdentifier?.let { s -> app.downloads.imageFile(s).takeIf { f -> f.exists() } } }
            val address = file?.let { "file://" + it.absolutePath }
            if (address == null) k else k.copy(poster = address, landscape = address)
        })
    }

/** Reads the answer of `Kern.home`; the rows are already finished there. */
internal fun railsRead(json: String): List<Rail> {
    val rails = JSONObject(json).getJSONArray("reihen")
    return (0 until rails.length()).map { i ->
        val r = rails.getJSONObject(i)
        val key = if (r.isNull("titelSchluessel")) null else r.getString("titelSchluessel")
        val title = key?.let { translated(it) } ?: r.optString("name")
        val tiles = r.getJSONArray("kacheln")
        val library = r.optString("bibliothek").takeIf { r.has("bibliothek") && !r.isNull("bibliothek") && it.isNotEmpty() }
        val jumpArt = r.optString("sprungArt").takeIf { r.has("sprungArt") && !r.isNull("sprungArt") && it.isNotEmpty() }
        val jumpSorting = r.optString("sprungSortierung").takeIf { r.has("sprungSortierung") && !r.isNull("sprungSortierung") && it.isNotEmpty() }
        Rail(title, key, r.getBoolean("quer"), id = r.optString("kennung"), library = library, jumpArt = jumpArt, jumpSorting = jumpSorting,
             tiles = (0 until tiles.length()).map { k ->
            val o = tiles.getJSONObject(k)
            Tile(o.getString("id"), o.getString("name"), o.getString("typ"),
                   o.optString("unterzeile").takeIf { !o.isNull("unterzeile") },
                   o.optString("plakat").takeIf { !o.isNull("plakat") },
                   o.optString("quer").takeIf { !o.isNull("quer") },
                   if (o.isNull("fortschritt")) null else o.getDouble("fortschritt"),
                   o.optString("marke").takeIf { !o.isNull("marke") }, o.optInt("markenzahl"),
                   o.optString("angabenzeile").takeIf { !o.isNull("angabenzeile") },
                   o.optString("restzeit").takeIf { !o.isNull("restzeit") },
                   o.optBoolean("gesehen"),
                   o.optString("folgenname").takeIf { !o.isNull("folgenname") },
                   if (o.isNull("laufzeitSekunden")) null else o.getDouble("laufzeitSekunden"),
                   if (o.isNull("positionSekunden")) null else o.getDouble("positionSekunden"),
                   if (o.isNull("bewertung")) null else o.getDouble("bewertung"),
                   o.optString("freigabe").takeIf { !o.isNull("freigabe") },
                   o.optString("beschreibung").takeIf { !o.isNull("beschreibung") },
                   o.optString("kulisse").takeIf { o.has("kulisse") && !o.isNull("kulisse") },
                   o.optString("weiterschauenzeile").takeIf { o.has("weiterschauenzeile") && !o.isNull("weiterschauenzeile") },
                   o.optString("row_key").ifEmpty { o.getString("id") },
                   seriesId = o.optString("serienId").takeIf { o.has("serienId") && !o.isNull("serienId") })
        })
    }
}

/**
 * The rows without the tiles just removed from "Continue watching" (`SwiftlyApplication.continueHidden`); a row that
 * runs empty goes away with them. Continue Watching is the landscape row, as everywhere in this file.
 */
internal fun List<Rail>.withoutRemoved(gone: Set<String>): List<Rail> =
    if (gone.isEmpty()) this
    else map { r -> if (r.landscape) r.copy(tiles = r.tiles.filter { it.id !in gone }) else r }.filter { it.tiles.isNotEmpty() }

/** A load that no longer lists a removed title ends its hiding; one that still does keeps it hidden until the server catches up. */
internal fun SwiftlyApplication.continueHiddenAfterLoad(fresh: List<Rail>) {
    val listed = fresh.filter { it.landscape }.flatMap { r -> r.tiles.map { it.id } }.toSet()
    continueHidden.value = continueHidden.value.filter { it in listed }.toSet()
}

/** What the home rows depend on in the settings; the same key on the phone and the TV. */
internal fun startKey(e: Settings): String =
    listOf(e.newAccessDisconnected, e.startRails, e.startOut, e.startGenres, e.genreChips, e.startLibraries.map { it.id }, e.librariesOff, e.continueAndNextUpOneRow).joinToString("|")

/** The home answer carries the server's current names of the pinned rows; keep them for the settings (ids stay the stored truth). */
internal fun adoptResolvedLibraryNames(e: Settings, answered: List<Rail>) {
    val renamed = e.startLibraries.map { library ->
        answered.firstOrNull { it.library == library.id && it.title.isNotEmpty() }
            ?.let { library.copy(name = it.title) } ?: library
    }
    if (renamed != e.startLibraries) e.startLibraries = renamed
}

/**
 * **Coming back to the home page** (section change, a page closing): fetch only when what is on hand is
 * older than the grace period or was built with other settings, as `needsRefresh` does on Apple.
 * Compose tears the page down on every section change, and the effect below used to fetch each time.
 */
internal fun startFresh(app: SwiftlyApplication, key: String): Boolean =
    app.startRails != null && app.startKey == key && !KernRules.refreshDue(app.startLoaded)

/**
 * **From Continue Watching straight into playback** (`starte` in `HomeView`): fetch the position
 * fresh, the one from the list is often stale; a title with several versions starts the default one (long press on Play picks).
 * Without a plan the tap goes to the detail page. True = handled. [fromStart]: "Von vorn" of the tile menu.
 */
internal suspend fun continueWatchingAsking(app: SwiftlyApplication, id: String, fromStart: Boolean = false): Boolean {
    val loaded = runCatching { titleRead(withContext(Dispatchers.IO) { app.rk.title(id).await() }) }.getOrNull()
    if (loaded == null) { app.message.value = translated("Die Fassungen konnten nicht geladen werden. Probier es gleich nochmal."); return true }
    if (!loaded.planPresent) return false
    playDefault(app, id, tileStart(fromStart, loaded.resumeFrom), loaded.head)
    return true
}

/** Where a tile's playback begins: "Von vorn" at 0 whatever the server remembers, everything else at the remembered place. */
internal fun tileStart(fromStart: Boolean, remembered: Double?): Double? = if (fromStart) 0.0 else remembered

/** What a tap in the "Geladen" row plays: the file on the device at its remembered position; null when it is not (whole) there. */
internal fun downloadedPlay(entries: List<DownloadItem>, id: String): PlayRequest? =
    entries.firstOrNull { it.id == id && it.state == "fertig" }?.let { PlayRequest(it.id, it.resumeFrom) }

/** Mirrors `HomeView` in `Sources/Shared/HomeView.swift` (header, rows, tiles). */
@Composable
fun StartPage(app: SwiftlyApplication, open: (Destination) -> Unit,
              libraryJump: (String, String) -> Unit = { _, _ -> }, toDownloads: (() -> Unit)? = null, toLive: () -> Unit = {}) {
    var rails by remember { mutableStateOf(app.startRails ?: StartPreview.read(app)) }
    val run = rememberCoroutineScope()
    val jerk = rememberJerk()
    var starts by remember { mutableStateOf(false) }
    fun continueWatching(k: Tile) {
        if (starts) return
        starts = true
        run.launch {
            if (!continueWatchingAsking(app, k.id)) open(Destination(k.id, k.name, k.type))
            starts = false
        }
    }
    // Live TV shelf: the store of this account (built off the main thread), opened as the Live TV page opens it (iOS `HomeView`
    // `store.open()`): the list's now/next and the guide's first rows load with the start, so the Live TV tab shows them even when
    // the server is gone by the time it is opened.
    val context = androidx.compose.ui.platform.LocalContext.current
    var liveHome by remember { mutableStateOf<LiveStore?>(null) }
    androidx.compose.runtime.DisposableEffect(app.accountId()) {
        val job = run.launch { liveHome = withContext(Dispatchers.Default) { LiveStore.shared(app) }?.also { it.startObserving(); it.open(page = false) } }
        onDispose { job.cancel() }
    }
    ChannelListInSight(liveHome, "home")
    var error by remember { mutableStateOf<String?>(null) }
    // Why the core says the page has no answer (`homeFailure`): the page's one load state, not a guess from empty rows.
    var failure by remember { mutableStateOf<String?>(null) }
    val e = app.settings
    val seerr = remember(app) { app.seerrHomeFlow() }
    // How many loads are on their way. The lifecycle effect below fires on the very first composition as
    // well, next to the effect for the settings; without this a cold start fetched every row twice
    // (`HomeModel.runningRuns` on Apple).
    var running by remember { mutableIntStateOf(0) }
    /** [alone]: the media server's rows without the Seerr block, which has its own state. */
    suspend fun load(quiet: Boolean = false, alone: Boolean = false) {
        // During an account switch, that reloads, not the return to the page that coincides with it.
        if (AccountSwitchTransition.waits && !AccountSwitchTransition.switched) return
        running++
        if (!alone) run.launch { seerr.load() }
        val key = startKey(e)
        try {
            // The core's `HomeVm`, the model the iPhone reads (`HomeVmFeed`); the rows are finished there.
            val answer = HomeVmFeed.load(app)
            // A reload the core started (`followListsStale`) never takes an answer that says the server is away: the rows stay.
            if (quiet && answer.disturbed) return
            val answered = answer.rails.withDownloadImages(app)
            adoptResolvedLibraryNames(e, answered)
            val why = answer.failure
            // **A silent server over rows that are already there**: an answer that says "no answer" has no rows of its own, and
            // taking it blanked the page. The rows stay (the same as the iPhone's stored page) and the notice stands above them.
            val keeps = answered.isEmpty() && homeSilent(why) && !rails.isNullOrEmpty()
            if (!keeps) rails = answered.also { app.startRails = it; app.continueHiddenAfterLoad(it) }
            failure = why
            // An answer that says "no answer" is not fresh: coming back to the page asks again (as `TvStartPage` does).
            if (failure == null && !keeps && answered.any { it.tiles.isNotEmpty() })
                withContext(Dispatchers.IO) { StartPreview.write(app, HomeVmFeed.previewJson(answer.rails)) }
            if (failure == null) { app.startLoaded = System.currentTimeMillis(); app.startKey = key } else app.startKey = ""
            // The account's libraries and what they offer are asked with the rows while the server answers (iOS `loadViews` on the
            // home load): the core keeps them, so a library page opened after the server went away still finds its source, its title
            // menu and what it stored.
            if (failure == null) run.launch { runCatching { withContext(Dispatchers.IO) { app.rk.offeringLoad().await() } } }
            error = null
        } catch (e: Throwable) {
            if (!quiet) error = errorString(app, e)
        } finally {
            running--
        }
    }
    // The two Seerr switches (settings) and the order change the block: the core reads it again with the new values.
    // `coreSwitchesTaken`: also after a sync, which can bring cards closed on another device.
    val seerrSwitches = Triple(seerrArrivalOn(app), seerrRequestsOn(app), app.settings.coreSwitchesTaken())
    LaunchedEffect(app.seerrConnected.value, app.seerrAddress(), seerrSwitches) { seerr.load() }
    // Reload as soon as order, hidden rows or genres change; on entering the page only when it is due.
    LaunchedEffect(startKey(e)) { if (!startFresh(app, startKey(e))) load() }
    // **Refetch after watching, with no grace period**: Continue Watching is certainly stale then.
    val playsNow = app.play.value != null
    var hasPlay by remember { mutableStateOf(false) }
    LaunchedEffect(playsNow) { if (playsNow) hasPlay = true else if (hasPlay) { hasPlay = false; load() } }
    // And once more when the end report is through: only then does the server know the position.
    // Also after a change to the watch state (tile menu); `pagesRefresh` on iOS.
    val ended = app.playbackEnded.intValue + app.watchStateChanged.intValue
    val endedInitial = remember { ended }
    LaunchedEffect(ended) { if (ended != endedInitial) load() }
    // **Downloads known while the server does not answer, but no "Geladen" row yet**: ask again (the core shows the row only
    // then). The core's list arrives a moment after launch, so the first load can run before it; a changed list also lands here.
    val finishedIds = app.downloads.entries.value.filter { it.state == "fertig" }.joinToString("|") { it.id }
    val offlineNoRow = failure != null && rails?.none { it.id == "downloaded" } == true
    LaunchedEffect(finishedIds, failure) { if (finishedIds.isNotEmpty() && offlineNoRow && running == 0) load() }
    // Back in the app: reload if the state is older than the grace period from the package.
    @Suppress("DEPRECATION")
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            if (running == 0 && KernRules.refreshDue(app.startLoaded)) load()
        }
    }
    // **The reloads the core starts by itself** (another device watched something, the link came back, a delete): the rows
    // patch in quietly, nothing blanks and no spinner shows.
    LaunchedEffect(Unit) { followListsStale(app, { running > 0 }) { load(quiet = true) } }
    AsksWhenServerSilent(app, homeSilent(failure)) { load(alone = true) }
    // Long press on any tile: the tile menu with preview (`TileMenu`); on Continue Watching with
    // "Go to overview" and "Remove from Continue Watching". The page catches up afterwards.
    val afterwards: () -> Unit = { run.launch { load() } }
    val list = androidx.compose.foundation.lazy.rememberLazyListState()
    ToTopEffect(list)
    val density = androidx.compose.ui.platform.LocalDensity.current
    // How far it has scrolled; the header gradient builds up from it, like `distance.value` on iPhone.
    val offset by remember {
        androidx.compose.runtime.derivedStateOf {
            if (list.firstVisibleItemIndex > 0) 400f
            else list.firstVisibleItemScrollOffset / density.density
        }
    }

    // **The notice over the rows** (below; `HomeView` on iPhone). Coming or going, it moves every row below it. So it changes only while the
    // page is at the top (scrolled down, the change waits for the way back, instead of pushing what the reader is looking at), and the rows
    // make room in one eased move, as with every change of the rows (`swiftlyItemMotion`).
    val noticeWanted = homeSilent(failure) && !rails.isNullOrEmpty() && !AccountSwitchTransition.waits
    var noticeOpen by remember { mutableStateOf(noticeWanted) }
    val topEdge = with(density) { 40.dp.toPx() }
    val atTop by remember { androidx.compose.runtime.derivedStateOf { list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset < topEdge } }
    LaunchedEffect(noticeWanted, atTop) {
        if (!atTop || noticeOpen == noticeWanted) return@LaunchedEffect
        noticeOpen = noticeWanted
        // A LazyColumn keeps its first visible row where it is when an item appears above it, so a page at the top would show the notice
        // scrolled out of view. Stay on the first item instead: the notice takes the top and the rows below move down to make room.
        if (noticeWanted) list.requestScrollToItem(0, 0)
    }
    val noticeShown = noticeOpen

    // **No glow.** A colored glow used to sit behind the header; on iPhone it is gone, the home page
    // carries the same dark header gradient as every other page, and that only builds up when
    // something scrolls beneath it.
    // The look's glow sits behind everything (off in the original, `Looks.palette`).
    Box(Modifier.fillMaxSize()) {
    // The page's first picture: the first tile of the first row that has one (iOS `HomeView.glowImage`).
    val glowImage = rails?.firstNotNullOfOrNull { r -> r.tiles.firstOrNull()?.let { if (r.landscape) it.landscape ?: it.poster else it.poster ?: it.landscape } }
    LaunchedEffect(glowImage) { if (glowImage != null) StartGlow.image = glowImage }
    // The page stands: the blur veils, held since the process began, come up once.
    LaunchedEffect(Unit) { de.paulherter.swiftly.design.parts.SwiftlyVeilGate.releaseAfterFirstFrame() }
    // The system's "fully drawn" mark for the launch: the first time the page stands with its rows (cold-start time to a filled Start).
    LaunchedEffect(rails.isNullOrEmpty()) {
        if (!rails.isNullOrEmpty()) {
            var c = context
            while (c is android.content.ContextWrapper && c !is android.app.Activity) c = c.baseContext
            (c as? android.app.Activity)?.reportFullyDrawn()
        }
    }
    // What the list shows first, worked out the same way as the items below. A row that appears above the top one (the Seerr
    // arrival card answering after the cached rows) must not push the page down: iOS keeps a page at the top (runde8 cell 1).
    val switches = AccountSwitchTransition.waits
    val shown = if (switches || seerr.holdsPage()) emptyList() else (rails ?: emptyList()).withoutRemoved(app.continueHidden.value)
    val liveOn = liveHome?.tabs?.contains(de.paulherter.swiftly.rustcore.AppTab.LIVE_TV) == true
    val layout = if (switches || seerr.holdsPage()) emptyList() else homeLayout(app, shown, seerr, live = liveOn)
    val disrupted = (error != null || failure != null) && rails.isNullOrEmpty() && !switches
    val stands = rails != null && error == null && failure == null && !switches
    LaunchedEffect(stands) { app.homeStands.value = stands }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { app.homeStands.value = false } }
    // The rare support hint stands under "Weiterschauen"; without that row it is the first thing (iOS `HomeView.hintRail`).
    val hint = app.support.noticeShows && shown.isNotEmpty()
    val hintRow = if (hint) layout.indexOfFirst { it is HomeRowItem.RailRow && it.rail.id == "weiterschauen" } else -1
    val headKey: Any? = when {
        disrupted -> "gestoert"
        error != null -> "fehler"
        noticeShown -> "server-notice"
        rails == null && !switches -> "platzhalter0"
        hint && hintRow < 0 -> "unterstuetzen"
        e.genreChips && e.startGenres.isNotEmpty() && !switches -> "gattungschips"
        else -> layout.firstOrNull()?.let(::homeRowKey)
    }
    KeepTopWhenHeadChanges(list, headKey)
    // The top glow arrives with the first row, not before (the launch picker holds both).
    TabPage(app, translated(Region.Start.title), { offset }, open, glowImage = if (LaunchEntrance.hold) null else glowImage, titleless = true) { headerDp ->
    Box(Modifier.fillMaxSize()) {
        // **Pull to reload** (`.refreshable`): the page goes down with the finger, the wheel stands under the header.
        de.paulherter.swiftly.design.parts.SwiftlyRefreshable({ load() }, headerDp) {
        // An account switch starts a new list: the old account's rows are gone at once, nothing of them fades behind the switch.
        androidx.compose.runtime.key(switches) {
        LazyColumn(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list, verticalArrangement = Arrangement.spacedBy(Theme.railsSpacing),
                   // The rows start right under the header plus `Spacing.sm`, like the library pages (iOS HomeView.swift:419
                   // `.padding(.top, SwiftlyTokens.Spacing.sm)` under the TabPage header inset; the old 24 was the 58-pt margin era).
                   contentPadding = PaddingValues(top = headerDp + SwiftlyTokens.Spacing.sm.dp, bottom = LocalTabRoom.current),
                   modifier = Modifier.fillMaxSize().areaContent()) {
            // **A server error is not "nothing here", and not a footnote.**
            //
            // The error text used to be a quiet line in `warning` above an otherwise empty page, so the home
            // page looked like an empty server. The model is `HomeView.notPresent`: the whole area, the server
            // formula, and the ways out: retry, switch server and, when titles are saved on the device, Downloads. The
            // state comes from the core (`homeFailure`: the answer says "no answer"), never from empty rows. `warning` means "something is waiting
            // for someone"; here something went wrong, which is `error`.
            //
            // With no rows. If rows are already there and the server does not answer, they stay and the notice stands above
            // them (the item below); a refused sign-in or an unreadable answer have this page.
            // That page is no row: it stands in the middle of the screen, over the empty list (`HomeStatus` below).
            if (!disrupted) error?.let { item { Text(it, color = Theme.error, style = Theme.small, modifier = Modifier.padding(horizontal = Theme.edgeSpacing)) } }
            // **The same notice over the rows that are already there** (`HomeView` on iPhone): the page keeps what it showed and the
            // server does not answer. At the very top, the button waits while a retry runs.
            if (noticeShown) item(key = "server-notice") {
                DisturbHint(app.serverAddress(), failure, swiftlyItemMotion().launchRow(0),
                            spacingTop = 0.dp, loads = running > 0, retry = { run.launch { load() } })
            }
            // Placeholder in the shape of the rows, then a crossfade, no ring.
            // **Not built at all during an account switch**: on tap the old account's rows are gone at once,
            // and what arrives mid-flight is only set after landing, then staggered (`railEntrance`).
            if (rails == null && !disrupted && !switches) items(2, key = { "platzhalter$it" }) { i ->
                RailsPlaceholder(landscape = i == 0, swiftlyItemMotion(fadesIn = false).launchRow(i + 1))
            }
            // Only when the package says so (`SupportPrompt`); one tap closes it.
            if (hint && hintRow < 0) item(key = "unterstuetzen") {
                Box(swiftlyItemMotion()) { de.paulherter.swiftly.support.SupportHomeCard(app) }
            }
            // Genres either as chips or as rows, never both; the facade then omits the rows.
            if (e.genreChips && e.startGenres.isNotEmpty() && !switches) item(key = "gattungschips") {
                Box(swiftlyItemMotion().railEntrance(0)) { GenreChips(e.startGenres) { g -> open(Destination(g, g, "Genre")) } }
            }
            // The rows in the core's Home order (`startReihenfolge`): Seerr's two sections stand where the user put them, and the
            // block holds its room (skeleton cards) until Seerr answers, so the rows below never move.
            // "Läuft gerade" is a row of the same list (`live:now`, only while the core's tabs list Live TV): behind Continue watching and
            // Next episode until it is moved on the Startseite page (iOS `HomeView.orderedRows`).
            items(if (hintRow < 0) layout else layout.take(hintRow + 1) + HomeRowItem.Hint + layout.drop(hintRow + 1), key = ::homeRowKey) { row ->
                when (row) {
                    HomeRowItem.Hint -> Box(swiftlyItemMotion()) { de.paulherter.swiftly.support.SupportHomeCard(app) }
                    is HomeRowItem.LiveRow -> Box(swiftlyItemMotion().launchRow(layout.indexOf(row) + 1)) {
                        LiveNowRail(liveHome, toLive) { id -> liveHome?.select(id); openPlayerInLiveMode(context) }
                    }
                    is HomeRowItem.SeerrRow -> Box(swiftlyItemMotion().launchRow(layout.indexOf(row) + 1)) { SeerrHomePartView(app, seerr, row.part, open) }
                    is HomeRowItem.RailRow -> RailView(row.rail, open, libraryJump, { k ->
                        if (KernRules.tileTarget(row.rail.key, k.type, row.rail.id) != RuleTileTarget.PLAY) open(Destination(k.id, k.name, k.type))
                        // Offline the title page cannot load: a tap plays the file on the device (iOS `HomeView.playDownloaded`).
                        else if (row.rail.id == DOWNLOADED_ROW) { jerk(Jerk.Medium); downloadedPlay(app.downloads.entries.value, k.id)?.let { app.play.value = it } }
                        else continueWatching(k)
                    }, afterwards,
                        swiftlyItemMotion().railEntrance(row.index + 1))
                }
            }
        }
        }
        }
        // Nothing to list: the server does not answer, or it has nothing yet (iOS `HomeView.notPresent`).
        val barRoom = Modifier.fillMaxSize().padding(bottom = if (LocalWide.current) 0.dp else Theme.stripHeight)
        if (disrupted) Box(Modifier.launchRow(0).then(barRoom)) {
            val (heading, sentence) = homeTrouble(app.serverAddress(), failure, app.activeServer())
            // The server refused the token: one check, then the same revoked sign-off as at the start (u7-5 round 2).
            val why = PageFailure.of(failure)
            if (why == PageFailure.Refused) LaunchedEffect(failure, running > 0) { app.revokedFromPage() }
            // Titles saved on the device play without the server: the way there stays on the page that has nothing else to say.
            val downloadsWay = toDownloads?.takeIf { app.settings.downloadsAn && app.downloads.entries.value.isNotEmpty() }
            // While the retry is on its way the symbol breathes and the buttons wait (`EmptyState.serverDived` on iPhone).
            val retrying = running > 0
            EmptyState(why.glyph, heading, sentence, loads = retrying,
                mode = if (why == PageFailure.Offline) de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Offline else de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Error,
                primaryButton = if (retrying) null
                    else if (why.offersSignIn) translated("Neu anmelden") to { app.signInAgainFromPage() }
                    else translated("Erneut versuchen") to { run.launch { load() } },
                quietButton = if (retrying) null
                    else if (why.offersSignIn) translated("Erneut versuchen") to { run.launch { load() } }
                    else translated("Server wechseln") to { app.askSwitchServer() },
                secondQuietButton = if (retrying) null else downloadsWay?.let { translated("Downloads") to it })
        } else if (rails != null && !switches && !seerr.holdsPage() && liveHome?.homeRail?.tiles.isNullOrEmpty() &&
            layout.none { it !is HomeRowItem.LiveRow }) Box(Modifier.launchRow(0).then(barRoom)) {
            EmptyState(Glyph.Tray, translated("Hier ist noch nichts"), translated("Sobald auf deinem Server etwas liegt, taucht es hier auf."),
                quietButton = translated("Aktualisieren") to { run.launch { load() } })
        }
    }
    }
    }
}

private fun homeRowKey(row: HomeRowItem): Any = when (row) {
    is HomeRowItem.RailRow -> (row.rail.library?.let { "bib$it" } ?: row.rail.title)
    is HomeRowItem.SeerrRow -> "seerr-${row.part}"
    is HomeRowItem.LiveRow -> "live-jetzt"
    HomeRowItem.Hint -> "unterstuetzen"
}

/**
 * A LazyColumn anchors on its first visible key: when a row appears above it, the page stays on the old row and the new one sits
 * above the screen. A SwiftUI ScrollView at the top keeps showing the top. So when the first item changes while the list rests at the
 * very top, ask for item 0 in the same measure pass (`requestScrollToItem` overrides the key anchoring). A scrolled page is left alone.
 */
@Composable
internal fun KeepTopWhenHeadChanges(list: androidx.compose.foundation.lazy.LazyListState, headKey: Any?) {
    val seen = remember { arrayOf(headKey) }
    if (seen[0] != headKey) {
        seen[0] = headKey
        val restsAtTop = androidx.compose.runtime.snapshots.Snapshot.withoutReadObservation {
            list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0
        }
        if (restsAtTop) list.requestScrollToItem(0, 0)
    }
}

@Composable
private fun RailView(rail: Rail, open: (Destination) -> Unit, libraryJump: (String, String) -> Unit,
                     direct: ((Tile) -> Unit)?, afterwards: () -> Unit, modifier: Modifier = Modifier) {
    // 12 between title and row; the title is the rail header part (heading.rail), as `RailTitle`.
    Column(modifier.heightIn(min = homeRailHeight(rail.landscape, LocalWide.current)), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        // A chosen library or collection: the header opens it (mirrors `Rail` with `target` in HomeView).
        val header = Modifier.padding(horizontal = Theme.margin(LocalWide.current))
        // Long rails (new movies / series, libraries) carry a quiet "Alle ›" at the right that opens the same
        // destination as the title (iPhone `RailTitle(all:)`).
        val destination: (() -> Unit)? = when {
            rail.library != null -> { { open(collectionTarget(rail.library, rail.title, null)) } }
            // New movies and new series: their library, in the row's order.
            rail.jumpArt != null && rail.jumpSorting != null -> { { libraryJump(rail.jumpArt, rail.jumpSorting) } }
            else -> null
        }
        RailHead(rail.title, header, destination)
        LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.margin(LocalWide.current)),
                horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
            items(rail.tiles, key = { it.rowKey }) { k -> TileView(k, rail.landscape, continueWatching = rail.landscape, afterwards, swiftlyItemMotion(fadesIn = false), row = rail.title) { direct?.invoke(k) ?: open(Destination(k.id, k.name, k.type)) } }
        }
    }
}

/** The row heading with its quiet "Alle ›" (iPhone `RailTitle(all:)`): one for every row of the page, the Live TV row included. */
@Composable
private fun RailHead(title: String, modifier: Modifier, destination: (() -> Unit)?) {
    // The design part, as iOS `RailTitle` (Components.swift:44): heading.rail (20 semibold), "Alle ›" in label.link; the whole row is the tap area.
    de.paulherter.swiftly.design.parts.SwiftlyRailHeader(
        title, titleColor = Theme.font, linkColor = Theme.fontVeryQuiet,
        modifier = modifier.then(if (destination != null) Modifier.tapOn { destination() } else Modifier),
        link = if (destination != null) translated("Alle ›") else null, linkLabel = if (destination != null) translated("Alle") else null,
    )
}

/**
 * **Home row "Läuft gerade"**, built like "Weiterschauen" (iPhone `LiveNowShelf`): the rail heading with "Alle ›" to the Live TV tab, landscape tiles in the
 * rail's size, the progress on the tile's bottom edge, title and quiet line under it. The tile shows the channel logo freely on the tile surface
 * (no live picture: that would open a stream per tile). Draws nothing while the core's shelf is empty.
 */
@Composable
private fun LiveNowRail(store: LiveStore?, all: () -> Unit, tune: (String) -> Unit) {
    val shelf = store?.homeRail ?: return
    if (shelf.tiles.isEmpty()) return
    Column(Modifier.fillMaxWidth().heightIn(min = homeRailHeight(landscape = true, LocalWide.current)), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        RailHead(shelf.title, Modifier.padding(horizontal = Theme.margin(LocalWide.current)), all)
        LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.margin(LocalWide.current)), horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
            val keys = uniqueRowKeys(shelf.tiles.map { it.channel.id })
            itemsIndexed(shelf.tiles, key = { n, _ -> keys[n] }) { _, t ->
                de.paulherter.swiftly.design.parts.SwiftlyTile(
                    mode = de.paulherter.swiftly.design.parts.SwiftlyTileMode.Landscape,
                    size = if (LocalWide.current) de.paulherter.swiftly.design.parts.SwiftlyTileSize.Pad else de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
                    title = t.title, modifier = swiftlyItemMotion(), subtitle = t.sub.ifEmpty { null }, progress = t.progress?.takeIf { it > 0 },
                    look = rememberTileLook(), accessibilityLabel = listOf(t.title, t.sub).filter { it.isNotEmpty() }.joinToString(", "),
                    onClick = { tune(t.channel.id) },
                ) {
                    // `Theme.area` with the logo at half the tile (iPhone `LiveLogoImage(width: width * 0.5, height: height * 0.5)`).
                    Box(Modifier.fillMaxSize().background(Theme.area), contentAlignment = Alignment.Center) {
                        LogoTile(t.channel, 150.dp, 84.dp)
                    }
                }
            }
        }
    }
}

/** `SwiftlyTile` (poster 116 x 174, landscape 300 x 169 as the package reads them); the zoom source and the tap's note are the tile's. */
@Composable
private fun TileView(k: Tile, landscape: Boolean, continueWatching: Boolean, afterwards: () -> Unit, modifier: Modifier = Modifier, row: String = "", perform: () -> Unit) {
    // The page zooms out of this tile (`swiftlyZoomSource`, given as `zoomRow`/`zoomId`); the tap notes which tile of which row it was.
    val pick = de.paulherter.swiftly.design.parts.swiftlyZoomPick()
    // The quiet line under the name: on Continue Watching with time left, "S2 · E5 · 12 min left".
    val subline = (if (continueWatching) k.continueWatchingRow else null) ?: k.subline
        // A film in "Continue watching" has no runtime row yet: the year from the details line stays under it, as iOS shows it.
        ?: (if (continueWatching) k.detailsRow?.split(" · ", "·", "•")?.map { it.trim() }?.firstOrNull { it.length == 4 && it.all(Char::isDigit) } else null)
    val address = if (landscape) k.landscape ?: k.poster else k.poster
    val menu = tilePressMenu(TileMenuRequest(k.id, k.name, k.type, address, landscape, tileMenuRow(k),
        continueWatching = continueWatching, resumeSeconds = k.positionSeconds, runtimeSeconds = k.runtimeSeconds, afterwards = afterwards,
        watchKnown = true, watched = k.watched))
    // **A tile is ONE element for TalkBack**, not picture plus two text lines separately.
    val share = k.progress?.takeIf { it > 0.0 && it < 1.0 }
    val description = listOfNotNull(
        k.name, subline,
        share?.let { translated("%lld Prozent gesehen", (it * 100).toInt()) } ?: if (k.watched) translated("Gesehen") else null
    ).joinToString(", ")
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = if (landscape) de.paulherter.swiftly.design.parts.SwiftlyTileMode.Landscape else de.paulherter.swiftly.design.parts.SwiftlyTileMode.Poster,
        size = if (LocalWide.current) de.paulherter.swiftly.design.parts.SwiftlyTileSize.Pad else de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        width = if (!landscape && LocalWide.current) Theme.railsWidth(true).value else null,
        title = k.name, modifier = modifier.reveal(), subtitle = subline,
        progress = k.progress?.takeIf { it > 0 }?.toFloat(),

        look = rememberTileLook(), accessibilityLabel = description,
        onClick = { pick?.note(row, k.id); perform() },
        menu = menu, zoomRow = row, zoomId = k.id,
    ) { TileCover(address, if (k.type == "Episode" || k.type == "Series") Glyph.Tv else Glyph.Film) }
}

/** The picture of a home row's tile, as [TileView] draws it: the loading row takes the same size (iOS `railsLandscapeWidth`, `railsWidth`). */
internal fun homeTileSize(landscape: Boolean, wide: Boolean): androidx.compose.ui.unit.DpSize {
    val (width, height) = de.paulherter.swiftly.design.parts.SwiftlyTileMetrics.picture(
        if (landscape) de.paulherter.swiftly.design.parts.SwiftlyTileMode.Landscape else de.paulherter.swiftly.design.parts.SwiftlyTileMode.Poster,
        if (wide) de.paulherter.swiftly.design.parts.SwiftlyTileSize.Pad else de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        if (!landscape && wide) Theme.railsWidth(true).value else null)
    return androidx.compose.ui.unit.DpSize(width.dp, height.dp)
}

/**
 * **One height for a home row, loaded or not** (iOS `Theme.railBlockHeight`): title line 28, 12 spacing, picture, 8 spacing, text block 34.
 * A minimum, so a larger system type may still grow the row.
 */
internal fun homeRailHeight(landscape: Boolean, wide: Boolean): Dp =
    28.dp + SwiftlyTokens.Spacing.md.dp + homeTileSize(landscape, wide).height + SwiftlyTokens.Spacing.sm.dp + 34.dp

/** Mirrors `RailsPlaceholder`: title bar 148 × 18 in a line of 24, below it four tiles in the shape that will come; as tall as the real row. */
@Composable
internal fun RailsPlaceholder(landscape: Boolean, modifier: Modifier = Modifier) {
    val tile = homeTileSize(landscape, LocalWide.current)
    Column(modifier.heightIn(min = homeRailHeight(landscape, LocalWide.current)), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        LoadField(Modifier.padding(horizontal = Theme.margin(LocalWide.current), vertical = 3.dp).size(148.dp, 18.dp), 4.dp)
        Row(Modifier.padding(horizontal = Theme.margin(LocalWide.current)).wrapContentWidth(Alignment.Start, unbounded = true),
            horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
            repeat(4) { LoadField(Modifier.size(tile)) }
        }
    }
}

/**
 * The quiet line under the long-press preview, as iOS `TitlePreviewPane.row` builds it: an episode shows its code, its own name and
 * the runtime ("S2 · E2 · Folge 2 · 45 Min."), no year; everything else the details line.
 */
internal fun tileMenuRow(k: Tile): String? {
    val details = k.detailsRow ?: return k.episodeName
    // A film or series: year · runtime, iOS `item.secondaryLine` in `TitlePreviewPane` (TileMenu.swift:365), by the core's rule.
    if (k.type != "Episode") {
        val year = details.split(" · ", "·").map { it.trim() }.firstOrNull { it.length == 4 && it.all(Char::isDigit) }?.toLongOrNull()
        return KernRules.tileMenuRow(year, k.runtimeSeconds?.let { (it * 10_000_000.0).toLong() }).ifEmpty { details }
    }
    val parts = details.split(" · ").map { it.trim() }.filterNot { it.length == 4 && it.all(Char::isDigit) }.toMutableList()
    val name = k.episodeName?.takeIf { it.isNotBlank() } ?: return parts.joinToString(" · ")
    // The name follows the episode code ("S2", "E2"), before the runtime.
    val code = Regex("^\\p{L}{1,3}\\.?\\s?\\d+$")
    parts.add(parts.indexOfFirst { !code.matches(it) }.let { if (it < 0) parts.size else it }, name)
    return parts.joinToString(" · ")
}
