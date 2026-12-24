package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.EaseOut
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlySearchField
import de.paulherter.swiftly.design.parts.SwiftlySearchFieldMode
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext
import org.json.JSONArray
import kotlinx.coroutines.launch
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.SearchGroupKind
import de.paulherter.swiftly.rustcore.SeerrDiscoverRails
import de.paulherter.swiftly.rustcore.SeerrSearchInfo
import de.paulherter.swiftly.rustcore.SeerrTileCard

/**
 * **Search state lives in the app**, not in the page: leaving the section and coming back
 * finds term, results and search state as left (iOS, `active`).
 */
class SearchState {
    var term by mutableStateOf("")
    var hit by mutableStateOf<List<GridTile>>(emptyList())
    /** What Seerr knows and the own server does not, only once the own server has answered (the core's search block). */
    var seerrInfo by mutableStateOf<SeerrSearchInfo?>(null)
    /** The titles of that block the own server does not have (movies and series); the library results carry the rest. */
    val seerr: List<SeerrTileCard>
        get() = seerrInfo?.takeIf { it.load == ListLoad.CONTENT }?.groups?.filter { it.kind == SearchGroupKind.MOVIES || it.kind == SearchGroupKind.SERIES }
            ?.flatMap { it.tiles }?.filter { !it.onServer }.orEmpty()
    /** Collections of the Seerr search that the own library has (iOS `ownCollections`); they open the library's page. */
    var ownCollections by mutableStateOf<List<GridTile>>(emptyList())
    /** People of the Seerr search that the own library has (iOS `ownPeople`); they open the person's page. The tile's picture is Seerr's portrait. */
    var ownPeople by mutableStateOf<List<GridTile>>(emptyList())
    /** Their heading: the core's group title for the people (iOS `seerrGroupTitle(.people)`). */
    val peopleTitle: String?
        get() = seerrInfo?.groups?.firstOrNull { it.kind == SearchGroupKind.PEOPLE }?.title
    /** Their heading: the core's group title (iOS `seerrGroupTitle(.collections)`). */
    val collectionsTitle: String?
        get() = seerrInfo?.groups?.firstOrNull { it.kind == SearchGroupKind.COLLECTIONS }?.title
    /** The empty page's rails (trending, popular, upcoming). */
    var discover by mutableStateOf<SeerrDiscoverRails?>(null)
    /** The library's own tile of a rail's title on the TV, by its card. Kept with the rails: a page that comes back draws the same tile at once, and the focus on it stays. */
    internal val railOwn = androidx.compose.runtime.mutableStateMapOf<String, GridTile>()
    var hunts by mutableStateOf(false)
    /**
     * **The server did not answer.** The error was swallowed and the empty result list then said
     * "No results for …", so search lied on every network error. Mirrors `SearchView`, which sets
     * the `Leerzustand` with the server formula for this.
     */
    var disrupted by mutableStateOf(false)
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null)
    /** In search state; goes back only with the cross next to the field, not with the keyboard. */
    var searchMode by mutableStateOf(false)
    /** A second tap on the tab opens the keyboard (`tabStillTimes`). */
    var anotherTime by mutableIntStateOf(0)
    internal var searched = ""
    /** The TV search keyboard's last key and the results' last tile, so focus returns there (`lastKey`/`lastHit` on tvOS). */
    internal var lastKey = "A"
    internal var lastHit: String? = null

    /** Term, results and failure belong to the account that was switched (`SearchView`, `onChange(of: accountSwitch)`). */
    fun forget() {
        term = ""; hit = emptyList(); seerrInfo = null; ownCollections = emptyList(); ownPeople = emptyList()
        hunts = false; disrupted = false; searchMode = false; searched = ""
        lastHit = null; railOwn.clear()
    }

    companion object {
        /** **History belongs to the account, not the device.** The active account takes over the old shared entry on first use. */
        fun historyKey(app: SwiftlyApplication): String =
            KernRules.searchHistoryKeyAccount(app.store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty())

        fun historyRead(app: SwiftlyApplication): String {
            val key = historyKey(app)
            if (key != KernRules.searchHistoryKey() && app.store.rememberValue(key) == null) {
                app.store.remember(key, app.store.rememberValue(KernRules.searchHistoryKey()).orEmpty())
            }
            return app.store.rememberValue(key).orEmpty()
        }

        fun historyWrite(app: SwiftlyApplication, raw: String) = app.store.remember(historyKey(app), raw)
    }

    /**
     * Search like `SearchView.searching`; phone and TV both call this. `pause` is the wait before the request
     * goes out (phone 300 ms; the TV debounces on its own and passes 0).
     */
    suspend fun searching(app: SwiftlyApplication, clean: String, pause: Long = 300) {
            if (!KernRules.searchTermFits(clean)) { hit = emptyList(); seerrInfo = null; ownCollections = emptyList(); ownPeople = emptyList(); disrupted = false; hunts = false; searched = clean; return }
            hunts = true
            disrupted = false
            if (pause > 0) delay(pause)
            try {
                val json = withContext(Dispatchers.IO) { app.rk.search(clean).await() }
                hit = JSONArray(json).let { a -> (0 until a.length()).map { gridTileRead(a.getJSONObject(it)) } }
                searched = clean
                // **Side by side, not one after the other** for the user: the own results are already there.
                // **Seerr is a bonus:** if it fails, the own results stay; before, a Seerr error threw them
                // away too and showed the whole failure state.
                seerrInfo = if (!app.seerrConnected.value) null else try {
                    withContext(Dispatchers.IO) { app.seerr.ready().lists().search(clean) }
                } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
                // Collections open the library's own page; without one they have nowhere to go (iOS `SeerrBridge.search` → `resolve`).
                val library = AndroidSeerrLibrary(app)
                ownCollections = seerrInfo?.groups?.filter { it.kind == SearchGroupKind.COLLECTIONS }?.flatMap { it.tiles }?.take(24)
                    ?.mapNotNull { library.ownCollection(it.tmdb, it.title) }?.distinctBy { it.id }.orEmpty()
                ownPeople = seerrInfo?.groups?.filter { it.kind == SearchGroupKind.PEOPLE }?.flatMap { it.tiles }?.take(24)
                    ?.mapNotNull { card -> library.ownPerson(card.tmdb, card.title)?.let { t -> t.copy(poster = tmdbImage(card.poster, 185) ?: t.poster) } }
                    ?.distinctBy { it.id }.orEmpty()
            } catch (e: CancellationException) { throw e } catch (e: Exception) {
                cause = failureWord(e)
                disrupted = true
                hit = emptyList()
                seerrInfo = null
                ownCollections = emptyList()
                ownPeople = emptyList()
            }
            hunts = false
    }
}

