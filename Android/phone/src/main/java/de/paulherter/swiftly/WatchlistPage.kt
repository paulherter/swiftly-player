package de.paulherter.swiftly

import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.platform.LocalDensity
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import de.paulherter.swiftly.design.parts.SwiftlyChip
import de.paulherter.swiftly.design.parts.SwiftlyRefreshable
import androidx.compose.runtime.*
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.text.NumberFormat

/**
 * **Counterpart to `WatchlistModel`:** a library bounded by the watchlist flag, built like
 * the library page instead of its own grammar. Kind and sort order survive a restart under the
 * same keys as on iOS (`gattung.merkliste`, `sortierung.merkliste`), and **the core's `LibraryVm` is their only owner**: `sorting` and
 * `genre` only show what it remembers and every pick is handed to it.
 */
class WatchlistState : PagedTiles {
    override var items by mutableStateOf<List<GridTile>>(emptyList()); private set
    var total by mutableIntStateOf(0); private set
    var loads by mutableStateOf(true); private set
    /**
     * **The server did not answer, which is not "nothing here".**
     * The error was swallowed (`catch (_: Exception) {}`) and the empty list then said "Nothing
     * saved yet". With a full watchlist that is plainly false; iOS fixed the same lie in 25 places.
     */
    var disrupted by mutableStateOf(false); private set
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null); private set
    /** Default "Recent": a watchlist is an intention, not a shelf; A–Z would be shelf order. */
    var sorting by mutableStateOf("neueste"); private set
    /** Empty means films **and** series, no third case. */
    var genre by mutableStateOf(""); private set
    /** The core's remembered values are in; the page waits for it (without a core the defaults stand). */
    var adopted by mutableStateOf(false); private set
    private var vm: de.paulherter.swiftly.rustcore.LibraryVm? = null
    private val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + Dispatchers.Default)
    private var follower: kotlinx.coroutines.Job? = null
    private var moreAvailable by mutableStateOf(false)
    override var fetching by mutableStateOf(false); private set
    override var reloading by mutableStateOf(false); private set
    /** The first load of this page object belongs to the core's `set_remember_kind`; the page asks for none of its own. */
    private var started = false

    override val stillMorePresent: Boolean get() = moreAvailable

    /**
     * Takes the core's remembered order and kind over, once, and lets the core turn its grid into the Merkliste page: that starts the
     * one load. Nothing is picked and nothing is written.
     */
    suspend fun adopt(kern: RustKern) {
        if (adopted) return
        val core = withContext(Dispatchers.IO) { kern.libraryVm(null, "merkliste") }
        if (core != null) {
            vm = core
            // Off the main thread: the core's calls take its lock.
            started = withContext(Dispatchers.IO) {
                val kind = core.rememberedKind()
                genre = RememberedWords.kindRaw(kind)
                core.setRememberKind(kind)
            }
            follower = scope.followVm(core) { show(core) }
        } else {
            // No core: nothing will load, which is a failure to show, not an empty list.
            disrupted = true; loads = false
        }
        adopted = true
    }

    /** Shows what the core's grid stands on now. */
    private fun show(core: de.paulherter.swiftly.rustcore.LibraryVm) {
        val status = core.status()
        val grid = core.grid()
        sorting = RememberedWords.sortingRaw(status.sorting)
        genre = RememberedWords.kindRaw(core.rememberedKind())
        moreAvailable = status.moreAvailable
        fetching = status.loadingMore
        items = grid.tiles.map(::gridTileOf)
        total = grid.total.toInt()
        val load = core.load().load
        val shows = vmShows(load, items.isNotEmpty())
        cause = failureWord(load)
        loads = shows == VmShows.Waiting
        disrupted = shows == VmShows.Disrupted
        // Last: whoever waits for the end of the reload sees the new titles.
        reloading = status.refreshing
    }

    /** An order was picked: handed to the core, which remembers it and reloads. */
    fun sortingSet(value: String) {
        val core = vm
        if (core == null) { sorting = value; return }
        core.send(de.paulherter.swiftly.rustcore.LibraryIntent.SetSorting(RememberedWords.sorting(value)))
    }

    /** A kind was picked: handed to the core, which remembers it and reloads. */
    fun genreSet(value: String) {
        val core = vm
        if (core == null) { genre = value; return }
        scope.launch { core.setRememberKind(RememberedWords.kind(value)) }
    }
    fun forget() {
        follower?.cancel(); follower = null; vm = null; started = false; adopted = false
        items = emptyList(); total = 0; loads = true; disrupted = false
    }

    /** The page came back, or the watched state changed: the core loads again (a standing grid keeps its size). The first call after `adopt` has loaded already. */
    suspend fun load(kern: RustKern) {
        adopt(kern)
        if (started) { started = false; return }
        vm?.send(de.paulherter.swiftly.rustcore.LibraryIntent.Load)
    }

    /** A tile of the last rows appeared: the core fetches the next page. */
    fun loadMore(kern: RustKern) {
        if (!stillMorePresent || fetching || loads) return
        vm?.send(de.paulherter.swiftly.rustcore.LibraryIntent.LoadMore)
    }
}

