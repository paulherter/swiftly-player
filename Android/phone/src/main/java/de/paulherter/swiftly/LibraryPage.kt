package de.paulherter.swiftly

import de.paulherter.swiftly.design.parts.swiftlyGlideTo
import de.paulherter.swiftly.design.parts.swiftlyZoomSource
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.rustcore.FilterPick
import de.paulherter.swiftly.rustcore.FilterSheetPart
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.text.NumberFormat

data class GridTile(val id: String, val title: String, val type: String, val subline: String?, val poster: String?,
                        val progress: Double?, val mark: String?, val markCount: Int,
                        /** The tile's key in the index strip (`AlphabetIndex.key(of:sorting:)`). */
                        val letter: String? = null,
                        /** The core's list key: unique within one list (the id repeats where a list holds a title twice). */
                        val rowKey: String = id,
                        /** The hold menu's preview line: year, runtime, genre (core `menuezeile`, iOS `Item.secondaryLine`). */
                        val menuRow: String? = null,
                        /** The core grid's facts for that line when it comes without one (`TileFacts.year`, `runTimeTicks`). */
                        val year: Int? = null, val runTimeTicks: Long? = null,
                        /** Where the title was left (`TileFacts.positionTicks`): the hold menu offers "Fortsetzen" and "Von vorn". */
                        val positionTicks: Long? = null) {
    val positionSeconds: Double? get() = positionTicks?.takeIf { it > 0 }?.let { it / 10_000_000.0 }
    val runtimeSeconds: Double? get() = runTimeTicks?.takeIf { it > 0 }?.let { it / 10_000_000.0 }
}

private fun JSONObject.textOrNull(inputField: String): String? = if (isNull(inputField)) null else getString(inputField)

/** Reads a tile from `Kern.libraryPage` and `Kern.titleField`, same shape. */
fun gridTileRead(k: JSONObject) = GridTile(
    k.getString("id"), k.getString("titel"), k.optString("typ"), k.textOrNull("unterzeile"), k.textOrNull("plakat"),
    if (k.isNull("fortschritt")) null else k.getDouble("fortschritt"), k.textOrNull("marke"), k.optInt("markenzahl"),
    k.textOrNull("buchstabe"), k.optString("row_key").ifEmpty { k.getString("id") }, k.optString("menuezeile").ifEmpty { null })

/** The words for sorting and filtering come from the package, the same as on Apple and Linux. */
object Choices {
    private val json by lazy { JSONObject(KernRules.labels()) }
    val sortings: List<Choice> by lazy { read("sortierung") }
    val filter: List<Choice> by lazy { read("filter") }
    private fun read(inputField: String): List<Choice> = json.getJSONArray(inputField).let { a ->
        (0 until a.length()).map { a.getJSONObject(it).let { o -> Choice(o.getString("wert"), o.getString("text")) } }
    }
    /** The direction rows of the sort sheet (`SortEntry.turned`): ids as on iOS. */
    val directions: List<Choice> by lazy { listOf(Choice("aufsteigend", translated("Aufsteigend")), Choice("absteigend", translated("Absteigend"))) }
    fun text(list: List<Choice>, value: String) = list.firstOrNull { it.value == value }?.text ?: value
}

/**
 * The core's filter sheet (`FilterSheetPart.lines`) flattened for the two sheet widgets of Android (the phone sheet and
 * the TV panel): one row per line, value `c<index>`; a heading goes above the line that has one; the "loading" line
 * (years and languages not fetched yet) has no pick and does nothing. What a row means lives in the core.
 */
class FilterRows(part: FilterSheetPart) {
    val title: String = part.title
    val entries: List<Choice> = part.lines.mapIndexed { i, l -> Choice("c$i", l.label) }
    val headings: Map<String, String> = part.lines.withIndex().mapNotNull { (i, l) -> l.heading?.let { "c$i" to it } }.toMap()
    val ticked: Set<String> = part.lines.withIndex().filter { it.value.selected }.map { "c${it.index}" }.toSet()
    private val picks: Map<String, FilterPick> = part.lines.withIndex().mapNotNull { (i, l) -> l.pick?.let { "c$i" to it } }.toMap()
    val inactive: Set<String> = part.lines.withIndex().filter { it.value.pick == null }.map { "c${it.index}" }.toSet()
    /** Years or languages are still being fetched. */
    val loading: Boolean get() = inactive.isNotEmpty()
    fun pick(value: String): FilterPick? = picks[value]
    fun request(select: (String) -> Unit) = SheetRequest(title, entries, null, categories = headings, ticked = ticked,
                                                       inactive = inactive, select = select)
}

/** An entry in the title menu: `SectionSelection` with its label; `name` only for libraries. */
data class OfferingEntry(val value: String, val name: String?, val category: Boolean)

/**
 * Counterpart of `LibraryModel` plus the scope choice from `LibraryView`: "Alle",
 * "Sammlungen", then the libraries. The rules (`SectionOffering`, `TitleFilter`) live in the
 * package and arrive through the core; this only holds what the page shows. Lives in the app,
 * not the page, since a scope change would otherwise empty the grid.
 *
 * Sort, direction and filter survive a restart, per location (`sortierung.movies`, `richtung.movies`, `filter.movies`), and **the core's
 * `LibraryVm` is their only owner**, as on iOS: `sorting` and `filter` here only show what it remembers (`adopt`, `mirror`) and every
 * pick is handed to it. The choice is stored under `bibliothek-<art>`, the same name the library choice used before, so a chosen
 * library stays chosen (`SectionSelection.rememberValue`).
 */