/** Stands [by] higher and takes that much less room: over the gap the row above has left under itself. */
private fun Modifier.tuckedUp(by: androidx.compose.ui.unit.Dp): Modifier = layout { m, c ->
    val placed = m.measure(c)
    val cut = by.roundToPx()
    layout(placed.width, (placed.height - cut).coerceAtLeast(0)) { placed.place(0, -cut) }
}

/** The Seerr rails of the empty Search page and of the Requests area: the last visit's at once, then the live read; [again] re-reads. */
@Composable
fun SeerrDiscoverLoad(app: SwiftlyApplication, st: SearchState, again: Int) {
    val seerrOn = app.seerrConnected.value
    LaunchedEffect(seerrOn, again) {
        // The rails of the last visit are there at once (the core's stash, no call); the live read below replaces them.
        if (seerrOn && st.discover == null) {
            val stale = try { withContext(Dispatchers.IO) { app.seerr.lists().restoreDiscover() } }
                        catch (e: CancellationException) { throw e } catch (_: Exception) { null }
            if (stale != null && st.discover == null) st.discover = stale
        }
        val live = if (!seerrOn) null else try { withContext(Dispatchers.IO) { app.seerr.ready().lists().loadDiscover() } }
                   catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        // A failed live read keeps the stored rails on screen (as on Apple); without Seerr nothing is drawn.
        if (live != null || !seerrOn) st.discover = live
    }
}

