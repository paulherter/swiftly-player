package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

// MARK: Video playlists; mirrors `Sources/Shared/PlaylistPage.swift`

/** The route to the playlist page, `PlaylistRoute`: the playlist and its section (`movies`, `tvshows`) in `role`. */
fun playlistTarget(id: String, name: String, art: String?) = Destination(id, name, "Playlist", role = art)

/** "N Titel" under a playlist tile: how many entries this section shows. */
fun playlistCount(n: Int): String = translated("%lld Titel", n)

/** A playlist's tile in the grid: same build as the collection tile, count of the entries under the name. */
@Composable
fun PlaylistTileView(s: CollectionTile, modifier: Modifier = Modifier, perform: () -> Unit) {
    val description = "${s.name}, ${playlistCount(s.count)}"
    CountedTile(s.name, playlistCount(s.count), description, modifier, perform = perform) { TileCover(s.poster, Glyph.Film) }
}

/**
 * A playlist's entries **in the playlist's order** (the server keeps it; sorting would undo what someone
 * arranged). Nothing paged: one query, as on iOS (`PlaylistView.load`).
 */
class PlaylistState(val id: String, val art: String?) {
    var items by mutableStateOf<List<GridTile>>(emptyList()); private set
    var loads by mutableStateOf(true); private set
    var disrupted by mutableStateOf(false); private set
    /** Why, in the core's word ([failureWord]): the error page names it. */
    var cause by mutableStateOf<String?>(null); private set

    suspend fun load(kern: RustKern) { load { kern.playlistPage(id, art.orEmpty()).await() } }

    /** The first load, "Erneut versuchen" and the quiet reload; a retry shows the page loading, not the old failure over it. */
    internal suspend fun load(fetch: suspend () -> String) {
        loads = items.isEmpty()
        disrupted = false
        try {
            val o = JSONObject(withContext(Dispatchers.IO) { fetch() })
            val a = o.getJSONArray("titel")
            items = (0 until a.length()).map { gridTileRead(a.getJSONObject(it)) }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            cause = failureWord(e)
            disrupted = items.isEmpty()
        }
        loads = false
    }

    /** The first entry's ID after the core has made the list the run; empty if there is none. */
    suspend fun start(kern: RustKern): String = withContext(Dispatchers.IO) { kern.playlistStart(id, art.orEmpty()).await() }
}

/**
 * Mirrors `PlaylistView`: a collection page without sorting. Next to the count sits "Abspielen": it starts
 * the first entry, and the player's "Next episode" then walks along the list.
 */
@Composable
fun PlaylistPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    val state = remember(target.id, target.role) { PlaylistState(target.id, target.role) }
    val section = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    var prepares by remember { mutableStateOf(false) }
    LaunchedEffect(state) { state.load(app.rk) }
    WatchStateChange(app) { state.load(app.rk) }
    val grid = rememberLazyGridState()
    val density = LocalDensity.current
    val offset by remember {
        derivedStateOf { if (grid.firstVisibleItemIndex > 0) 100f else grid.firstVisibleItemScrollOffset / density.density }
    }
    Box(Modifier.fillMaxSize()) {
        val wide = LocalWide.current
        // Wide, the count stands up in the title row.
        Subpage(PushedTitle(target.name, back), { offset }, rest = grid, right = { if (wide && state.items.isNotEmpty()) CountMark(state.items.size) }, below = { distance ->
            ValueRail({ distance }, Modifier.padding(horizontal = Theme.edgeSpacing)) {
                ValuePill(Glyph.Play, translated("Abspielen")) {
                    if (state.items.isEmpty() || prepares) return@ValuePill
                    prepares = true
                    section.launch {
                        val first = try { state.start(app.rk) } catch (e: CancellationException) { throw e } catch (_: Exception) { "" }
                        if (first.isNotEmpty()) playDefault(app, first, null)
                        else message = translated("Der Server hat keine Datei zu diesem Titel.")
                        prepares = false
                    }
                }
                Spacer(Modifier.weight(1f))
                if (!wide && state.items.isNotEmpty()) CountMark(state.items.size)
            }
        }) { headerDp ->
            BoxWithConstraints(Modifier.fillMaxSize().background(Theme.reason)) {
                val count = Theme.columns((maxWidth - Theme.edgeSpacing * 2).value, LocalWide.current)
                LazyVerticalGrid(posterCells(count, LocalWide.current), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = grid,
                    contentPadding = PaddingValues(start = Theme.edgeSpacing, end = Theme.edgeSpacing, top = headerDp + 8.dp, bottom = 40.dp + LocalHeaderRestRoom.current + gestureBarRoom()),
                    horizontalArrangement = Arrangement.spacedBy(posterGap(LocalWide.current)),
                    verticalArrangement = Arrangement.spacedBy(Theme.gridRow),
                    modifier = Modifier.fillMaxSize()) {
                    if (state.items.isEmpty() && state.loads) items(count * 3, key = { "platzhalter$it" }) { TilePlaceholder() }
                    items(state.items, key = { it.rowKey }) { k -> GridTileView(k) { open(Destination(k.id, k.title, k.type)) } }
                }
                if (state.disrupted) {
                    PageDisruption(app, state.cause, retry = { section.launch { state.load(app.rk) } })
                } else if (state.items.isEmpty() && !state.loads) {
                    EmptyState(Glyph.Tray, translated("Hier ist noch nichts"),
                        translated("Sobald in dieser Wiedergabeliste etwas liegt, taucht es hier auf."),
                        quietButton = translated("Aktualisieren") to { section.launch { state.load(app.rk) } })
                }
            }
        }
        HintStrip(message, Modifier) { message = null }
    }
}