class LibraryState(val art: String, private val store: Store, startSorting: String = KernRules.defaultPageSorting()) : PagedTiles {
    override var items by mutableStateOf<List<GridTile>>(emptyList()); private set
    var total by mutableIntStateOf(0); private set
    var loads by mutableStateOf(true); private set
    /** The server did not answer, as opposed to "nothing here". */
    var disrupted by mutableStateOf(false); private set
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null); private set
    /** The last answer was none: the server is away and may come back, also while titles stand. The page then asks again by itself (F-341). */
    var silent by mutableStateOf(false); private set
    /** A try the page makes by itself is on its way: the notice stays until the answer is there, instead of placeholders with every try. */
    private var quietTry = false
    /** What the title offers to choose from; a menu only from `isMenu`. */
    var offering by mutableStateOf<List<OfferingEntry>>(emptyList()); private set
    var isMenu by mutableStateOf(false); private set
    /** `all`, `collections` or a library id. */
    var choice by mutableStateOf("alle"); private set
    /** The collections of this scope; in memory as soon as the offer knows them. */
    var collectionList by mutableStateOf<List<CollectionTile>>(emptyList()); private set
    /** The video playlists with entries in this scope (`PlaylistDirectory`); in memory like the collections. */
    var playlistList by mutableStateOf<List<CollectionTile>>(emptyList()); private set
    /** The core's remembered order, as shown; the page default until the core's list exists (`adopt`). */
    var sorting by mutableStateOf(startSorting); private set
    /** The index strip of the list (`LibraryModel.alphabet`); empty while there is none. */
    var letters by mutableStateOf<List<LetterEntry>>(emptyList()); private set
    /** The core's remembered filter (`alle|j2010-2019|sdeu`), as shown. */
    var filter by mutableStateOf("alle"); private set
    /** The core's remembered values are in; a load waits for it (without a core it ends at once, the defaults stand). */
    var adopted by mutableStateOf(false); private set
    /** The core's grid for the place and the choice: it loads, pages, sorts and filters; this class only shows it and hands it the picks. */
    private var vm: de.paulherter.swiftly.rustcore.LibraryVm? = null
    /** Which source the grid reads (`ShelfSource.key`); another choice makes a new grid, sort and filter stay (they are the place's). */
    private var vmSource: String? = null
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + Dispatchers.Default)
    private var follower: kotlinx.coroutines.Job? = null
    /** The whole-list strip was fetched for this order and filter (`LibraryVm.loadAlphabet`), once. */
    private var stripFor: String? = null
    /** That fetch ended (answered or not): from then on the strip may also come from the loaded titles. */
    private var stripAnswered: String? = null
    /** The core's remembered direction of the order, as shown (`richtung.<place>`). */
    var descending by mutableStateOf(false); private set
    /** The grid said "loading more" (or has more): the page only reads it. */
    private var moreAvailable by mutableStateOf(false)
    override var fetching by mutableStateOf(false); private set
    override var reloading by mutableStateOf(false); private set
    /** `LibraryView.offeringId`: when it changes, the choice is re-checked. */
    private var identifier: String? = null

    override val stillMorePresent: Boolean get() = !listSelected && moreAvailable
    val collectionsSelected: Boolean get() = choice == "sammlungen"
    val playlistsSelected: Boolean get() = choice == "wiedergabelisten"
    /** "Sammlungen" and "Wiedergabelisten" come from memory, not from a query (`listChoice` on iOS). */
    val listSelected: Boolean get() = collectionsSelected || playlistsSelected
    /** What the count badge shows. */
    val shown: Int get() = when {
        collectionsSelected -> collectionList.size
        playlistsSelected -> playlistList.size
        else -> total
    }

    /** The core's filter sheet for this list, as last read (the TV panel draws it; the phone builds its sheet from the same call). */
    var sheetRows by mutableStateOf<FilterRows?>(null); private set

    /** Takes the core's remembered order and filter over, once, before the first load (nothing is picked, nothing is written). */
    suspend fun adopt(kern: RustKern) {
        if (adopted) return
        val core = withContext(Dispatchers.IO) { kern.libraryVm(art, art) }
        if (core != null) install(core, null)
        adopted = true
    }

    /** Makes [core] the grid shown; the old one stops being followed. Nothing is fetched here. */
    internal fun install(core: de.paulherter.swiftly.rustcore.LibraryVm, source: String?) {
        follower?.cancel()
        vm = core
        vmSource = source
        follower = scope.followVm(core) { show(core) }
    }

    /** Several states change in the same frame, also from a background thread. */
    private fun together(write: () -> Unit) {
        val step = androidx.compose.runtime.snapshots.Snapshot.takeMutableSnapshot()
        val done = try { step.enter(write); step.apply().succeeded } finally { step.dispose() }
        if (!done) write()
    }

    /** Shows what the core's grid stands on now: the titles, the load state, the order and the filter. */
    private fun show(core: de.paulherter.swiftly.rustcore.LibraryVm) {
        if (vm !== core) return
        val status = core.status()
        val grid = core.grid()
        sorting = RememberedWords.sortingRaw(status.sorting)
        descending = status.descending
        filter = RememberedWords.filterValue(status.filter, status.years?.from?.toInt(), status.years?.to?.toInt(), status.language)
        pillText = core.pillText()
        val tiles = if (listSelected) null else grid.tiles.map(::gridTileOf)
        // In one step: a frame between "no longer loading" and the new titles took "Erneut versuchen" away under the focus.
        together {
            moreAvailable = status.moreAvailable
            loadMoreFailed = status.loadMoreFailed
            fetching = status.loadingMore
            if (tiles != null) items = tiles
        }
        moreSilent = nextPageSilent(moreSilent, status.loadingMore, status.loadMoreFailed && status.moreAvailable)
        if (tiles == null) { reloading = false; return }
        total = grid.total.toInt()
        val load = core.load().load
        val asked = "${status.sorting}|${status.descending}|$filter|$vmSource"
        val busy = status.refreshing || load is de.paulherter.swiftly.rustcore.LoadState.Loading || load is de.paulherter.swiftly.rustcore.LoadState.Refreshing
        if (!busy) answeredFor = asked
        refilling = busy && items.isNotEmpty() && answeredFor != asked
        val shows = vmShows(load, items.isNotEmpty())
        if (!busy) silent = homeSilent(failureWord(load))
        if (!(busy && quietTry && silent && items.isEmpty())) {
            cause = failureWord(load)
            loads = shows == VmShows.Waiting
            disrupted = shows == VmShows.Disrupted
        }
        // Last: whoever waits for the end of the reload sees the new titles, and `loadMore` lets the request through.
        reloading = busy
        // "By name" shows every letter, not only the loaded ones: the whole list is fetched once per order and filter.
        val strip = "${status.sorting}|$filter|$vmSource"
        letters = stripLetters(core.alphabetKnown(), stripAnswered == strip) { core.alphabet() }
        if (status.sorting == de.paulherter.swiftly.rustcore.Sorting.NAME && shows == VmShows.Titles && stripFor != strip) {
            stripFor = strip
            scope.launch { try { core.loadAlphabet() } catch (e: CancellationException) { throw e } catch (_: Exception) {} ; stripAnswered = strip; show(core) }
        }
    }

    /** The strip entry the tile at [index] lies under (the strip's own positions), for the letter that lights while the grid scrolls. */
    fun letterAt(index: Int): String? = letters.lastOrNull { it.first <= index }?.letter ?: letters.firstOrNull()?.letter

    /** An order was picked: handed to the core, which remembers it and reloads. */
    fun sortingSet(value: String) {
        val core = vm
        if (core == null) { sorting = value; return }
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetSorting(RememberedWords.sorting(value)))
    }

    /** The direction was picked: handed to the core, which remembers it next to the order and reloads. */
    fun directionSet(descending: Boolean) {
        val core = vm ?: return
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetDescending(descending))
    }

    /** The filter goes back to "all", years and language included. */
    fun filterReset() {
        val core = vm
        if (core == null) { filter = "alle"; return }
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetFilter(de.paulherter.swiftly.rustcore.LibraryFilter.ALL))
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetYears(null))
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetLanguage(null))
    }

    /** Reads the sheet for the current list; `null` while there is no grid. */
    suspend fun sheetRead(offered: List<String>): FilterRows? {
        val core = vm ?: return null
        val statuses = offered.mapNotNull { raw -> de.paulherter.swiftly.rustcore.LibraryFilter.values().firstOrNull { RememberedWords.filterRaw(it) == raw } }
        return FilterRows(withContext(Dispatchers.IO) { core.filterSheet(statuses) }).also {
            sheetRows = it
            if (BuildConfig.DEBUG) AppLog.writeOut("[Filter] sheet rows: " + it.entries.joinToString("; ") { e ->
                (it.headings[e.value]?.let { h -> "[$h] " } ?: "") + e.text + (if (e.value in it.ticked) " (x)" else "") })
        }
    }

    /**
     * The sheet opens (`LoadFilterOptions`): show the rows as they are, and when the years and languages are still unknown
     * ask the core to fetch them once and show the rows again as they arrive (`show` is called again).
     */
    suspend fun sheetOpened(offered: List<String>, show: (FilterRows) -> Unit) {
        val core = vm ?: return
        val rows = sheetRead(offered) ?: return
        show(rows)
        if (!rows.loading) return
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.LoadFilterOptions)
        var seen = core.version()
        repeat(40) {
            seen = try { kotlinx.coroutines.withTimeoutOrNull(500) { core.changed(seen).version } ?: seen } catch (e: CancellationException) { throw e } catch (_: Exception) { return }
            val now = sheetRead(offered) ?: return
            if (!now.loading) { show(now); return }
        }
    }

    /** A row was tapped: the core says what the filter becomes (`LibraryVm.pick`). */
    fun sheetPick(rows: FilterRows, value: String) {
        val core = vm ?: return
        rows.pick(value)?.let { scope.launch { core.pick(it) } }
    }

    /** What the pill shows: status, years and language in the core's words. */
    fun pill(kern: RustKern): String = pillText ?: kern.filterPill(filter)
    /** Kept as state, so the pill also changes when the new filter leaves the same titles in the grid. */
    internal var pillText by mutableStateOf<String?>(null); private set
    fun select(value: String) { choice = value; store.remember("bibliothek-$art", value) }

    /** `LibraryView.label`: "Alle" reads "Alle Filme" in the menu, libraries as the server names them. */
    fun label(value: String): String = when (value) {
        "alle" -> translated(if (art == "tvshows") "Alle Serien" else "Alle Filme")
        "sammlungen" -> translated("Sammlungen")
        "wiedergabelisten" -> translated("Wiedergabelisten")
        else -> offering.firstOrNull { it.value == value }?.name.orEmpty()
    }

    /** The "Bibliotheken" heading before the first library (`SectionOffering.firstLibrary`). */
    val categories: Map<String, String> get() =
        offering.firstOrNull { it.category }?.let { mapOf(it.value to translated("Bibliotheken")) }.orEmpty()

    /** Why the offer did not come, in the core's word. */
    private var offeringTrouble: String? = null

    /** Reads the offer and checks the remembered choice against it. `false`: the server was silent. */
    private suspend fun offeringRead(kern: RustKern): Boolean = try {
        val o = JSONObject(withContext(Dispatchers.IO) {
            kern.sectionOffering(art, store.rememberValue("bibliothek-$art") ?: "alle").await()
        })
        val a = o.getJSONArray("eintraege")
        offering = (0 until a.length()).map { a.getJSONObject(it).let { e ->
            OfferingEntry(e.getString("wert"), e.textOrNull("name"), e.optBoolean("rubrik")) } }
        isMenu = o.optBoolean("istMenue")
        // The remembered choice belongs to an account: a library that no longer exists quietly falls
                // back to "Alle" instead of querying a foreign id.
        choice = o.getString("wahl")
        identifier = o.getString("kennung")
        true
    } catch (e: CancellationException) { throw e } catch (e: Exception) { offeringTrouble = failureWord(e); false }

    /** The next page did not come; the TV offers to ask again at the end of the grid. */
    var loadMoreFailed by mutableStateOf(false); private set
    /** Titles are there and the next page did not come: the page asks for it again by itself (F-355). */
    var moreSilent by mutableStateOf(false); private set
    /** Another order or filter was picked and its titles are on their way: the grid still shows the old ones (the TV dims them). */
    var refilling by mutableStateOf(false); private set
    private var answeredFor: String? = null

    /** The page appeared, or the choice changed: reads the offer, points the grid at the choice and asks it to load (once). */
    suspend fun load(kern: RustKern, quiet: Boolean = false) {
        quietTry = quiet
        adopt(kern)
        loadRun(kern)
    }

    private suspend fun loadRun(kern: RustKern) {
        if (!quietTry || !silent) { disrupted = false; silent = false }
        if (!offeringRead(kern)) {
            // No server and no content look the same here; told apart by whether the offer arrived at all.
            disrupted = items.isEmpty() && !listSelected
            silent = offeringTrouble == null || homeSilent(offeringTrouble)
            loads = false
            return
        }
        pageLoad(kern)
        lookUp(kern)
    }

    /**
     * The lists went stale ([followListsStale]): the cards of the collections and playlists are read again ("Sammlungen im Querformat").
     * The grid is not asked here, the core's `LibraryVm` follows the same signal by itself. Without an answer everything stays.
     */
    suspend fun cardsRefresh(kern: RustKern) = lookUp(kern)

    /**
     * Collections and mixed libraries arrive on the side (`offeringLoad`): the page does not wait
     * for them. If that changes what "Alle" reads or what may be chosen, it reloads, like
     * `onChange(of: offeringId)` on iOS.
     */
    private suspend fun lookUp(kern: RustKern) {
        try { withContext(Dispatchers.IO) { kern.offeringLoad().await() } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { return }
        try {
            val a = JSONArray(withContext(Dispatchers.IO) { kern.collections(art).await() })
            collectionList = (0 until a.length()).map { collectionTileRead(a.getJSONObject(it)) }
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        try {
            val a = JSONArray(withContext(Dispatchers.IO) { kern.playlists(art).await() })
            playlistList = (0 until a.length()).map { collectionTileRead(a.getJSONObject(it)) }
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        val before = identifier
        val oldSelection = choice
        if (!offeringRead(kern)) return
        // The offer changed what the choice means: only another source needs another load (the same one is loading already).
        if (identifier != before || choice != oldSelection) pageLoad(kern, onlyIfMoved = true)
    }

    /**
     * Points the core's grid at the choice and starts its load. The grid is the only one that loads: the same source asks it to load
     * again (a standing grid keeps its size, `Load`), another source gets a new grid with the same remembered order and filter.
     */
    private suspend fun pageLoad(kern: RustKern, onlyIfMoved: Boolean = false) {
        // The list is already in memory: "Sammlungen" appears in the menu only if there are any.
        if (listSelected) { loads = false; return }
        try {
            val source = withContext(Dispatchers.IO) { kern.sectionSource(art, choice) }
            if (source == null) { loads = false; items = emptyList(); total = 0; letters = emptyList(); return }
            val key = "${source.parent}|${source.onlyOut.joinToString(",")}|${source.art}|${source.collection}"
            var core = vm
            if (onlyIfMoved && core != null && vmSource == key) return
            if (core == null || vmSource != key) {
                core = withContext(Dispatchers.IO) { kern.libraryVm(art, art, source) }
                if (core == null) { disrupted = items.isEmpty(); loads = false; return }
                install(core, key)
            }
            core.send(de.paulherter.swiftly.rustcore.LibraryIntent.Load)
        } catch (e: CancellationException) {
            // A cancellation is not a failure: its successor is already loading.
            throw e
        } catch (e: Exception) {
            // What is already there stays.
            cause = failureWord(e)
            silent = homeSilent(cause)
            disrupted = items.isEmpty()
            loads = false
        }
    }

    /**
     * A collection's list (iOS `CollectionView`: a `LibraryModel` without a name): the same grid, but nothing of it is remembered, and it
     * starts in the order this state was made with.
     */
    suspend fun collectionLoad(kern: RustKern, id: String, section: String?) {
        val standing = vm
        if (standing != null) { standing.send(de.paulherter.swiftly.rustcore.LibraryIntent.Load); return }
        val core = withContext(Dispatchers.IO) {
            kern.libraryVm(section, null, de.paulherter.swiftly.rustcore.ShelfSource(id, emptyList(), section, true))
        }
        if (core == null) { disrupted = items.isEmpty(); loads = false; return }
        val start = RememberedWords.sorting(sorting)
        // Another order than the core's own already loads; the same one is only asked to.
        core.send(if (core.status().sorting != start) de.paulherter.swiftly.rustcore.LibraryIntent.SetSorting(start)
                  else de.paulherter.swiftly.rustcore.LibraryIntent.Load)
        install(core, id)
    }

    /** The page is gone: nobody follows its grid any more (a library's state lives as long as the app and never calls this). */
    fun close() = scope.cancel()

    /** A tile of the last rows appeared: the core fetches the next page (it knows whether there is one and whether one is on its way). */
    fun loadMore(kern: RustKern) {
        val core = vm ?: return
        if (!stillMorePresent || fetching || loads) return
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.LoadMore)
    }

    /** Waits until the core's next page is in (or there is none), for a jump in the letter strip. */
    private suspend fun loadMoreAwait(core: de.paulherter.swiftly.rustcore.LibraryVm) {
        val before = items.size
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.LoadMore)
        repeat(100) {
            delay(100)
            if (items.size != before || !moreAvailable) return
        }
    }

    /**
     * Mirrors `LibraryModel.jumpTarget`: the index of the first title of a letter. The core says where it lies and sizes its next
     * page to reach it in one request (`LibraryVm.jumpTarget`); the page waits for the titles to arrive.
     */
    suspend fun jumpTarget(kern: RustKern, letter: String): Int? {
        val core = vm ?: return null
        withContext(Dispatchers.IO) { core.jumpTarget(letter) } ?: return null
        return alphabetJumpTarget(letter, letters, { items }, { stillMorePresent }, { fetching }) { loadMoreAwait(core) }
    }
}