/**
 * Mirrors iOS `WatchlistView`, narrow variant: a page with back arrow, reached via the symbol
 * in the header.
 * **The grid symbol, not the funnel:** the library shows "All" as a state at the same place; here
 * the pill selects a kind. Same word, same place, two meanings would be a trap. Removal happens
 * on the title page, not here.
 */
@Composable
fun WatchlistPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val state = app.watchlist
    // Fresh on every arrival; what was removed on a title page is gone then. ONE load per arrival: the core's grid does it
    // (the first one starts inside `adopt`); a pick of order or kind reloads inside it.
    LaunchedEffect(state, state.adopted) { if (!state.adopted) state.adopt(app.rk) else state.load(app.rk) }
    WatchStateChange(app) { state.load(app.rk) }
    val genres = remember { selectionRead(KernRules.savedGenres()) }
    val grid = rememberLazyGridState()
    ToTopEffect(grid)
    val section = rememberCoroutineScope()

    val density = LocalDensity.current
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }

    val wide = LocalWide.current
    val margin = Theme.margin(wide)
    // In the place sheet the pull down closes the sheet, so there is no pull to refresh (iOS `PageRefreshable`).
    val inPlace = LocalPlaceClose.current != null
    // The `Subpage` frame owns the header (iOS `TabPage(pushed: PushedTitle(opensPlace: true))`): the big title and the X inside the
    // place sheet, the posters run under its glass. The value rail (two chips and the count) is the page's row under the title.
    // On a wide window the list is an area, so the root frame carries it, with the count up in the title row like the libraries.
    val rows: @Composable (Float) -> Unit = { distance ->
        // No side padding: the place header's column already stands on the page margin (iOS `pillsRow`).
        ValueRail({ distance }) {
            // `AppParts.chip(label, symbol:)`: the package's chip with the app's glyph at 11.
            SwiftlyChip(Choices.text(genres, state.genre), {
                app.sheet.value = SheetRequest(translated("Gattung"), genres, state.genre) { state.genreSet(it) }
            }, icon = { Symbol(Glyph.Filter, chipGlyphSize(), color = LocalContentColor.current) })
            SwiftlyChip(Choices.text(Choices.sortings, state.sorting), {
                app.sheet.value = SheetRequest(translated("Sortieren"), Choices.sortings, state.sorting) { state.sortingSet(it) }
            }, icon = { Symbol(Glyph.Sort, chipGlyphSize(), color = LocalContentColor.current) })
            if (state.total > 0 && !wide) CountMark(state.total)
            Spacer(Modifier.weight(1f))
        }
    }
    val body: @Composable (androidx.compose.ui.unit.Dp) -> Unit = { headerDp ->
        // Wide, the root frame draws the ground and its top glow; a ground of its own would cover them.
        BoxWithConstraints(Modifier.fillMaxSize().then(if (wide) Modifier else Modifier.background(Theme.reason))) {
            val count = Theme.columns((maxWidth - margin * 2).value, wide)
            AsksAtTheEnd(grid, count, state) { state.loadMore(app.rk) }
            val posters: @Composable () -> Unit = {
            LazyVerticalGrid(posterCells(count, LocalWide.current), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = grid,
                contentPadding = PaddingValues(start = margin, end = margin, top = headerDp + 8.dp, bottom = 24.dp + gestureBarRoom()),
                horizontalArrangement = Arrangement.spacedBy(posterGap(LocalWide.current)),
                verticalArrangement = Arrangement.spacedBy(Theme.gridRow),
                modifier = Modifier.fillMaxSize()) {
                if (state.items.isEmpty() && state.loads) items(count * 3, key = { "platzhalter$it" }) {
                    Box(Modifier.animateItem(fadeInSpec = null, placementSpec = null, fadeOutSpec = Motion.reveal())) { TilePlaceholder() }
                }
                items(state.items, key = { it.rowKey }) { k -> GridTileView(k) { open(Destination(k.id, k.title, k.type)) } }
                if (state.items.isNotEmpty() && state.stillMorePresent) items(count, key = { "nachschub$it" }) { TilePlaceholder() }
            }
            }
            if (inPlace) posters() else SwiftlyRefreshable({ state.load(app.rk) }, headerDp, content = posters)
            // **Failed and empty are two states.** Mirrors `WatchlistView`.
            if (AccountSwitchTransition.waits) {
                // On account switch neither failure nor empty state.
            } else if (state.disrupted && state.items.isEmpty() && !state.loads) {
                PageDisruption(app, state.cause, retry = { section.launch { state.load(app.rk) } })
            } else if (state.items.isEmpty() && !state.loads) {
                EmptyState(Glyph.Bookmark, translated("Noch nichts gemerkt"),
                    translated("Tippe irgendwo auf das Lesezeichen. Dein Zukunfts-Ich freut sich."))
            }
        }
    }
    if (wide) TabPage(app, translated("Merkliste"), { offset }, open, below = rows, glowImage = state.items.firstOrNull()?.poster,
                      trailing = { if (state.total > 0) CountMark(state.total) }, content = body)
    else Subpage(PushedTitle(translated("Merkliste"), back, opensPlace = true), { offset }, below = rows, content = body)
}
