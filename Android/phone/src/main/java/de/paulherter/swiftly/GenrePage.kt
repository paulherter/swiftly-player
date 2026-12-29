package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import de.paulherter.swiftly.shared.Glyph
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Mirrors `genreChips` in `HomeView.swift`: a row of genres above the rows when "As chips" is chosen. The names come from the server and are not translated. */
@Composable
fun GenreChips(genres: List<String>, select: (String) -> Unit) {
    LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.margin(LocalWide.current)),
            horizontalArrangement = Arrangement.spacedBy(de.paulherter.swiftly.design.SwiftlyTokens.Spacing.sm.dp)) {
        items(genres, key = { it }) { g -> de.paulherter.swiftly.design.parts.SwiftlyChip(g, { select(g) }) }
    }
}

/**
 * The first [reach] titles of a list and its total, three hundred at a time: a long list that is read again never gets shorter
 * (iOS `GenreModel.upTo`).
 */
internal suspend fun readUpTo(reach: Long, page: suspend (since: Long, count: Long) -> Pair<List<GridTile>, Int>): Pair<List<GridTile>, Int> {
    var found = emptyList<GridTile>(); var since = 0L; var total: Int
    do {
        val count = minOf(300L, reach - since)
        val (new, figure) = page(since, count)
        found = found + new; total = figure; since += count
    } while (since < reach && since < total)
    return found.distinctBy { it.id } to total
}

/** What [readOn] brought: the new titles, the list's total and where the server goes on. */
internal class ReadOn(val tiles: List<GridTile>, val total: Int, val next: Long)

/**
 * The next page from [since], and further ones while a page shows nothing that is not [known] yet: the core hides series without
 * episodes, and without a new tile nothing asks for more (F-598). At most forty at once; the next request goes on from there.
 */
internal suspend fun readOn(since: Long, count: Long, known: Set<String>, page: suspend (since: Long, count: Long) -> Pair<List<GridTile>, Int>): ReadOn {
    var at = since; var size = count
    repeat(40) { round ->
        val (new, total) = page(at, size)
        at += size
        val fresh = new.filter { it.id !in known }.distinctBy { it.id }
        if (fresh.isNotEmpty() || at >= total || round == 39) return ReadOn(fresh, total, at)
        // A long hidden stretch is crossed in larger steps.
        size = if (round == 0) 60L else 300L
    }
    error("unreachable")
}

/**
 * A genre's titles page by page (iOS `GenreView.fetch` and `loadMore`), for phone and TV. [fetch] asks for `count` titles from `since`
 * and gets the core's page (`titel`, `gesamt`).
 */
class GenreState(private val fetch: suspend (since: Long, count: Long) -> String) : PagedTiles {
    override var items by mutableStateOf<List<GridTile>>(emptyList()); private set
    /** What the server has in total: the count badge and "is there more". */
    var total by mutableIntStateOf(0); private set
    var loads by mutableStateOf(true); private set
    /** Failed, which is not the same as empty. */
    var disrupted by mutableStateOf(false); private set
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null); private set
    /** The server's entries already fetched. Not `items.size`: a work in two libraries drops out of the page, but the server counts it. */
    private var retrieved by mutableLongStateOf(0L)
    private var running by mutableIntStateOf(0)
    override var fetching by mutableStateOf(false); private set
    override val reloading: Boolean get() = running > 0
    override val stillMorePresent: Boolean get() = retrieved < total

    /** The first load, "Erneut versuchen" and the quiet reload: with as much as is already shown. */
    suspend fun load() {
        loads = items.isEmpty()
        // A retry shows the page loading, not the old failure over it.
        disrupted = false
        running++
        try {
            while (true) {
                val before = retrieved
                val reach = maxOf(PAGE, before)
                val (new, figure) = readUpTo(reach, ::page)
                // Another page came in meanwhile: this answer is shorter than what is shown.
                if (before != retrieved) continue
                if (new.isEmpty() && reach < figure) {
                    val on = readOn(reach, PAGE, emptySet(), ::page)
                    if (before != retrieved) continue
                    items = on.tiles; total = on.total; retrieved = on.next
                } else {
                    items = new; total = figure; retrieved = reach
                }
                break
            }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            cause = failureWord(e)
            // What is already shown stays; the failure does not replace an existing list.
            disrupted = items.isEmpty()
        } finally { running-- }
        loads = false
    }

    suspend fun loadMore() {
        if (retrieved >= total || fetching || loads) return
        fetching = true
        try {
            val since = retrieved
            val on = readOn(since, PAGE, items.mapTo(HashSet()) { it.id }, ::page)
            if (since != retrieved) return
            // A reload may have replaced the tiles meanwhile.
            val known = items.mapTo(HashSet()) { it.id }
            items = items + on.tiles.filter { known.add(it.id) }
            total = on.total; retrieved = on.next
        } catch (e: CancellationException) { throw e } catch (_: Exception) {
        } finally { fetching = false }
    }

    private suspend fun page(since: Long, count: Long): Pair<List<GridTile>, Int> {
        val o = JSONObject(withContext(Dispatchers.IO) { fetch(since, count) })
        val a = o.getJSONArray("titel")
        return (0 until a.length()).map { gridTileRead(a.getJSONObject(it)) } to o.getInt("gesamt")
    }

    private companion object { const val PAGE = 60L }
}

/**
 * Mirrors `GenreView` in Shared: the titles of a genre, newest first
 * (`JellyfinClient.title(genre:)`: whoever taps a genre usually looks for what is new).
 */
@Composable
fun GenrePage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    val state = remember(target.id) { GenreState { since, count -> app.rk.genrePage(target.id, since, count).await() } }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    WatchStateChange(app) { attempt++ }
    LaunchedEffect(state, attempt) { state.load() }
    val grid = rememberLazyGridState()
    val density = LocalDensity.current
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }
    // The `Subpage` frame owns the header (posters run under its glass). On the right the count badge, since "am I through here?" applies here too.
    Subpage(PushedTitle(target.name, back), { offset },
        right = { if (state.items.isNotEmpty()) CountMark(maxOf(state.total, state.items.size)) }, rest = grid) { headerDp ->
        BoxWithConstraints(Modifier.fillMaxSize().background(Theme.reason)) {
            val count = Theme.columns((maxWidth - Theme.edgeSpacing * 2).value, LocalWide.current)
            AsksAtTheEnd(grid, count, state) { state.loadMore() }
            LazyVerticalGrid(posterCells(count, LocalWide.current), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = grid,
                contentPadding = PaddingValues(start = Theme.edgeSpacing, end = Theme.edgeSpacing, top = headerDp + 8.dp, bottom = 40.dp + LocalHeaderRestRoom.current + gestureBarRoom()),
                horizontalArrangement = Arrangement.spacedBy(posterGap(LocalWide.current)),
                verticalArrangement = Arrangement.spacedBy(Theme.gridRow),
                modifier = Modifier.fillMaxSize()) {
                if (state.items.isEmpty() && state.loads) items(count * 3, key = { "platzhalter$it" }) { TilePlaceholder() }
                items(state.items, key = { it.rowKey }) { k -> GridTileView(k) { open(Destination(k.id, k.title, k.type)) } }
            }
            if (state.disrupted) {
                PageDisruption(app, state.cause, retry = { attempt++ })
            } else if (state.items.isEmpty() && !state.loads) {
                EmptyState(Glyph.Tag, translated("Nichts in diesem Genre"),
                            translated("In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien."))
            }
        }
    }
}