/** Mirrors `LibraryView` in `Sources/Shared/MainView.swift` (narrow variant). */
@Composable
fun LibraryPage(app: SwiftlyApplication, art: String, title: String, filterSelection: List<String>, open: (Destination) -> Unit) {
    val state = remember(art) { app.libraries.getOrPut(art) { LibraryState(art, app.store) } }
    val section = rememberCoroutineScope()
    val reduce = de.paulherter.swiftly.shared.motionReduced()
    val grid = rememberLazyGridState()
    ToTopEffect(grid)
    // A new order starts at the top (iOS: `.toTop(order: identifier)`). The grid keys tiles by id and would otherwise
    // follow the old first title to wherever it lands in the new order. Not on the first load of the page, which may
    // restore a scroll position. `requestScrollToItem` also drops that key, so no frame shows the followed position.
    var firstOrder by remember { mutableStateOf(true) }
    LaunchedEffect(state) { state.adopt(app.rk) }
    // The page appeared: ONE load, the core's grid does it. An order, a direction or a filter that is picked reloads inside the core
    // (`LibraryVm`), so the page does not ask again for it, it only goes back to the top.
    LaunchedEffect(state.adopted) { if (state.adopted) state.load(app.rk) }
    LaunchedEffect(state.sorting, state.descending, state.filter, state.adopted) {
        if (!state.adopted) return@LaunchedEffect
        if (firstOrder) firstOrder = false else grid.requestScrollToItem(0)
    }
    // Mirrors `LibraryFilter.kept(in:)`: a filter the page no longer offers (the watchlist, switched off)
    // must not keep narrowing the list with no pill left to undo it.
    LaunchedEffect(filterSelection) { if (app.rk.filterStatus(state.filter) !in filterSelection) state.filterReset() }
    WatchStateChange(app) { state.load(app.rk) }
    AsksWhenServerSilent(app, state.silent && !state.listSelected) { state.load(app.rk, quiet = true) }
    AsksWhenServerSilent(app, state.moreSilent && !state.silent && !state.listSelected) { state.loadMore(app.rk) }
    // The reloads the core starts by itself (another device, the link back, a delete) happen inside its grid: the tiles patch in, the grid stays.
    // Only the cards of the collections are finished answers.
    LaunchedEffect(state) { followListsStale(app, { false }) { state.cardsRefresh(app.rk) } }
    val density = LocalDensity.current
    // The hairline under the header hangs on this.
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }

    LibraryHeader(app, state, title, filterSelection, open, { offset }) { headerDp ->
    // No ground of its own: the glow TabPage draws behind shows through, as on iOS (LookStore.swift glow as .background).
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // The strip where it means something (switched on, "By name", a grid of titles), and the right
        // margin making room for it so the gaps to the edge and to the posters match (`trailingLane`).
        // Phones and tablets alike, as on iPhone (the strip follows the "Alphabet in Listen" setting).
        val shownLetters = if (app.settings.alphabet && !state.listSelected
                               && state.total >= AlphabetRailMinimumTitles && state.letters.size > 1) state.letters else emptyList()
        val wide = LocalWide.current
        val margin = Theme.margin(wide)
        val lane = if (shownLetters.isEmpty()) margin else maxOf(margin, AlphabetRailWidth)
        // `Theme.columns(usableNow:wide:)`: three on every phone, as many as fit at 160 on a wide window.
        val posterCount = Theme.columns((maxWidth - margin - lane).value, wide)
        // Landscape collection tiles (the core sent `breit`): two thirds of the poster columns, never fewer than two.
        val landscapeCollections = state.listSelected && state.collectionList.any { it.wide != null }
        val count = if (landscapeCollections) maxOf(2, posterCount * 2 / 3) else posterCount
        // Load more once the third-to-last row appears (`ListRules.postLoadSection`).
        AsksAtTheEnd(grid, count, state) { state.loadMore(app.rk) }
        val collections = state.listSelected

        de.paulherter.swiftly.design.parts.SwiftlyRefreshable({ state.load(app.rk) }, headerDp) {
        LazyVerticalGrid(
            flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), columns = posterCells(count, wide && !landscapeCollections), state = grid,
            contentPadding = PaddingValues(start = margin, end = lane, top = headerDp + 8.dp, bottom = LocalTabRoom.current),
            horizontalArrangement = Arrangement.spacedBy(if (landscapeCollections) Theme.tileSpacing else posterGap(wide)),
            verticalArrangement = Arrangement.spacedBy(Theme.gridRow),
            modifier = Modifier.fillMaxSize().areaContent()
        ) {
            if (state.playlistsSelected) {
                // Playlists in the same grid with the same tile; under the name the number of entries in this scope.
                items(state.playlistList, key = { "liste" + it.rowKey }, contentType = { "liste" }) { s ->
                    PlaylistTileView(s) { open(playlistTarget(s.id, s.name, art)) }
                }
            } else if (collections) {
                // Collections in the same grid with the same tile. Under the name, instead of the year, shows
                                // how many movies or series it holds.
                items(state.collectionList, key = { "sammlung" + it.rowKey }, contentType = { "sammlung" }) { s ->
                    CollectionTileView(app, s, art, landscape = landscapeCollections) { open(collectionTarget(s.id, s.name, art)) }
                }
            } else {
                // Placeholder instead of a spinner: the grid already has its shape.
                if (state.items.isEmpty() && state.loads) items(count * 3, key = { "platzhalter$it" }, contentType = { "platzhalter" }) {
                    Box(Modifier.animateItem(fadeInSpec = null, placementSpec = null, fadeOutSpec = Motion.reveal())) { TilePlaceholder() }
                }
                items(state.items, key = { it.rowKey }, contentType = { "kachel" }) { GridTileView(it) { open(Destination(it.id, it.title, it.type)) } }
                // No spinner when loading more, a row of placeholders instead; a page that did not come asks for a tap.
                if (state.items.isNotEmpty() && state.stillMorePresent && state.loadMoreFailed) item(key = "nochmal", span = { GridItemSpan(maxLineSpan) }, contentType = "nochmal") {
                    Box(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.md.dp).heightIn(min = 44.dp).tapOn { state.loadMore(app.rk) },
                        contentAlignment = Alignment.Center) {
                        Text(translated("Erneut versuchen"), style = de.paulherter.swiftly.design.swiftlyText(SwiftlyTokens.TypeScale.labelButton), color = Theme.accent)
                    }
                } else if (state.items.isNotEmpty() && state.stillMorePresent) items(count, key = { "nachschub$it" }, contentType = { "platzhalter" }) { TilePlaceholder() }
            }
        }
        }

        if (shownLetters.isNotEmpty()) {
            // The letter of the topmost visible title lights up while the grid scrolls on its own.
            val current by remember(state) {
                derivedStateOf { state.letterAt(grid.firstVisibleItemIndex) }
            }
            AlphabetRail(shownLetters, current,
                         Modifier.align(Alignment.TopEnd).padding(end = (lane - AlphabetRailWidth) / 2,
                                                                  top = headerDp + 8.dp, bottom = LocalBarRoom.current), compactRow = 17.dp) { letter ->
                section.launch {
                    // A short glide to the first title of the letter (`ScrollJump`).
                    state.jumpTarget(app.rk, letter)?.let {
                        // The pills fade out over `valueRailsDistance` of travel but keep their place. A row landing at the top
                        // of the padding would leave that empty band under the title, with the row above showing in it.
                        // So the row goes up by that distance, to sit right under what is still visible. The first row stays.
                        val clear = if (it >= count) with(density) { Theme.valueRailsDistance.roundToPx() } else 0
                        grid.swiftlyGlideTo(it, clear, reduce)
                    }
                }
            }
        }

        if (collections) {
            // The list is already in memory: "Sammlungen" appears in the menu only if there are any.
        } else if (AccountSwitchTransition.waits) {
            // Neither error nor empty state while switching accounts (`LibraryView`, `change`).
        } else if (state.disrupted) {
            // The server wording verbatim as on every other platform: same text, same structure, same
                        // address. A second variant ("Kein Kontakt zum Server" / "...bist du im selben Netz?") was
                        // two answers to the same question.
                        //
                        // The icon is `CloudOff`, not Apple's `externaldrive.badge.xmark`: Android has no symbol
                        // for an external drive, and a hand-drawn one would be a custom vector for a side issue.
                        // Same meaning, the platform's icon.
            Box(Modifier.fillMaxSize().padding(bottom = Theme.stripHeight)) {
                PageDisruption(app, state.cause, retry = { section.launch { state.load(app.rk) } })
            }
        } else if (state.items.isEmpty() && !state.loads) {
            val all = state.filter == "alle"
            Box(Modifier.fillMaxSize().padding(bottom = if (wide) 0.dp else Theme.stripHeight)) {
                EmptyState(if (all) Glyph.Tray else Glyph.Filter,
                    translated(if (all) "Hier ist noch nichts" else "Nichts gefunden"),
                    if (all) translated("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf.")
                    else translated("Mit diesem Filter liegt gerade nichts in der Liste."),
                    quietButton = if (all) translated("Aktualisieren") to { section.launch { state.load(app.rk) } }
                                   else translated("Filter zurücksetzen") to { state.filterReset() })
            }
        }

    }
    }
}

