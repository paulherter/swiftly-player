package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.SeerrTileCard
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.partText
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.design.parts.swiftlyGlideTo
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

// MARK: Collections; mirrors `Sources/Shared/CollectionDetailPage.swift`

/** A collection in a section (`ItemCollection` in the package); `poster` is missing without its own image. */
data class CollectionTile(val id: String, val name: String, val poster: String?, val count: Int, val rowKey: String = id,
                          /** The landscape picture (`breit`), only with "Sammlungen im Querformat" on and a picture on the server. */
                          val wide: String? = null)

/** Reads an entry from `Kern.collections`. */
fun collectionTileRead(o: JSONObject) =
    CollectionTile(o.getString("id"), o.getString("name"), o.fieldText("plakat"), o.optInt("anzahl"), o.optString("row_key").ifEmpty { o.getString("id") }, o.fieldText("breit"))

/**
 * The route to the collection page, `CollectionRoute`: the collection and its section (`movies`,
 * `tvshows`), in `role`. Without a section (from search or watchlist): everything in it.
 */
fun collectionTarget(id: String, name: String, art: String?) = Destination(id, name, "BoxSet", role = art)

/**
 * "3 movies" or "3 series" under a collection tile; `countText` in `LibraryView`. The rule
 * lives in the package, not here (``ItemCollection.anzahltext(art:count:)``).
 */
fun collectionCount(art: String?, n: Int): String = KernRules.collectionCountText(art.orEmpty(), n.toLong())

/**
 * The posters of each collection's first titles, fetched once, then from memory: the grid
 * recomposes a tile while scrolling, and the same request each time would be wasteful.
 */
private object MosaicCache {
    val posters = mutableMapOf<String, List<String?>>()
}

/**
 * Fallback poster for a collection without its own image (`Sammlungsmosaik`): a mosaic of the
 * posters of its first titles, in the same 2:3 format and with the same corners as any other poster.
 *
 * One layout per count. One title fills the field, two sit side by side, from three it becomes a
 * 2x2 mosaic. No gap on phone and tablet (iOS `CollectionMosaic.row`); on TV half of tvOS' 4, so 2.
 *
 * `zeichen`: the film icon in the empty field, like `Picture` on iPhone; on TV it stays a plain
 * surface (`Picture` on tvOS).
 */
@Composable
fun CollectionMosaic(app: SwiftlyApplication, id: String, art: String?, height: Int, modifier: Modifier = Modifier,
                    corner: Dp = Theme.cornerTile, symbolText: Boolean = true) {
    val key = "$id|${art.orEmpty()}"
    var posters by remember(key) { mutableStateOf(MosaicCache.posters[key].orEmpty()) }
    LaunchedEffect(key) {
        if (MosaicCache.posters.containsKey(key)) return@LaunchedEffect
        val list = try {
            JSONArray(withContext(Dispatchers.IO) { app.rk.collectionMosaic(id, art.orEmpty(), height.toLong()).await() })
                .let { a -> (0 until a.length()).map { if (a.isNull(it)) null else a.getString(it) } }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { return@LaunchedEffect }
        MosaicCache.posters[key] = list
        posters = list
    }
    val rails: List<List<String?>> = when {
        posters.isEmpty() -> listOf(listOf(null))
        posters.size > 2 -> listOf(posters.take(2), posters.drop(2).take(2))
        else -> listOf(posters)
    }
    val gap = if (symbolText) 0.dp else 2.dp
    Column(modifier.clip(smoothRoundedShape(corner)), verticalArrangement = Arrangement.spacedBy(gap)) {
        rails.forEach { stack ->
            Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.spacedBy(gap)) {
                stack.forEach { address ->
                    Box(Modifier.weight(1f).fillMaxHeight().background(Theme.area), contentAlignment = Alignment.Center) {
                        var missing by remember(address) { mutableStateOf(address == null) }
                        if (missing && symbolText) Symbol(Glyph.Film, 22.dp, color = Theme.font)
                        if (address != null) FadingPicture(address, Modifier.fillMaxSize(), onMissing = { missing = true })
                    }
                }
            }
        }
    }
}

/**
 * A collection's tile: `SwiftlyTile` with `mosaicSource` and `inquiry` (`BrowseViews.swift`), as `GridTileView`,
 * with the count under the name instead of the year. Landscape (switch on): the wide picture, else the poster cropped.
 */