/**
 * Mirrors `SearchView`, narrow variant.
 * - **The tab does not open the keyboard.** Otherwise the page's own content (history, hint)
 *   would never be seen; only a second tap on the tab brings it up.
 * - **Search state is not the keyboard:** whoever closes it after typing wants to read the
 *   results; if the page then jumped back, everything would slip away under the thumb.
 * - A term is remembered on submit, not on every keystroke.
 * - Minimum length, history and result line live in the package.
 */
@Composable
fun SuchPage(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val st = app.search
    var historyRaw by remember { mutableStateOf(SearchState.historyRead(app)) }
    val history = remember(historyRaw) {
        JSONArray(KernRules.searchHistoryList(historyRaw)).let { a -> (0 until a.length()).map { a.getString(it) } }
    }
    fun remember() {
        historyRaw = KernRules.searchHistoryRemember(st.term, historyRaw)
        SearchState.historyWrite(app, historyRaw)
    }

    // Delayed, so not every keystroke fires a request.
    // `redo` is the button in the failure hint: same term, new attempt; comparing with
    // `gesucht` alone would drop it.
    var redo by remember { mutableIntStateOf(0) }
    LaunchedEffect(st.term, redo) {
        val clean = st.term.trim()
        if (clean == st.searched && !st.disrupted) return@LaunchedEffect
        st.searching(app, clean)
    }

    val run = rememberCoroutineScope()
    // The empty page's Seerr rails; without Seerr nothing is loaded and nothing drawn.
    val seerrOn = app.seerrConnected.value
    SeerrDiscoverLoad(app, st, redo)

    // Ticks and bars of the results: search again after a watch-state change; the results stay until the new ones arrive.
    WatchStateChange(app) {
        val clean = st.term.trim()
        if (KernRules.searchTermFits(clean)) st.searching(app, clean)
    }

    val grid = rememberLazyGridState()
    ToTopEffect(grid)
    val density = androidx.compose.ui.platform.LocalDensity.current
    // The scroll distance the header fades with (the frame's `offset`).
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }
    // The field's focus is the page's (`inField` on iOS): the field reports it, the page sets it (second tap, scrolling, a history word).
    // Wide: a term carried over from another page's top row goes on being typed here, so the field has the focus from the first frame.
    val carriesOn = LocalWide.current && st.term.isNotEmpty()
    var inField by remember { mutableStateOf(carriesOn) }
    LaunchedEffect(inField) { if (inField) st.searchMode = true }
    // Scrolling closes the keyboard, the counterpart to tapping empty space on iOS.
    LaunchedEffect(grid) { snapshotFlow { grid.isScrollInProgress }.collect { if (it) inField = false } }
    // The second tap on the tab closes an open search, else it opens the field (iOS `onChange(of: anotherTime)`); only new taps count.
    var watched by rememberSaveable { mutableIntStateOf(st.anotherTime) }
    LaunchedEffect(st.anotherTime) {
        if (st.anotherTime != watched) {
            watched = st.anotherTime
            if (st.searchMode) { st.term = ""; inField = false; st.searchMode = false } else inField = true
        }
    }

        // Live TV in the Search tab: the shared store searches the same text; a tap tunes and opens the live player.
        val context = androidx.compose.ui.platform.LocalContext.current
        var liveStore by remember { mutableStateOf<LiveStore?>(null) }
        LaunchedEffect(app.accountId()) { liveStore = withContext(Dispatchers.Default) { LiveStore.shared(app) }?.also { it.startObserving(); it.openChannels() } }
        ChannelListInSight(liveStore, "search")
        LaunchedEffect(st.term, liveStore) { liveStore?.search(st.term.trim().takeIf { KernRules.searchTermFits(it) }.orEmpty()) }
        androidx.compose.runtime.DisposableEffect(liveStore) { onDispose { liveStore?.search("") } }
        val liveTune: (String) -> Unit = { id -> liveStore?.select(id); openPlayerInLiveMode(context) }

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
    val wide = LocalWide.current
    val margin = Theme.margin(wide)
    // Wide: the field stands in the top row (a live field there) and the page has no title line of its own.
    val live = if (wide) PadSearch(st.term, { st.term = it }, inField, { inField = it }, ::remember) else null
    LaunchedEffect(wide) { if (wide && st.term.isNotEmpty()) inField = true }
    TabPage(app, translated("Suche"), { offset }, open, glowImage = searchGlow(st.hit) ?: StartGlow.image,
            titleless = wide, search = live) { headerDp ->
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val count = Theme.columns((maxWidth - margin * 2).value, wide)
            val clean = st.term.trim()
            // One grid on every width (iOS `SearchView`): the column count comes from the width and the columns stretch, so a heading row spans the grid.
            val rowWide = Modifier
            // Scroll clearance under the content: bar, gap, field, gap, so the last row is never behind the capsule
            // nor in the bar's veil
            // (iOS `floatingClearance`; `LocalBarRoom` is the bar's strip, the navigation inset and 12).
            val clearance = maxOf(LocalBarRoom.current - 12.dp + SwiftlyTokens.Size.searchField.dp + (2 * SwiftlyTokens.Spacing.floatGap).dp, LocalTabRoom.current)
            LazyVerticalGrid(androidx.compose.foundation.lazy.grid.GridCells.Fixed(count), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = grid,
                contentPadding = PaddingValues(start = margin, end = margin, top = headerDp, bottom = if (wide) LocalTabRoom.current else clearance),
                horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing),
                modifier = Modifier.fillMaxSize().areaContent().pointerInput(Unit) {
                    // A touch on the results closes the keyboard (iOS: a tap on the grid sets `inField = false`), so a hit opens its page with the keyboard
                    // already away and Back finds the field unfocused. Initial pass: the tile still gets the tap.
                    awaitEachGesture { awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial); inField = false }
                }) {
                // Live TV: channels and what airs now that match, under the library's results (iOS `SearchView.channels`).
                val liveNow = liveStore?.takeIf { KernRules.searchTermFits(clean) && it.tabs.contains(de.paulherter.swiftly.rustcore.AppTab.LIVE_TV) }
                val liveShows = liveNow != null && (liveNow.searchRows.isNotEmpty() || liveNow.hits.airing.isNotEmpty())
                when {
                    // iOS `SearchView`: connected to Seerr (and it answers) the page is its rails only, never "Zuletzt gesucht" and no hint beside
                    // them; the hint stands only while the rails are not there yet or Seerr has none. Without Seerr: the hint, or the history.
                    // Below two letters nothing is asked, so nothing can be missing: the page stays what it was (F-407).
                    !KernRules.searchTermFits(clean) -> {
                        val discover = st.discover
                        val seerrReachable = seerrOn && discover?.load != ListLoad.OFFLINE && discover?.load != ListLoad.FAILED
                        if (seerrReachable) {
                            if (discover?.load == ListLoad.CONTENT) // The grid already pads by the margin and the rails pad again: they run to the edge as on iOS.
                            whole("entdecken") { Box(Modifier.bleed(margin)) { SeerrDiscoverBlock(app, discover, open) } }
                            else if (discover != null && discover.load != ListLoad.LOADING && discover.load != ListLoad.IDLE) whole("hinweis") { EmptyHint() }
                            else whole("laedt") {
                                Box(Modifier.fillMaxWidth().padding(top = 96.dp), contentAlignment = Alignment.Center) { de.paulherter.swiftly.design.parts.SwiftlySpinner() }
                            }
                        } else if (history.isEmpty()) {
                            whole("hinweis") { EmptyHint() }
                        } else {
                            whole("verlauf") {
                                History(history, erase = { historyRaw = ""; SearchState.historyWrite(app, "") }) { word ->
                                    // Fills the field and searches; the keyboard stays closed.
                                    st.term = word
                                    inField = false
                                }
                            }
                        }
                    }
                    // **No ring:** if results are already there, they stay until new ones arrive.
                    // The same while the channels still load: they are not "Nichts gefunden" yet.
                    (st.hunts || (liveNow?.hits?.waiting == true && !st.disrupted)) && st.hit.isEmpty() && st.seerr.isEmpty() && !liveShows -> {
                        whole("abstand") { Spacer(Modifier.height(12.dp)) }
                        items(count * 2, key = { "platzhalter$it" }) { Box(Modifier.padding(bottom = Theme.gridRow)) { TilePlaceholder() } }
                    }
                    // **Failed is not empty.** Before, a network error also showed "No results for …", a
                    // statement about the catalog nobody had checked.
                    st.disrupted && st.hit.isEmpty() && st.seerr.isEmpty() && !liveShows && !AccountSwitchTransition.waits -> whole("gestoert") {
                        // The full server formula, as on every other page; 24 above.
                        Box(Modifier.fillMaxWidth().padding(top = 24.dp).height(360.dp)) {
                            PageDisruption(app, st.cause, retry = { redo++ })
                        }
                    }
                    // Both empty, not only the library: an empty state, history below.
                    st.hit.isEmpty() && st.ownPeople.isEmpty() && st.ownCollections.isEmpty() && st.seerr.isEmpty() && !liveShows -> {
                        whole("keine") {
                            Box(Modifier.fillMaxWidth().padding(top = 24.dp).height(300.dp)) {
                                // iOS `SwiftlyStatusPage(title: "Nichts gefunden", text: seerr.nothingLine, quiet: "Suche leeren")`.
                                EmptyState(Glyph.Magnifier, translated("Nichts gefunden"),
                                    st.seerrInfo?.takeIf { it.load == ListLoad.EMPTY }?.nothingLine.orEmpty(),
                                    quietButton = translated("Suche leeren") to { st.term = "" })
                            }
                        }
                        if (st.seerrInfo?.load == ListLoad.OFFLINE) whole("seerr-aus-leer") { SeerrOfflineBox { st.searched = ""; redo++ } }
                        if (history.isNotEmpty()) whole("verlauf-leer") {
                            History(history, erase = { historyRaw = ""; SearchState.historyWrite(app, "") }) { word ->
                                st.term = word
                                inField = false
                            }
                        }
                    }
                    // **Grouped by kind, as in Plex.** Episodes are not even requested from the server.
                    else -> {
                    // Without Seerr no heading; it would announce a block that never follows.
                    // The heading counts the own hits and the collections the library has (iOS `ownHeading`).
                    val own = st.hit + st.ownPeople + st.ownCollections
                    if (own.isNotEmpty() && (st.seerr.isNotEmpty() || st.seerrInfo?.load == ListLoad.OFFLINE || app.seerrConnected.value)) whole("block-server") { BlockTitle(translated("Auf deinem Server"), own.size, rowWide) }
                    listOf(
                        "Serien" to { k: GridTile -> k.type == "Series" },
                        "Filme" to { k: GridTile -> k.type == "Movie" },
                        "Folgen" to { k: GridTile -> k.type == "Episode" },
                        "Weiteres" to { k: GridTile -> k.type !in setOf("Series", "Movie", "Episode") },
                    ).filter { (_, fits) -> st.hit.any(fits) }.forEachIndexed { spot, (title, fits) ->
                        val group = st.hit.filter(fits)
                        // The first group has no grid above it, with or without the block heading: iOS `group` puts `cardGap - 10`
                        // above every group title, also right under "Auf deinem Server" (SearchView.swift:513).
                        val firstGroup = spot == 0
                        if (group.isNotEmpty()) {
                            whole("titel-$title") {
                                // List row, not `Theme.group`: tiles follow below, and an all-caps row would be a third style.
                                // 14 above: for all but the first group 10 are already below the grid above
                                // (20 row spacing instead of 10 grid end).
                                Text(translated(title), style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize),
                                     color = Theme.font, modifier = Modifier.padding(top = if (firstGroup) Theme.cardGap - 10.dp else 0.dp, bottom = 12.dp))
                            }
                            // Every result leads to its page; nothing plays directly from search.
                            items(group, key = { it.rowKey }) { k ->
                                // 20 as in Library, Watchlist and Genre; narrow search was the only one at 16.
                                GridTileView(k.copy(subline = groupedHit(k)), Modifier.padding(bottom = Theme.gridRow), row = title, searchHit = true) { open(Destination(k.id, k.title, k.type)) }
                            }
                        }
                    }
                    // The people of the Seerr search the library has: round portraits, as in the cast (iOS `people(usableNow:)`).
                    if (st.ownPeople.isNotEmpty()) {
                        whole("titel-personen") {
                            Text(st.peopleTitle ?: translated("Personen"), style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize),
                                 color = Theme.font, modifier = Modifier.padding(top = if (st.hit.isEmpty()) Theme.cardGap - 10.dp else 0.dp, bottom = 12.dp))
                        }
                        whole("personen") {
                            @OptIn(ExperimentalLayoutApi::class)
                            FlowRow(Modifier.fillMaxWidth().padding(bottom = Theme.gridRow),
                                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.rowPadV.dp),
                                verticalArrangement = Arrangement.spacedBy(Theme.gridRow)) {
                                st.ownPeople.forEach { k ->
                                    CastTile(WithAct(k.id, k.title, null, k.poster)) { open(Destination(k.id, k.title, "Person")) }
                                }
                            }
                        }
                    }
                    // The collections of the Seerr search the library has, after the own groups (iOS `group(seerrGroupTitle(.collections))`).
                    if (st.ownCollections.isNotEmpty()) {
                        whole("titel-sammlungen") {
                            Text(st.collectionsTitle ?: translated("Sammlungen"), style = Theme.listTitle.copy(fontSize = Theme.rowTitleSize),
                                 color = Theme.font, modifier = Modifier.padding(top = if (st.hit.isEmpty()) Theme.cardGap - 10.dp else 0.dp, bottom = 12.dp))
                        }
                        val collections = st.ownCollections
                        val keys = uniqueRowKeys(collections.map { "sammlung-" + it.id })
                        items(collections.size, key = { keys[it] }) { n ->
                            val k = collections[n]
                            GridTileView(k, Modifier.padding(bottom = Theme.gridRow), row = "collections", searchHit = true) { open(Destination(k.id, k.title, k.type)) }
                        }
                    }
                    if (liveShows && liveNow != null) liveSearchBlock(liveNow, liveTune)
                    // The grid above ends 10 under its last tiles for a new block (iOS `railTitle`), not a whole row gap: 34 to the heading.
                    val tucked = if (own.isNotEmpty() && !liveShows) Modifier.tuckedUp(Theme.gridRow - SwiftlyTokens.Spacing.railTitle.dp) else Modifier
                    if (st.seerr.isNotEmpty()) {
                        whole("block-seerr") { BlockTitle(st.seerrInfo?.blockTitle ?: translated("Noch nicht auf deinem Server"), st.seerr.size, tucked.padding(top = 8.dp)) }
                        items(st.seerr.eachOnce(), key = { "seerr-" + it.key }) { t ->
                            SeerrCardTile(t, Modifier.padding(bottom = Theme.gridRow), zoomRow = "seerr") { run.launch { openSeerrCard(app, t, open) } }
                        }
                    } else if (st.seerrInfo?.load == ListLoad.OFFLINE) {
                        whole("block-seerr-aus") {
                            Column(tucked.padding(top = 8.dp)) { BlockTitle(translated("Noch nicht auf deinem Server"), 0, rowWide); SeerrOfflineBox { st.searched = ""; redo++ } }
                        }
                    }
                    }
                }
            }
        }
    }
    // **The floating field** (iOS `SwiftlySearchField(.floating)`): a glass capsule `float-gap` over the bar, riding on the keyboard.
    val navigation = androidx.compose.foundation.layout.WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val keyboard = with(density) { androidx.compose.foundation.layout.WindowInsets.ime.getBottom(this).toDp() }
    val rest = de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight + navigation + SwiftlyTokens.Spacing.floatGap.dp
    // The capsule stands in the tab bar's veil: its glass takes the veil's tone at its height (on iOS it blurs the already faded
    // content; here bright posters shone through it, round 6 cell 9). The veil's bottom edge: the screen's bottom plus its drop.
    val screenBottom = androidx.compose.ui.platform.LocalWindowInfo.current.containerSize.height.toFloat()
    val drop = with(density) { SwiftlyTokens.Size.blurBarBottomDrop.dp.toPx() }
    val veil = remember(screenBottom, drop) {
        de.paulherter.swiftly.design.parts.SwiftlyGlassVeil({ 1f }, { screenBottom + drop }, edge = de.paulherter.swiftly.design.parts.SwiftlyEdge.Bottom)
    }
    if (!wide) FloatingAboveBar {
    androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyGlassVeil provides veil) {
    SwiftlySearchField(st.term, { st.term = it }, translated("Filme, Serien und Folgen"), translated("Eingabe löschen"),
        icon = { Symbol(Glyph.Magnifier, 17.dp, color = LocalContentColor.current) },
        clearIcon = { Symbol(Glyph.CrossCircleFilled, 17.dp, color = LocalContentColor.current) },
        modifier = Modifier.align(Alignment.BottomCenter).padding(horizontal = Theme.edgeSpacing)
            .padding(bottom = maxOf(rest, keyboard + SwiftlyTokens.Spacing.sm.dp)),
        mode = SwiftlySearchFieldMode.Floating, focused = inField, onFocusedChange = { inField = it }, onSubmit = ::remember)
    }
    }
    }
}