/** Library header: title or title menu, header icons, pills, count. */
@Composable
private fun LibraryHeader(app: SwiftlyApplication, state: LibraryState, title: String,
                           filterSelection: List<String>, open: (Destination) -> Unit, offset: () -> Float,
                           content: @Composable (androidx.compose.ui.unit.Dp) -> Unit) {
    val section = rememberCoroutineScope()
    val wide = LocalWide.current
    TabPage(app, title, offset, open, glowImage = state.items.firstOrNull()?.poster,
            // Wide, the count stands up in the title row, not after the pills.
            trailing = { val n = if (state.listSelected) state.shown else state.total; if (wide && n > 0) CountMark(n) },
            titleSlot = {
                val large = de.paulherter.swiftly.design.swiftlyText(de.paulherter.swiftly.design.SwiftlyTokens.TypeScale.titleTab, fixed = true)
                // A menu only when there is more than one thing to choose (`SectionOffering.isMenu`): with one
                                // movie and one series library and no collections it looks exactly as before. No server
                                // name under the title.
                if (state.isMenu) {
                    Row(Modifier.tapOn {
                            // The same sheet as for sorting, with the page title as header; the "Bibliotheken" heading
                                                        // separates the libraries from "Alle" and "Sammlungen".
                            app.sheet.value = SheetRequest(title, state.offering.map { Choice(it.value, state.label(it.value)) },
                                                          state.choice, categories = state.categories) { new ->
                                if (new != state.choice) {
                                    state.select(new)
                                    section.launch { state.load(app.rk) }
                                }
                            }
                        },
                        horizontalArrangement = Arrangement.spacedBy(de.paulherter.swiftly.design.SwiftlyTokens.Spacing.xs.dp)) {
                        // "Alle" reads just "Filme". The title says where you are; "Alle Filme" appears only in the
                                                // menu.
                        de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle(if (state.choice == "alle") title else state.label(state.choice),
                            modifier = Modifier.weight(1f, fill = false).alignByBaseline())
                        // iOS sets the chevron on the title's first baseline; its ink then stands 5 above it (measured on the iPad).
                        val chevronRise = with(androidx.compose.ui.platform.LocalDensity.current) { 5.dp.roundToPx() }
                        Symbol(Glyph.AngleDown, 15.dp, Modifier.alignBy { it.measuredHeight / 2 + chevronRise },
                               color = Theme.font, strength = Strength.Semibold)
                    }
                } else {
                    Text(title, style = large, color = Theme.font)
                }
                }, below = {
        ValueRail(offset) {
            if (state.listSelected) {
                // For "Sammlungen" only the count (`ShelfControls.onlyCount`): the list needs neither filtering
                                // nor sorting. The row keeps the height of a pill, otherwise it jumps up on switching.
                Box(Modifier.heightIn(min = Theme.pillsHeight))
                Spacer(Modifier.weight(1f))
                if (!wide) CountMark(state.shown)
            } else ShelfPills(app, state, filterSelection)
        }
    }, content = content)
}