@Composable
fun CollectionTileView(app: SwiftlyApplication, s: CollectionTile, art: String, modifier: Modifier = Modifier,
                       landscape: Boolean = false, perform: () -> Unit) {
    // One tile, one tap target, one announcement; as in `GridTileView`.
    val description = "${s.name}, ${collectionCount(art, s.count)}"
    val picture = if (landscape) s.wide ?: s.poster else s.poster
    CountedTile(s.name, collectionCount(art, s.count), description, modifier, landscape, perform) {
        if (picture == null) CollectionMosaic(app, s.id, art, 260, Modifier.fillMaxSize()) else TileCover(picture, Glyph.Film)
    }
}

/** A grid tile that says how much is in it (a collection, a playlist): `SwiftlyTile` filling its column, two lines kept for the count. */
@Composable
internal fun CountedTile(name: String, count: String, description: String, modifier: Modifier, landscape: Boolean = false,
                         perform: () -> Unit, picture: @Composable () -> Unit) {
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = if (landscape) de.paulherter.swiftly.design.parts.SwiftlyTileMode.Landscape else de.paulherter.swiftly.design.parts.SwiftlyTileMode.Poster,
        size = if (LocalWide.current) de.paulherter.swiftly.design.parts.SwiftlyTileSize.Pad else de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        title = name, modifier = modifier.reveal(), subtitle = count, fills = true, look = rememberTileLook(), subtitleLines = 2,
        accessibilityLabel = description, onClick = perform, picture = picture)
}

/**
 * A collection's grid on TV (the phone's page shows the core's own list, `LibraryState.collectionLoad`): `LibraryModel` with
 * `ShelfSource(collection: true)`. Sorted by year by
 * default, ascending (the core sets the direction), so a series of films stands in order. Nothing
 * of this is remembered: a collection is a look into a series, not a place one returns to.
 */
class CollectionState(val id: String, val art: String?) : PagedTiles {
    override var items by mutableStateOf<List<GridTile>>(emptyList()); private set
    var total by mutableIntStateOf(0); private set
    var loads by mutableStateOf(true); private set
    var disrupted by mutableStateOf(false); private set
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null); private set
    var sorting by mutableStateOf(KernRules.collectionPageSorting())
    var filter by mutableStateOf("alle")
    /** The index strip of the list; empty while there is none. */
    var letters by mutableStateOf<List<LetterEntry>>(emptyList()); private set
    /** How many loads are on their way, also behind titles that stand. */
    var running by mutableIntStateOf(0); private set
    override var fetching by mutableStateOf(false); private set
    override val reloading: Boolean get() = running > 0
    private var loadedFor: String? = null
    /** The server's entries already fetched. Not `items.size`: the core hides series without episodes, but the server counts them (F-598). */
    private var retrieved by mutableLongStateOf(0L)

    override val stillMorePresent: Boolean get() = retrieved < total
    /** For series the same sentence as on the series library. */
    val filterSelection: List<String> get() =
        if (art == "tvshows") listOf("alle", "angefangen", "merkliste") else Choices.filter.map { it.value }

    suspend fun load(kern: RustKern) {
        loads = items.isEmpty()
        disrupted = false
        running++
        try {
            val of = "$sorting|$filter"
            while (true) {
                // The same list read again: as far as it is shown, or a changed total cut it to the first page.
                val reach = maxOf(60L, if (loadedFor == of) retrieved else 0L)
                val (new, figure) = readUpTo(reach) { since, count -> page(kern, since, count) }
                val on = if (new.isEmpty() && reach < figure) readOn(reach, 60L, emptySet()) { since, count -> page(kern, since, count) }
                         else ReadOn(new, figure, reach)
                // Another page came in meanwhile: this answer is shorter than what is shown.
                if (loadedFor == of && retrieved > on.next) continue
                items = on.tiles
                total = on.total
                retrieved = on.next
                break
            }
            loadedFor = of
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            cause = failureWord(e)
            disrupted = items.isEmpty()
        } finally { running-- }
        loads = false
    }

    suspend fun loadMore(kern: RustKern, count: Long = 60L) {
        if (!stillMorePresent || fetching || loads) return
        fetching = true
        try {
            val before = loadedFor; val since = retrieved
            val on = readOn(since, count, items.mapTo(HashSet()) { it.id }) { from, size -> page(kern, from, size) }
            if (loadedFor != before || since != retrieved) return
            // A reload may have replaced the tiles meanwhile.
            val known = items.mapTo(HashSet()) { it.id }
            items = items + on.tiles.filter { known.add(it.id) }
            total = on.total; retrieved = on.next
        } catch (e: CancellationException) { throw e } catch (_: Exception) {
        } finally { fetching = false }
    }

    suspend fun jumpTarget(kern: RustKern, letter: String): Int? =
        alphabetJumpTarget(letter, letters, { items }, { stillMorePresent }, { fetching || loads }) { loadMore(kern, it) }

    private suspend fun page(kern: RustKern, since: Long, count: Long): Pair<List<GridTile>, Int> {
        val o = JSONObject(withContext(Dispatchers.IO) {
            kern.collectionPage(id, art.orEmpty(), sorting, filter, since, count).await()
        })
        if (since == 0L) letters = lettersRead(o.optJSONArray("buchstaben"))
        val a = o.getJSONArray("titel")
        return (0 until a.length()).map { gridTileRead(a.getJSONObject(it)) } to o.getInt("gesamt")
    }
}