private fun LazyGridScope.whole(key: String, content: @Composable () -> Unit) =
    item(key = key, span = { GridItemSpan(maxLineSpan) }) { content() }

@Composable
private fun EmptyHint() {
    Column(Modifier.fillMaxWidth().padding(top = (SwiftlyTokens.Spacing.xl * 3).dp), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        Symbol(Glyph.Magnifier, 44.dp, color = Theme.font)
        Text(translated("Filme, Serien und Folgen durchsuchen"), style = Theme.body.copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center), color = Theme.fontQuiet)
    }
}

/** "Recent searches": a tap searches again; "Delete" clears the whole history. */
@Composable
private fun History(words: List<String>, erase: () -> Unit, select: (String) -> Unit) {
    Column {
        // The word keeps its size, its touch area is 44 (iOS `RecentSearchesHeader`).
        Row(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.recentSearchesTop.dp).heightIn(min = SwiftlyTokens.Size.controlHeight.dp)) {
            // Heading: 20 semibold in normal case. A search heading has no other role than a settings heading.
            Text(translated("Zuletzt gesucht"),
                 style = Theme.rail,
                 color = Theme.font, modifier = Modifier.weight(1f).alignByBaseline())
            Box(Modifier.alignByBaseline().tapOn(erase).heightIn(min = SwiftlyTokens.Size.controlHeight.dp), contentAlignment = Alignment.Center) {
                Text(translated("Löschen"), style = Theme.tile, color = Theme.fontVeryQuiet)
            }
        }
        words.forEachIndexed { i, word ->
            if (i > 0) Box(Modifier.padding(start = 34.dp).fillMaxWidth().height(1.dp).background(Theme.line))
            Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).pressRow { select(word) },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { Symbol(Glyph.History, 15.dp, color = Theme.font) }
                Text(word, style = Theme.listTitle, color = Theme.font,
                     maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/**
 * The hit line under a tile whose group already names the kind (iOS `Item.groupedHitInfo`): the year and the seasons. The core's line
 * (`hit_info`) starts with the kind and, for a film, ends with the runtime; an episode keeps the whole line.
 */
private fun groupedHit(k: GridTile): String? {
    val line = k.subline ?: return null
    if (k.type == "Episode") return line
    val parts = line.split(" · ").drop(1)
    val kept = if (k.type == "Movie" && parts.isNotEmpty() && !(parts.last().length == 4 && parts.last().all(Char::isDigit))) parts.dropLast(1) else parts
    return kept.joinToString(" · ").ifEmpty { null }
}

/** The page glow follows the first result as the page lists them: series, films, episodes, the rest (iOS `hit.first`, the core's order). */
private fun searchGlow(hit: List<GridTile>): String? =
    listOf("Series", "Movie", "Episode").firstNotNullOfOrNull { t -> hit.firstOrNull { it.type == t } }?.poster ?: hit.firstOrNull()?.poster