/** Filter, order and count of a grid page, with their two sheets: the library and the collection page (iOS `ShelfControls`, `shelfSheets`). */
@Composable
internal fun RowScope.ShelfPills(app: SwiftlyApplication, state: LibraryState, filterSelection: List<String>) {
    val section = rememberCoroutineScope()
    if (state.items.isEmpty() && (state.disrupted || (!state.loads && state.filter == "alle"))) {
        // Nothing to filter or sort: the server did not answer, or the library is empty (a filter that empties the list keeps
        // its pills). The row keeps a pill's height (iOS `ShelfControls.rowContent`).
        Box(Modifier.heightIn(min = Theme.pillsHeight))
    } else {
        ValuePill(Glyph.Filter, state.pill(app.rk)) {
            section.launch {
                var shown: SheetRequest? = null
                state.sheetOpened(filterSelection) { rows ->
                    // The second call (years and languages arrived) only replaces the sheet it showed before.
                    if (shown == null || app.sheet.value === shown) {
                        shown = rows.request { state.sheetPick(rows, it) }
                        app.sheet.value = shown
                    }
                }
            }
        }
        ValuePill(Glyph.Sort, Choices.text(Choices.sortings, state.sorting)) {
            // The direction sits in the same sheet under its own heading (iOS `SortEntry`, B17): the orders, then
            // "Aufsteigend" and "Absteigend" under "Reihenfolge"; the core stores a turned direction next to the order.
            app.sheet.value = SheetRequest(translated("Sortieren"), Choices.sortings + Choices.directions, null,
                categories = mapOf(Choices.directions.first().value to translated("Reihenfolge")),
                ticked = setOf(state.sorting, if (state.descending) "absteigend" else "aufsteigend")) {
                if (it == "aufsteigend" || it == "absteigend") state.directionSet(it == "absteigend") else state.sortingSet(it)
            }
        }
        // Only once known: a zero that is not yet real would be wrong. Right after the chips (iOS decision E:35).
        if (state.total > 0 && !LocalWide.current) CountMark(state.total)
    }
    Spacer(Modifier.weight(1f))
}