/**
 * Mirrors `CollectionView` in `CollectionDetailPage.swift`. The collection page is a library page: no
 * hero image, no build of its own; arrow, name, filter and sort, grid. Like `GenrePage` as a
 * subpage and like `LibraryPage` in the control row.
 */
@Composable
fun CollectionPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    // The library page's own list, sheet and pills (`CollectionView` shares `LibraryModel`, `ShelfControls` and `shelfSheets` with it).
    val state = remember(target.id, target.role) { LibraryState(target.role.orEmpty(), app.store, KernRules.collectionPageSorting()) }
    DisposableEffect(state) { onDispose { state.close() } }
    val section = rememberCoroutineScope()
    suspend fun load() = state.collectionLoad(app.rk, target.id, target.role)
    LaunchedEffect(state) { load() }
    // For series the same choice as on the series library; without the watchlist when it is switched off, and a filter no longer
    // offered falls back to "all".
    val filterSelection = offeredFilters(if (target.role == "tvshows") listOf("alle", "angefangen", "merkliste") else Choices.filter.map { it.value },
                                         app.settings.watchlist)
    LaunchedEffect(filterSelection) { if (app.rk.filterStatus(state.filter) !in filterSelection) state.filterReset() }
    // No `followListsStale` here: the list is the core's `LibraryVm`, which follows the same signals by itself.
    WatchStateChange(app) { load() }
    AsksWhenServerSilent(app, state.moreSilent) { state.loadMore(app.rk) }
    val missing = missingParts(app, target.id)
    val reduce = de.paulherter.swiftly.shared.motionReduced()
    val grid = rememberLazyGridState()
    val density = LocalDensity.current
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }
    val wide = LocalWide.current
    // Wide, the count stands up in the title row, not after the pills.
    Subpage(PushedTitle(target.name, back), { offset }, rest = grid, right = { if (wide && state.total > 0) CountMark(state.total) }, below = { distance ->
        // `ShelfControls`: the same row as on the library page.
        ValueRail({ distance }, Modifier.padding(horizontal = Theme.edgeSpacing)) {
            ShelfPills(app, state, filterSelection)
        }
    }) { headerDp ->
        BoxWithConstraints(Modifier.fillMaxSize().background(Theme.reason)) {
            // The strip and its margin, as on the library page.
            val shownLetters = if (app.settings.alphabet && state.letters.size > 1)
                state.letters else emptyList()
            val lane = if (shownLetters.isEmpty()) Theme.edgeSpacing else maxOf(Theme.edgeSpacing, AlphabetRailWidth)
            val count = Theme.columns((maxWidth - Theme.edgeSpacing - lane).value, LocalWide.current)
            AsksAtTheEnd(grid, count, state) { state.loadMore(app.rk) }
            LazyVerticalGrid(posterCells(count, LocalWide.current), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = grid,
                contentPadding = PaddingValues(start = Theme.edgeSpacing, end = lane, top = headerDp + 8.dp, bottom = 40.dp + LocalHeaderRestRoom.current + gestureBarRoom()),
                horizontalArrangement = Arrangement.spacedBy(posterGap(LocalWide.current)),
                verticalArrangement = Arrangement.spacedBy(Theme.gridRow),
                modifier = Modifier.fillMaxSize()) {
                if (state.items.isEmpty() && state.loads) items(count * 3, key = { "platzhalter$it" }, contentType = { "platzhalter" }) { TilePlaceholder() }
                items(state.items, key = { it.rowKey }, contentType = { "kachel" }) { k -> GridTileView(k) { open(Destination(k.id, k.title, k.type)) } }
                if (state.items.isNotEmpty() && state.stillMorePresent) items(count, key = { "nachschub$it" }, contentType = { "platzhalter" }) { TilePlaceholder() }
                // After the own parts, dimmed with the calm capsule; a tap opens the Seerr page (CollectionPage.swift:189).
                if (state.items.isNotEmpty() && app.rk.filterStatus(state.filter) == "alle") items(missing.eachOnce(), key = { "seerr" + it.key }, contentType = { "seerr" }) { card ->
                    SeerrCardTile(card) { section.launch { openSeerrCard(app, card, open) } }
                }
            }
            if (shownLetters.isNotEmpty()) {
                val current by remember(state) {
                    derivedStateOf { state.letterAt(grid.firstVisibleItemIndex) }
                }
                AlphabetRail(shownLetters, current,
                             Modifier.align(Alignment.TopEnd).navigationBarsPadding()
                                 .padding(end = (lane - AlphabetRailWidth) / 2, top = headerDp + 8.dp, bottom = 40.dp)) { letter ->
                    section.launch {
                        // Under the title, not under the faded pills (see `LibraryPage`); the first row stays.
                        state.jumpTarget(app.rk, letter)?.let {
                            grid.swiftlyGlideTo(it, if (it >= count) with(density) { Theme.valueRailsDistance.roundToPx() } else 0, reduce)
                        }
                    }
                }
            }
            if (state.disrupted) {
                PageDisruption(app, state.cause, retry = { section.launch { load() } })
            } else if (state.items.isEmpty() && !state.loads) {
                val all = state.filter == "alle"
                EmptyState(if (all) Glyph.Tray else Glyph.Filter,
                    translated(if (all) "Hier ist noch nichts" else "Nichts gefunden"),
                    if (all) translated("Sobald in dieser Sammlung etwas liegt, taucht es hier auf.")
                    else translated("Mit diesem Filter liegt gerade nichts in der Liste."),
                    quietButton = if (all) translated("Aktualisieren") to { section.launch { load() } }
                                   else translated("Filter zurücksetzen") to { state.filterReset() })
            }
        }
    }
}

/**
 * The parts of a collection the own server does not have (iOS `CollectionView.loadSeerrCards`): the server's entry names the
 * collection's TMDB id, Seerr lists what is missing. Empty without Seerr, without an id and without an answer.
 */
@Composable
private fun missingParts(app: SwiftlyApplication, id: String): List<SeerrTileCard> {
    var cards by remember(id) { mutableStateOf<List<SeerrTileCard>>(emptyList()) }
    val connected = app.seerrConnected.value
    LaunchedEffect(id, connected) {
        if (!connected) { cards = emptyList(); return@LaunchedEffect }
        cards = try {
            withContext(Dispatchers.IO) {
                val o = JSONObject(app.rk.title(id).await())
                if (o.isNull("tmdb")) emptyList() else app.seerr.ready().lists().collectionParts(o.getLong("tmdb"))
            }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { return@LaunchedEffect }
    }
    return cards
}

/** A "Part of the collection" row: the collection and the other titles in it, in order. */
data class CollectionRailsData(val id: String, val name: String, val art: String, val title: List<GridTile>)

/** Reads `Kern.collectionsForTitle`; silent: empty without a collection or on an error. */
suspend fun collectionRailsLoad(kern: RustKern, titleIdentifier: String): List<CollectionRailsData> = try {
    val a = JSONArray(withContext(Dispatchers.IO) { kern.collectionsForTitle(titleIdentifier).await() })
    (0 until a.length()).map { a.getJSONObject(it).let { o ->
        CollectionRailsData(o.getString("id"), o.getString("name"), o.getString("art"),
                             o.fieldList("titel") { k -> gridTileRead(k) })
    } }
} catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }

/**
 * Mirrors `Sammlungsreihe` in `CollectionDetailPage.swift`: the "Part of the collection" row on the
 * movie page, above "Similar titles", since the collection is the closer relation. Its header
 * opens the collection page: "Part of the collection" with an arrow, below it the name in 15
 * `schriftLeise`.
 *
 * No collection, no row, as with extras. At most two rows (the core).
 *
 * Loading happens on the movie page, not here (`collectionRailsLoad`), as on iOS: the row used
 * to fetch its own titles and squeezed into the page later than everything else.
 */
@Composable
fun CollectionRail(rails: List<CollectionRailsData>, open: (Destination) -> Unit) {
    rails.forEach { rail ->
        Column(Modifier.padding(top = Theme.railsSpacing).reveal(), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(Modifier.padding(horizontal = Theme.edgeSpacing).tapOn { open(collectionTarget(rail.id, rail.name, rail.art)) }) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                    // iOS `RailTitle` and a chevron in the same colour, the name directly below.
                    Text(translated("Teil der Sammlung"), style = partText(SwiftlyTokens.TypeScale.headingRail), color = Theme.font)
                    Symbol(Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
                }
                Text(rail.name, style = Theme.body, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.edgeSpacing),
                    horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
                items(rail.title, key = { it.rowKey }) { k ->
                    GridTileView(k, Modifier.width(Theme.tileWidth)) { open(Destination(k.id, k.title, k.type)) }
                }
            }
        }
    }
}