/** `SwiftlyTile` (`PosterTile` in `BrowseViews.swift`): fills the column, 2:3, one line each for the title and the detail. */
@Composable
fun GridTileView(k: GridTile, modifier: Modifier = Modifier, row: String = "grid",
                 /** A hit of the search: its line may take two lines, and a title without a picture stands as words on a colour plate. */
                 searchHit: Boolean = false, perform: () -> Unit) {
    // The hold menu's line under the preview: "2015 · 2 Min." (iOS `TitlePreviewPane.row` = `Item.secondaryLine`, TileMenu.swift:363).
    val menuRow = k.menuRow ?: androidx.compose.runtime.remember(k.id, k.year, k.runTimeTicks) {
        if (k.type == "Episode" || (k.year == null && k.runTimeTicks == null)) null
        else KernRules.tileMenuRow(k.year?.toLong(), k.runTimeTicks).ifEmpty { null }
    }
    // The page zooms out of this tile (`zoomRow`/`zoomId` = `swiftlyZoomSource`); the tap notes which tile it was.
    val pick = de.paulherter.swiftly.design.parts.swiftlyZoomPick()
    // A tile is ONE element for TalkBack: image, title and badge separately would be three tap targets for the same thing.
    val share = k.progress?.takeIf { it > 0.0 && it < 1.0 }
    val marksWording = when (k.mark) {
        "offen" -> translated("%lld offen", k.markCount)
        "staffeln" -> if (k.markCount == 1) translated("1 Staffel") else translated("%lld Staffeln", k.markCount)
        "gesehen" -> translated("Gesehen")
        else -> null
    }
    val description = listOfNotNull(
        k.title, k.subline,
        share?.let { translated("%lld Prozent gesehen", (it * 100).toInt()) } ?: marksWording
    ).joinToString(", ")
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = de.paulherter.swiftly.design.parts.SwiftlyTileMode.Poster,
        size = if (LocalWide.current) de.paulherter.swiftly.design.parts.SwiftlyTileSize.Pad else de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        title = k.title, modifier = modifier.reveal(), subtitle = k.subline, fills = true,
        progress = k.progress?.takeIf { it > 0 }?.toFloat(), badge = tileBadge(k.mark, k.markCount),
        look = rememberTileLook(), subtitleLines = if (searchHit) 2 else 1, accessibilityLabel = description,
        onClick = { pick?.note(row, k.id); perform() },
        menu = tilePressMenu(TileMenuRequest(k.id, k.title, k.type, k.poster, false, menuRow ?: k.subline,
            resumeSeconds = k.positionSeconds, runtimeSeconds = k.runtimeSeconds, watchKnown = true, watched = k.mark == "gesehen")),
        zoomRow = row, zoomId = k.id,
    ) { TileCover(k.poster, Glyph.Film, plate = if (searchHit) k.title else null) }
}
