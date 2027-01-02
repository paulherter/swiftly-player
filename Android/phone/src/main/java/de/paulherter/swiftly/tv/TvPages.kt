package de.paulherter.swiftly.tv

import de.paulherter.swiftly.KernRules

import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.platform.LocalDensity
import de.paulherter.swiftly.SwiftlyApplication
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.EaseInOut
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.parts.SwiftlyGridGlideRules
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray

/**
 * Down from a tab reaches the control below it by position, as on Apple TV (Compose picked the first one): the library's
 * capsules register here, the tab bar asks for the one nearest to the focused tab.
 */
object TvBarDown {
    private val targets = LinkedHashMap<FocusRequester, androidx.compose.ui.geometry.Rect>()
    /** Horizontal centre of the focused tab, null while the focus is not on a tab. */
    var tabCenter: Float? = null
    fun nearest(): FocusRequester? {
        val x = tabCenter ?: return null
        return targets.entries.minByOrNull { kotlin.math.abs(it.value.center.x - x) }?.key
    }
    fun register(r: FocusRequester, rect: androidx.compose.ui.geometry.Rect) { targets[r] = rect }
    fun unregister(r: FocusRequester) { targets.remove(r) }
}

/** True from choosing Filme or Serien in the tab bar until the focus leaves the bar: the new page must not take the focus. */
object TvTabHold { var active by androidx.compose.runtime.mutableStateOf(false) }

/** Set the first focus once the page exists; without focus the TV accepts no input. */
@Composable
fun firstFocus(ready: Boolean = true): FocusRequester {
    val f = remember { FocusRequester() }
    val heldByTab = remember { TvFocusClaim.heldByTab }
    // Focus goes to the page in the frame after it first appeared complete, not 60 ms later: a Select pressed right after the
    // page opened (a script, a quick thumb) landed on nothing and did nothing, only the second press worked. Only when the target
    // is not attached yet (a lazily built page) it waits the double deadline and tries again.
    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        // Apple TV: choosing Filme or Serien in the tab bar leaves the focus in the tab bar (`TvTabHold`).
        if (heldByTab || TvTabHold.active) return@LaunchedEffect
        androidx.compose.runtime.withFrameNanos { }
        if (f.findsTarget()) return@LaunchedEffect
        delay(2 * TvTheme.focusDeadline); runCatching { f.requestFocus() }
    }
    return f
}

/** The tile a page sends the focus to in its grid (a pressed letter), and the tile that holds it ([focused], its place in the list). */
class TvGridSpot {
    internal val requester = FocusRequester()
    internal var target by mutableStateOf<Int?>(null)
    var focused by mutableStateOf<Int?>(null); internal set
    /** Asks for the focus until the scrolled grid has composed the tile, half a second at most. */
    suspend fun take(index: Int) {
        target = index
        for (frame in 0 until 30) { withFrameNanos { }; if (focused == index || runCatching { requester.requestFocus() }.getOrDefault(false)) break }
        target = null
    }
}

/** Only the last letter counts: a new one ends the ride of the one before. */
class TvLetterJumps {
    private var job: kotlinx.coroutines.Job? = null
    fun start(run: kotlinx.coroutines.CoroutineScope, ride: suspend () -> Unit) { job?.cancel(); job = run.launch { ride() } }
}

/** How far a grid of equal rows scrolls until tile [target]'s row stands at the top; [seen] is a tile on screen, its top at [seenTop]. */
internal fun tvGridRide(target: Int, seen: Int, seenTop: Int, pitch: Int, columns: Int): Float =
    ((target / columns - seen / columns) * pitch + seenTop).toFloat()

/**
 * Rides to tile [index] in one fixed time (tvOS: `Motion.select`), however far it is. The grid's first item is the header.
 * Of a long way only the last two screens are ridden, as on the phone ([SwiftlyGridGlideRules]): the grid builds every row it passes,
 * and from A to Z in a large library that is thousands of tiles within a few frames.
 */
internal suspend fun tvGridTo(lattice: androidx.compose.foundation.lazy.grid.LazyGridState, index: Int, ride: androidx.compose.animation.core.AnimationSpec<Float>) {
    val info = lattice.layoutInfo
    val seen = info.visibleItemsInfo.firstOrNull { it.index > 0 }
    if (seen != null) {
        val pitch = seen.size.height + info.mainAxisItemSpacing
        val way = tvGridRide(index, seen.index - 1, seen.offset.y, pitch, TvTheme.gridColumns)
        val skipped = SwiftlyGridGlideRules.skipped(way, pitch.toFloat(), (info.viewportEndOffset - info.viewportStartOffset).toFloat())
        if (skipped != 0) {
            val row = ((seen.index - 1) / TvTheme.gridColumns + skipped).coerceAtLeast(0)
            lattice.scrollToItem(row * TvTheme.gridColumns + 1, -seen.offset.y)
        }
        lattice.animateScrollBy(way - skipped * pitch, ride)
    }
    // A row of another height, or no tile on screen: the grid's own arithmetic has the last word.
    if (lattice.layoutInfo.visibleItemsInfo.none { it.index == index + 1 }) lattice.scrollToItem(index + 1)
}

/** One title of a grid or a row: poster, mark, progress and the hold menu, the same everywhere on the TV. The line below only in Search. */
@Composable
fun TvTitleTile(k: GridTile, open: (Destination) -> Unit, modifier: Modifier = Modifier, withUnderRow: Boolean = false, underRow: String? = k.subline, focusChanged: (Boolean) -> Unit = {}) {
    val menu = de.paulherter.swiftly.LocalTileMenu.current
    // The progress on every portrait tile (tvOS `LibraryView`: `progress: playedPercentage`).
    TvTile(k.poster, k.title, if (withUnderRow) underRow else null, progress = k.progress, mark = k.mark, markCount = k.markCount,
           lengthy = menu?.let { m -> { m(de.paulherter.swiftly.TileMenuRequest(k.id, k.title, k.type, k.poster, false, k.subline,
               resumeSeconds = k.positionSeconds, runtimeSeconds = k.runtimeSeconds, watchKnown = true, watched = k.mark == "gesehen")) } },
           modifier = modifier, focusChanged = focusChanged) { open(Destination(k.id, k.title, k.type)) }
}

/**
 * Mirrors the grid of `LibraryView`: **seven columns**, 104 dp wide with a 25 dp gap
 * (7 x 208 + 6 x 50 + 2 x 80 = 1916 points on tvOS). Header as a full row above the grid.
 *
 * **Load more from the third-to-last row** (`gridColumns * 3`), as on tvOS, so more content
 * is there before focus reaches the bottom.
 *
 * `loads`: while nothing is there yet the grid is empty, no placeholder tiles (tvOS), and the tiles fade in when they come.
 */
@Composable
fun TvGrid(tiles: List<GridTile>, loadMore: () -> Unit = {}, focus: FocusRequester? = null,
             open: (Destination) -> Unit, loads: Boolean = false,
             /** The list behind [tiles] when it comes page by page: its end asks for more. */
             paged: de.paulherter.swiftly.PagedTiles? = null,
             withUnderRow: Boolean = true,
             /** Another order or filter is on its way: the old tiles stay, dimmed to 40 % (tvOS `switchedOver`). */
             refilling: Boolean = false, spot: TvGridSpot? = null,
             /** Passed in where the page scrolls the grid itself (the letter strip). */
             lattice: androidx.compose.foundation.lazy.grid.LazyGridState = rememberLazyGridState(),
             /** The next page did not come: "Erneut versuchen" stands below the last row and asks through [loadMore]. */
             moreFailed: Boolean = false,
             /** From the header to the first row: [TvTheme.listChipGap] on a list page without a name of its own. */
             headerGap: Dp = TvTheme.capsuleRailPadding,
             header: @Composable () -> Unit, more: LazyGridScope.() -> Unit = {}) {
    // **Back means back to where one was** (tvOS: `lastAtTitle`). The grid keeps its scroll
    // position via `rememberLazyGridState` (saveable, `TvMain` restores the page), but `focus` was
    // always attached to tile 0: after returning, that tile was either not composed at all (focus
    // nowhere) or the grid scrolled up to it. Now `focus` attaches to the last focused tile on
    // reappearing, which is in view with the scroll position. Read only on appearing (`comeBack`)
    // and discarded as soon as it reloads (filter, library), when the first tile applies again.
    var recent by rememberSaveable { mutableStateOf<String?>(null) }
    var comeBack by remember { mutableStateOf(recent) }
    LaunchedEffect(loads) { if (loads) comeBack = null }
    // **A quiet reload must not move the user** (`focusAfterReload` on Start). When the tiles are replaced while one holds
    // focus and that tile is gone (deleted elsewhere, left the filter), Compose would hand focus to the top bar. The plan is
    // made in composition, before the old tile is disposed and focus drops: the same tile, else the one at its place
    // (`idAfterReload`); `wanted` then attaches a requester to it and the effect asks for focus as soon as it is attached.
    val track = remember { object { var held = false; var heldId: String? = null; var ids = emptyList<String>() } }
    val ids = tiles.map { it.rowKey }
    // The focus on "Erneut versuchen": the button goes with the page it brought, the focus moves on to that page's first tile.
    var moreHeld by remember { mutableStateOf(false) }
    val moreShown = tiles.isNotEmpty() && (moreFailed || (moreHeld && (paged?.fetching == true || paged?.reloading == true)))
    val plan = remember(ids, moreShown) {
        val old = track.ids
        (if (track.held) (if (ids != old) idAfterReload(track.heldId, old, ids) else null)
         else if (moreHeld) tvAfterMore(old, ids, moreShown) else null).also { track.ids = ids }
    }
    var wanted by remember { mutableStateOf<String?>(null) }
    val wantedFocus = remember { FocusRequester() }
    LaunchedEffect(ids, moreShown) {
        val id = plan ?: return@LaunchedEffect
        wanted = id
        for (frame in 0 until 30) {
            withFrameNanos { }
            if (track.held && track.heldId == id) break
            if (wantedFocus.findsTarget()) break
        }
    }
    val focusIndex = comeBack?.let { id -> tiles.indexOfFirst { it.rowKey == id } }?.takeIf { it >= 0 } ?: 0
    // The tile Left from the letter rail lands on: the one focused last when it is in view, else the first in view
    // (the requester must sit on a composed tile, or Left is swallowed).
    val landing by remember(tiles) {
        derivedStateOf {
            val seen = lattice.layoutInfo.visibleItemsInfo.map { it.index - 1 }.filter { it in tiles.indices }
            if (focusIndex in seen || seen.isEmpty()) focusIndex else seen.first()
        }
    }
    // The header is one full row above the first tile.
    if (paged != null) de.paulherter.swiftly.AsksAtTheEnd(lattice, TvTheme.gridColumns, paged, before = 1) { loadMore() }
    // **The look's glow behind the page** (`.lookGlow()` on tvOS): from the screen's top edge, moving
    // up with the content (read while drawing, so scrolling never recomposes).
    val glowApp = LocalContext.current.applicationContext as SwiftlyApplication
    val glowDensity = LocalDensity.current.density
    val filled = tiles.isNotEmpty()
    val arrived = remember { androidx.compose.animation.core.Animatable(if (filled) 1f else 0f) }
    val reveal = tvTween<Float>(TV_REVEAL_MS)
    LaunchedEffect(filled) { if (filled) arrived.animateTo(1f, reveal) else arrived.snapTo(0f) }
    val held = animateFloatAsState(if (refilling) 0.4f else 1f, reveal, label = "umsortieren")
    Box(Modifier.fillMaxSize()) {
    TvGlow(glowApp, scrolled = {
        if (lattice.firstVisibleItemIndex > 0) TV_GLOW_SCROLL_MAX else lattice.firstVisibleItemScrollOffset / glowDensity
    }, image = tiles.firstOrNull()?.poster ?: tvStartGlowImage(glowApp))
    LazyVerticalGrid(PosterColumns, state = lattice, modifier = Modifier.fillMaxSize(),
                     contentPadding = PaddingValues(start = TvTheme.edgePage, end = TvTheme.edgePage, bottom = 40.dp),
                     horizontalArrangement = Arrangement.spacedBy(TvTheme.gridColumn),
                     verticalArrangement = Arrangement.spacedBy(TvTheme.latticeRow)) {
        // The gap between two rows is not the one between the filters and the grid ([headerGap]): the header takes the difference on itself.
        item(span = { GridItemSpan(maxLineSpan) }) {
            Box(Modifier.layout { measurable, constraints ->
                val placeable = measurable.measure(constraints)
                val more = (headerGap - TvTheme.latticeRow).roundToPx()
                layout(placeable.width, (placeable.height + more).coerceAtLeast(0)) { placeable.place(0, 0) }
            }) { header() }
        }
        // The core's `rowKey`, as on the phone: a playlist may hold a title twice, and a key used twice closes the app.
        items(tiles.size, key = { tiles[it].rowKey }) { i ->
            val k = tiles[i]
            // **No year under the title in Library/Watchlist** (`withUnderRow: false` on tvOS).
            TvTitleTile(k, open, (if (i == landing && focus != null) Modifier.focusRequester(focus) else Modifier)
                                     .then(if (k.rowKey == wanted) Modifier.focusRequester(wantedFocus) else Modifier)
                                     .then(if (spot != null && i == spot.target) Modifier.focusRequester(spot.requester) else Modifier)
                                     .graphicsLayer { alpha = arrived.value * held.value },
                        withUnderRow = withUnderRow,
                        focusChanged = {
                            track.held = it
                            if (it) { recent = k.rowKey; track.heldId = k.rowKey; spot?.focused = i } else if (spot?.focused == i) spot?.focused = null
                        })
        }
        more()
        // A failed "load more" is not an end: without this the grid simply stopped, as if there were no more titles.
        if (moreShown) item(key = "nachladen", span = { GridItemSpan(maxLineSpan) }) {
            Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.Center) {
                TvButton(translated("Erneut versuchen"), focusChanged = { moreHeld = it }, perform = loadMore)
            }
        }
    }
    }
}

/** The first tile of the page that was added below [old]; null when none was. */
internal fun tvFirstNew(old: List<String>, new: List<String>): String? = if (old.isEmpty()) null else new.getOrNull(old.size)

/** Where the focus on "Erneut versuchen" goes: to the first new tile, or to the last one when the button goes without bringing any. */
internal fun tvAfterMore(old: List<String>, new: List<String>, shown: Boolean): String? = tvFirstNew(old, new) ?: if (shown) null else new.lastOrNull()

/** Where the focus starts in a list of its own (collections, playlists): on the row it left, else on the first. */
internal fun tvListStart(keys: List<String>, left: String?): Int = keys.indexOf(left).coerceAtLeast(0)

/** Remembers that the next page of a list did not come, for the lists whose state does not say it (tvOS `loadMoreFailed`). */
internal class TvMorePages(private val list: de.paulherter.swiftly.PagedTiles) {
    private var failedAt by mutableStateOf<Int?>(null)
    /** Stays true while it is asked again, so the button keeps its focus. */
    val failed: Boolean get() = list.stillMorePresent && failedAt == list.items.size
    suspend fun ask(load: suspend () -> Unit) {
        // A page that is already on its way answers for itself.
        if (list.fetching || list.reloading) { load(); return }
        val before = list.items.size
        load()
        failedAt = before.takeIf { list.items.size == before }
    }
}

/**
 * Seven fixed poster columns (tvOS 1.1: `GridItem(.fixed(posterWidth))`, gap 40): the grid is 7 x 104 + 6 x 20 dp wide and
 * left-aligned at the page edge, the free strip on the right is for the letter rail.
 */
private val PosterColumns = object : GridCells {
    override fun Density.calculateCrossAxisCellSizes(availableSize: Int, spacing: Int): List<Int> =
        List(TvTheme.gridColumns) { TvTheme.posterWidth.roundToPx() }
}

/** The symbol of a status page on its filled disc (tvOS `SwiftlyStatusPage`, pt / 2): 128 pt around, the symbol 56. Only the symbol breathes. */
@Composable
fun TvStatusDisc(symbol: Glyph, quiet: Boolean = false, breath: () -> Float = { 1f }) {
    Box(Modifier.size(64.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Theme.area), contentAlignment = Alignment.Center) {
        Symbol(symbol, 28.dp, Modifier.graphicsLayer { alpha = breath() }, color = if (quiet) Theme.fontQuiet else Theme.font)
    }
}

/**
 * Mirrors `Leerzustand` on tvOS: icon, title, hint, **and a way out**: on a remote a dead end is
 * worse than on a touchscreen (tvOS comment). Without `button` it stays a plain hint, as in
 * Watchlist and Search.
 */
@Composable
fun TvEmpty(headerLine: String, text: String, symbol: Glyph? = null, button: Pair<String, () -> Unit>? = null,
           /** For the initial focus when the button is the only target on the page. */
           buttonModifier: Modifier = Modifier,
           /** A second, quiet way out next to `button` (Apple's `EmptyState.quietButton`), e.g. "Schließen". */
           quietButton: Pair<String, () -> Unit>? = null,
           /** The distance above the symbol; `null` under a page's chips: centred in the zone below them (tvOS `.frame(height: 500)`). */
           top: androidx.compose.ui.unit.Dp? = null,
           /** "Trying right now": the symbol breathes and the buttons wait (dimmed, no action), like the phone's `EmptyState.loads`. */
           loads: Boolean = false,
           /** The server is away: the symbol rests quieter than on an empty page (tvOS `symbolIsQuiet`). */
           symbolQuiet: Boolean = false,
           /** The player's failed start keeps its bare, larger symbol (tvOS `startFailedVeil`); every page has the disc. */
           disc: Boolean = true) {
    val pulse = if (loads) LoadingPulse() else null
    Column(Modifier.fillMaxWidth().then(if (top != null) Modifier.padding(top = top) else Modifier.padding(top = TvTheme.statusGap).heightIn(min = TvTheme.statusZone)),
           horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = if (top != null) Arrangement.Top else Arrangement.Center) {
        symbol?.let {
            if (disc) { TvStatusDisc(it, quiet = symbolQuiet) { pulse?.value ?: 1f }; Spacer(Modifier.height(20.dp)) }
            else Symbol(it, 44.dp, Modifier.padding(bottom = 10.dp).graphicsLayer { alpha = pulse?.value ?: 1f }, color = Theme.fontVeryQuiet)
        }
        Text(headerLine, style = TvTheme.rail, color = Theme.fontText)
        if (text.isNotEmpty()) Text(text, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center,
             modifier = Modifier.padding(top = 8.dp).widthIn(max = if (disc) TvTheme.statusTextWidth else 480.dp))
        // A page's main button is the white-worded `.primary` in its large step, the second way out a quiet one under it.
        if (disc) Column(Modifier.padding(top = if (button != null || quietButton != null) 24.dp else 0.dp),
                         horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            button?.let { (title, perform) -> TvButton(title, modifier = buttonModifier, released = !loads, primary = true, perform = perform) }
            quietButton?.let { (title, perform) -> TvButton(title, height = TvTheme.playHeight, released = !loads, quiet = true, perform = perform) }
        } else Row(Modifier.padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            button?.let { (title, perform) -> TvButton(title, modifier = buttonModifier, released = !loads, perform = perform) }
            quietButton?.let { (title, perform) -> TvButton(title, released = !loads, perform = perform) }
        }
    }
}

/**
 * **One wording for "the server did not answer", not thirteen.** Mirrors `DisturbState` in
 * `Sources/tvOS/Style.swift`.
 *
 * Exactly the `TvEmpty` that Library, Home and Search already show, with the **server wording**
 * ("Server ist abgetaucht" / "<address> antwortet nicht. ..." / "Erneut versuchen"). Android TV
 * used to have its own component with its own wording here, and Library, Watchlist, Search and
 * Genre had none: a network error read as "nothing here".
 *
 * `address` is optional: on a Seerr page it was Jellyseerr that stayed silent, not the own
 * server, and the wrong address in the sentence would send the user looking in the wrong place.
 *
 * The icon is `CloudOff` instead of Apple's `externaldrive.badge.xmark`, since Android has no
 * external-drive symbol.
 */
@Composable
fun TvDisruption(app: SwiftlyApplication, cause: String?, address: String? = null, buttonModifier: Modifier = Modifier, top: androidx.compose.ui.unit.Dp? = null,
                retrying: Boolean = false, retry: (() -> Unit)? = null) {
    // The cause comes from the page's own state (`cause`: `homeFailure` or `failureWord`); a Seerr page (own `address`) keeps the plain wording.
    val failure = if (address == null) cause else null
    val (heading, sentence) = de.paulherter.swiftly.homeTrouble(address ?: app.serverAddress(), failure, if (address == null) app.activeServer() else null)
    val why = de.paulherter.swiftly.PageFailure.of(failure)
    if (why == de.paulherter.swiftly.PageFailure.Refused) androidx.compose.runtime.LaunchedEffect(failure) { app.revokedFromPage() }
    TvEmpty(heading, sentence,
           symbol = if (why.glyph == Glyph.Padlock) why.glyph else Glyph.ServerRoute,
           button = if (why.offersSignIn) translated("Neu anmelden") to { app.signInAgainFromPage() } else retry?.let { translated("Erneut versuchen") to it },
           quietButton = if (why.offersSignIn) retry?.let { translated("Erneut versuchen") to it } else null,
           buttonModifier = buttonModifier, top = top, loads = retrying, symbolQuiet = true)
}

/**
 * The same notice over rows that are already there (`DisturbNotice` on tvOS): the page keeps its stored rows and the server
 * does not answer. It stands in the header zone above the rows, left-aligned like the page, and the button waits while a retry
 * runs. Where there are no rows, [TvDisruption] is the whole page.
 */
@Composable
fun TvDisturbNotice(app: SwiftlyApplication, loads: Boolean, modifier: Modifier = Modifier, retry: () -> Unit) {
    val pulse = if (loads) LoadingPulse() else null
    val (heading, sentence) = de.paulherter.swiftly.homeTrouble(app.serverAddress(), null, app.activeServer())
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(TvSpec.noticeGap)) {
        Symbol(Glyph.ServerRoute, TvSpec.noticeSymbol, Modifier.graphicsLayer { alpha = pulse?.value ?: 1f }, color = Theme.fontVeryQuiet)
        Column {
            Text(heading, style = TvTheme.rail, color = Theme.fontText)
            Text(sentence, style = TvTheme.body,
                 color = Theme.fontQuiet, modifier = Modifier.padding(top = TvSpec.noticeGap).widthIn(max = TvSpec.messageWidth))
            TvButton(translated("Erneut versuchen"), modifier = Modifier.padding(top = TvSpec.noticeGap), released = !loads, perform = retry)
        }
    }
}

/**
 * Mirrors `LibraryView` on tvOS. **One row of capsules**: first the choice, the iPhone's title
 * menu ("Alle", "Sammlungen", a divider and the "Bibliotheken" heading, then the libraries via
 * `SectionOffering`, only from `isMenu`), then filter and sort as one capsule each with icon and
 * value, and only the count on the right. The capsule names the value ("Alle Filme", not just
 * "Filme" as on iPhone), since the top bar already says where one is.
 *
 * **No filter chips anymore** ("Alle · Angefangen · Merkliste · Ungesehen") and no "5 · sorted by"
 * on the right: on iPhone the filter is a button that names the value and opens a choice, and tvOS
 * adopted that. Each panel opens under its capsule (`TvCapsuleWithPanel`), not at the right edge.
 *
 * **For "Sammlungen" only the count**: that list needs neither filtering nor re-sorting. The grid
 * then shows the collections with "3 Filme" and, without an image of their own, the mosaic.
 */
@Composable
fun TvLibrary(app: SwiftlyApplication, art: String, filter: List<String>, open: (Destination) -> Unit) {
    val state = remember { app.libraries.getOrPut(art) { LibraryState(art, app.store) } }
    val run = rememberCoroutineScope()
    LaunchedEffect(state) { state.adopt(app.rk) }
    // One load per appearance: a pick of order or filter reloads inside the core's grid (`LibraryVm`).
    LaunchedEffect(state.adopted) { if (state.adopted) state.load(app.rk) }
    // A filter the panel no longer offers (the watchlist, switched off) falls back to "all".
    LaunchedEffect(filter) { if (app.rk.filterStatus(state.filter) !in filter) state.filterReset() }
    // The filter panel draws the core's rows (decades, languages, status); they are re-read whenever the value or the scope
    // changes, so the panel is current when it opens (the years and languages are fetched when it opens).
    LaunchedEffect(state.filter, state.choice) { state.sheetRead(filter) }
    de.paulherter.swiftly.WatchStateChange(app) { state.load(app.rk) }
    // The core's grid follows by itself, the cards of the collections are finished answers.
    LaunchedEffect(state) { de.paulherter.swiftly.followListsStale(app, { false }) { state.cardsRefresh(app.rk) } }
    de.paulherter.swiftly.AsksWhenServerSilent(app, state.silent && !state.listSelected) { state.load(app.rk, quiet = true) }
    de.paulherter.swiftly.AsksWhenServerSilent(app, state.moreSilent && !state.silent && !state.listSelected) { state.loadMore(app.rk) }
    val collections = state.listSelected
    val focus = firstFocus(!state.loads || collections)
    val lattice = rememberLazyGridState()
    // The soft shade under the tabs shows only once the grid has moved under them (tvOS `LibraryView`: `veilFrom`).
    val shadeFrom = with(LocalDensity.current) { TvTheme.veilFrom.roundToPx() }
    val spot = remember(state) { TvGridSpot() }
    val ride = tvTween<Float>(TV_SELECT_MS)
    val jumps = remember(state) { TvLetterJumps() }
    fun jump(letter: String, focusToo: Boolean) = jumps.start(run) {
        state.jumpTarget(app.rk, letter)?.let { tvGridTo(lattice, it, ride); if (focusToo) spot.take(it) }
    }
    TvShadesTabs(if (art == "movies") TvSection.Movies else TvSection.Series) {
        lattice.firstVisibleItemIndex > 0 || lattice.firstVisibleItemScrollOffset > shadeFrom
    }
    // Back from a collection or a playlist the focus stands on it again (tvOS `lastAtTitle`); another choice starts at the top.
    var lastList by rememberSaveable { mutableStateOf<String?>(null) }
    val listBack = remember(state.choice) { lastList }
    Box(Modifier.fillMaxSize()) {
        TvGrid(if (collections) emptyList() else state.items, { run.launch { state.loadMore(app.rk) } }, focus, open, paged = state,
                 loads = state.loads && !collections, withUnderRow = false, lattice = lattice, refilling = state.refilling, spot = spot,
                 moreFailed = !collections && state.stillMorePresent && state.loadMoreFailed, headerGap = TvTheme.listChipGap, header = {
            Column(Modifier.padding(top = TvTheme.listTop)) {
                // **A fixed height with and without capsules** (tvOS: `.frame(height: chipHeight)`): "Sammlungen"
                // has no filter and sort, and the row would shift on switching.
                Row(Modifier.height(TvTheme.chipHeight), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(TvTheme.chipRowGap)) {
                    // **The choice as a capsule, only when there is something to choose.** Library names come from
                    // the server and are shown as they are.
                    if (state.isMenu) {
                        TvCapsuleWithPanel(state.label(state.choice), null,
                                         state.offering.map { Choice(it.value, state.label(it.value)) },
                                         state.choice, categories = state.categories, fromFirst = true) { new ->
                            if (new != state.choice) {
                                lastList = null
                                state.select(new)
                                run.launch { state.load(app.rk) }
                            }
                        }
                        // Without a filter ("Sammlungen") the divider separates nothing and is dropped.
                        if (!collections) TvChipDivider()
                    }
                    // **Filter and sort as one capsule each with icon, like the two `ValuePill`s on iPhone**, no chip
                    // row anymore. Each names the value and expands the choice under itself; the selected row carries
                    // the accent.
                    if (!collections) {
                        val rows = state.sheetRows
                        TvCapsuleWithPanel(state.pill(app.rk), Glyph.Filter, rows?.entries.orEmpty(), "",
                                         categories = rows?.headings.orEmpty(), ticked = rows?.ticked, inactive = rows?.inactive.orEmpty(),
                                         onOpened = { run.launch { state.sheetOpened(filter) {} } }) { value ->
                            rows?.let { state.sheetPick(it, value) }
                        }
                        TvCapsuleWithPanel(Choices.text(Choices.sortings, state.sorting), Glyph.Sort,
                                         Choices.sortings, state.sorting, fromFirst = true) { state.sortingSet(it) }
                    }
                    Spacer(Modifier.weight(1f).widthIn(min = 20.dp))
                    // Only the count on the right, as on iPhone.
                    if (state.playlistsSelected) {
                        if (state.playlistList.isNotEmpty())
                            Text(translated("%lld Wiedergabelisten", state.playlistList.size), style = TvTheme.small, color = Theme.fontVeryQuiet)
                    } else if (collections) {
                        if (state.collectionList.isNotEmpty())
                            Text(translated("%lld Sammlungen", state.collectionList.size), style = TvTheme.small, color = Theme.fontVeryQuiet)
                    } else if (state.total > 0) {
                        Text(translated("%lld Titel", state.total), style = TvTheme.small, color = Theme.fontVeryQuiet)
                    }
                }
                if (collections) {
                    // The list is already in memory: "Sammlungen" only appears in the panel if there are any.
                } else if (de.paulherter.swiftly.AccountSwitchTransition.waits) {
                    // No error or empty state while switching accounts.
                } else if (state.disrupted) TvDisruption(app, cause = state.cause, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
                else if (!state.loads && state.items.isEmpty()) {
                    if (state.filter == "alle") TvEmpty(translated("Hier ist noch nichts"), translated("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf."),
                        symbol = Glyph.Tray, button = translated("Aktualisieren") to { run.launch { state.load(app.rk) } }, buttonModifier = Modifier.focusRequester(focus))
                    else TvEmpty(translated("Nichts gefunden"), translated("Unter diesem Filter liegt gerade nichts."),
                        symbol = Glyph.Filter, button = translated("Filter zurücksetzen") to { state.filterReset() }, buttonModifier = Modifier.focusRequester(focus))
                }
            }
        }, more = {
            val start = tvListStart((if (state.playlistsSelected) state.playlistList else state.collectionList).map { it.rowKey }, listBack)
            if (state.playlistsSelected) itemsIndexed(state.playlistList, key = { _, s -> "liste" + s.rowKey }) { i, s ->
                TvPlaylistTile(s, if (i == start) Modifier.focusRequester(focus) else Modifier, focusChanged = { if (it) lastList = s.rowKey }) {
                    open(playlistTarget(s.id, s.name, art))
                }
            } else if (collections) itemsIndexed(state.collectionList, key = { _, s -> "sammlung" + s.rowKey }) { i, s ->
                TvCollectionTile(app, s, art, if (i == start) Modifier.focusRequester(focus) else Modifier, focusChanged = { if (it) lastList = s.rowKey }) {
                    open(collectionTarget(s.id, s.name, art))
                }
            }
        })
        // **The letter strip in the right margin** where it means something (switched on, "By name", a
        // grid of titles). The grid's first item is the header, so tile i is item i + 1.
        if (app.settings.alphabet && !collections && state.letters.size > 1) {
            val current by remember(state) {
                // The focused tile's letter; without a focused tile the first one in view.
                derivedStateOf { state.letterAt(spot.focused ?: maxOf(0, lattice.firstVisibleItemIndex - 1)) }
            }
            TvAlphabetRail(state.letters, current,
                           Modifier.align(Alignment.TopEnd)
                               // tvOS: trailing -32 from the page edge, top at 330 - 5 pt, bottom 60 pt.
                               .padding(end = TvTheme.edgePage - 16.dp, top = 162.dp, bottom = 30.dp), toGrid = focus, choose = { jump(it, true) }) { jump(it, false) }
        }
    }
}

/**
 * Mirrors a capsule with `CapsuleStyle` plus `.tafel(unter:)` and `Handlungstafel(selected:)` from
 * `LibraryView` on tvOS: **the panel hangs under its trigger**, at its left edge, 8 dp below
 * (`Handlungstafel.padding` 16 -> 8), 310 wide (620 -> 310). If it would run off the right, it aligns
 * to the trigger's right edge (`Handlungstafel.left`).
 *
 * Rows as in the action panel: an empty circle in front, a filled check mark on the selected one,
 * **in the accent**. A shape step alone does not survive three meters (tvOS comment on `selected`).
 * Background `erhoeht`, no padding around the rows, no header, the page is not dimmed.
 *
 * **Focus**: on opening to the current choice (first row if none), after selection or back to the capsule again. While open
 * it stays inside, the same mechanism as `TvMoreButton`.
 */
@OptIn(ExperimentalComposeUiApi::class, androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
internal fun TvCapsuleWithPanel(text: String, symbol: Glyph?, entries: List<Choice>, selected: String,
                             categories: Map<String, String> = emptyMap(),
                             /** Several rows ticked at once (the filter panel); then `selected` is ignored. */
                             ticked: Set<String>? = null,
                             /** Rows that show but do nothing (the filter panel's "loading" line). */
                             inactive: Set<String> = emptySet(),
                             /** The panel is about to open. */
                             onOpened: () -> Unit = {},
                             /** The trigger is the season title (`TvSeasonTitle`) instead of a pill; [canFocus] as there. */
                             seasonTitle: Boolean = false, canFocus: Boolean = true,
                             /** The action panel (310 dp) with a circle before each row, filled on the chosen one (tvOS: watchlist, Seerr seasons). */
                             circles: Boolean = false,
                             /** The focus starts on the first row, not on the current choice (tvOS `panelStart` of the library). */
                             fromFirst: Boolean = false,
                             /** The trigger's own requester, so a row below can send Up to it. */
                             capsule: FocusRequester = remember { FocusRequester() }, select: (String) -> Unit) {
    val menu = rememberTvMenuFade(TV_SELECT_MS)
    val opened = menu.opened
    // `exit = Cancel` also blocks programmatic `requestFocus` to the outside; `sharing` opens the
    // exit exactly for the way back to the capsule.
    val sharing = remember { booleanArrayOf(false) }
    fun close() {
        if (!menu.opened) return
        sharing[0] = true
        runCatching { capsule.requestFocus() }
        menu.close()
    }
    val margin = with(LocalDensity.current) { TvTheme.edgePage.roundToPx() }
    val padding = with(LocalDensity.current) { TvTheme.panelGap.roundToPx() }
    // What is left under the trigger down to the title-safe edge: a longer list scrolls inside it (tvOS `panelRoom`).
    var room by remember { mutableIntStateOf(0) }
    Box(Modifier.onGloballyPositioned {
        val bounds = it.boundsInRoot()
        TvBarDown.register(capsule, bounds)
        room = it.findRootCoordinates().size.height - bounds.bottom.toInt()
    }) {
        DisposableEffect(capsule) { onDispose { TvBarDown.unregister(capsule) } }
        val toggle = { if (menu.opened) close() else { sharing[0] = false; onOpened(); menu.open() } }
        if (seasonTitle) TvSeasonTitle(text, Modifier.focusRequester(capsule), active = opened, canFocus = canFocus || opened, perform = toggle)
        else TvCapsule(text, Modifier.focusRequester(capsule), symbol = symbol, active = opened, perform = toggle)
        if (menu.present) {
            // While it fades out, Back is swallowed: it must not leave the page.
            BackHandler(onBack = { close() })
            val first = remember { FocusRequester() }
            // Opens on the current choice (the first row when none is chosen or several are ticked).
            val start = if (ticked == null && !fromFirst) entries.indexOfFirst { it.value == selected }.coerceAtLeast(0) else 0
            LaunchedEffect(opened) { if (opened) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } } }
            val status = remember(margin, padding) {
                object : PopupPositionProvider {
                    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize,
                                                   layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
                        val width = popupContentSize.width
                        val left = if (anchorBounds.left + width <= windowSize.width - margin) anchorBounds.left
                                    else anchorBounds.right - width
                        return IntOffset(left.coerceIn(margin, maxOf(margin, windowSize.width - margin - width)),
                                         anchorBounds.bottom + padding)
                    }
                }
            }
            // **`focusable = true`: the panel is a window of its own** and only then receives keys. With
            // `false`, focus was on its first row but every direction key went to the window below: focus
            // jumped into the grid and nothing in the panel was selectable. Back closes it via
            // `onDismissRequest`. Fading out it takes no key any more: they belong to the page again.
            Popup(popupPositionProvider = status, onDismissRequest = { close() },
                  properties = PopupProperties(focusable = opened)) {
                // A page of sections switches the scrolling to the focus off (`TvSectionPage`), and the panel would inherit that: a list
                // longer than the panel has to follow the focus.
                CompositionLocalProvider(LocalWithinPanel provides true, de.paulherter.swiftly.design.LocalFocusHold provides !opened,
                                         LocalBringIntoViewSpec provides TvRailsBringIntoView) {
                    val most = with(LocalDensity.current) { room.toDp() } - TvTheme.panelGap - TvTheme.edgeTop
                    Column(Modifier.graphicsLayer { alpha = menu.alpha.value }.width(if (circles) TvTheme.panelWidth else TvTheme.panelMenuWidth).tvMenuGlass(smoothRoundedShape(TvTheme.cornerCard))
                            .heightIn(max = most.coerceAtLeast(TvTheme.menuRowHeight * 3)).verticalScroll(rememberScrollState()).padding(TvTheme.panelInset)
                            // The panel's window gives its first row the focus when it gets it itself, sometimes only after the request
                            // above: every way in leads to the current choice.
                            .focusProperties { enter = { first }; exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }
                            .focusGroup()) {
                        entries.forEachIndexed { i, e ->
                            categories[e.value]?.let { over ->
                                TvPanelCategory(over)
                            }
                            val an = if (ticked != null) e.value in ticked else e.value == selected
                            TvMenuRow(e.text, check = if (circles) null else an, symbol = if (!circles) null else if (an) Glyph.CheckmarkCircleFilled else Glyph.Ring,
                                    modifier = (if (i == start) Modifier.focusRequester(first) else Modifier)
                                        .semantics { this.selected = an }) {
                                if (menu.opened && e.value !in inactive) {
                                    close()
                                    select(e.value)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** The line between the choice and the controls of a chip row (tvOS `SwiftlyChipDividerTV`). */
@Composable
internal fun TvChipDivider() = Box(Modifier.size(1.dp, TvTheme.chipDividerHeight).background(Theme.line))

/** The heading of a part of a panel (tvOS `ActionPanel.category`): the hairline, below it the words in capitals, both on the edge of the row text. */
@Composable
internal fun TvPanelCategory(over: String) {
    Box(Modifier.padding(horizontal = TvTheme.rowInner).fillMaxWidth().height(tvDp(1f)).background(Theme.line))
    Text(over.uppercase(), style = Theme.group, color = de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color,
         modifier = Modifier.padding(start = TvTheme.rowInner, end = TvTheme.rowInner, top = 12.dp, bottom = 4.dp))
}

/** How long a selection panel takes to appear and to go (tvOS motion role `select`). */
internal const val TV_SELECT_MS = 200

/** A menu at its trigger: [opened] while it takes the keys, [present] while it is drawn, so also while it fades out. */
@Stable
internal class TvMenuFade {
    var opened by mutableStateOf(false); private set
    var present by mutableStateOf(false); private set
    val alpha = androidx.compose.animation.core.Animatable(0f)
    fun open() { opened = true; present = true; TvMenuVeil.menu = this }
    fun close() { opened = false }
    fun gone() { if (!opened) { present = false; TvMenuVeil.leaves(this) } }
}

/** The menu that stands open, or fades out: `TvMain` darkens the page behind it by the menu's own presence. */
internal object TvMenuVeil {
    var menu by mutableStateOf<TvMenuFade?>(null)
    fun leaves(m: TvMenuFade) { if (menu === m) menu = null }
}

/** Fades the menu in and out in [ms]; opened again on its way out it comes back from where it is. */
@Composable
internal fun rememberTvMenuFade(ms: Int): TvMenuFade {
    val menu = remember { TvMenuFade() }
    DisposableEffect(menu) { onDispose { TvMenuVeil.leaves(menu) } }
    val fade = tvTween<Float>(ms)
    LaunchedEffect(menu.opened) {
        if (!menu.present) return@LaunchedEffect
        menu.alpha.animateTo(if (menu.opened) 1f else 0f, fade)
        menu.gone()
    }
    return menu
}

/** Mirrors `WatchlistView` on tvOS: a section of its own, because the TV has no downloads. */
@Composable
fun TvWatchlist(app: SwiftlyApplication, open: (Destination) -> Unit,
                /** The section itself, under the tabs; false for the page of the same name. */
                underTabs: Boolean = false) {
    val state = app.watchlist
    val run = rememberCoroutineScope()
    val genres = remember { selectionRead(KernRules.savedGenres()) }
    LaunchedEffect(state.genre, state.sorting) { state.load(app.rk) }
    de.paulherter.swiftly.WatchStateChange(app) { state.load(app.rk) }
    val focus = firstFocus(!state.loads)
    val lattice = rememberLazyGridState()
    // The shade under the tabs from the same distance as on Filme and Serien (tvOS `shadesTabs`).
    val shadeFrom = with(LocalDensity.current) { TvTheme.veilFrom.roundToPx() }
    TvShadesTabs(if (underTabs) TvSection.Watchlist else null) { lattice.firstVisibleItemIndex > 0 || lattice.firstVisibleItemScrollOffset > shadeFrom }
    TvGrid(state.items, { run.launch { state.loadMore(app.rk) } }, focus, open, paged = state, loads = state.loads, withUnderRow = false, lattice = lattice, headerGap = TvTheme.listChipGap, header = {
        Column(Modifier.padding(top = TvTheme.listTop)) {
            // Built as on Filme and Serien (tvOS `WatchlistView.chipRail`): the kind as a capsule with its menu, the rule,
            // then sorting with its glyph, left; only the count on the right.
            Row(Modifier.height(TvTheme.chipHeight), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.chipRowGap)) {
                TvCapsuleWithPanel(genres.firstOrNull { it.value == state.genre }?.text ?: genres.firstOrNull()?.text.orEmpty(), null,
                                   genres.map { Choice(it.value, it.text) }, state.genre, circles = true, fromFirst = true) { state.genreSet(it) }
                TvChipDivider()
                TvCapsuleWithPanel(Choices.text(Choices.sortings, state.sorting), Glyph.Sort,
                                   Choices.sortings, state.sorting, circles = true, fromFirst = true) { state.sortingSet(it) }
                Spacer(Modifier.weight(1f).widthIn(min = 20.dp))
                if (state.total > 0) Text(translated("%lld Titel", state.total), style = TvTheme.small, color = Theme.fontVeryQuiet)
            }
            if (de.paulherter.swiftly.AccountSwitchTransition.waits) { /* No error or empty state while switching accounts. */ }
            else if (state.disrupted) TvDisruption(app, cause = state.cause, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
            else if (!state.loads && state.items.isEmpty()) {
                TvEmpty(translated("Noch nichts gemerkt"),
                    translated("Auf jeder Film- und Serienseite steht „Merkliste“ in der Knopfreihe. Was du dort auswählst, sammelt sich hier."),
                    symbol = Glyph.BookmarkFilled, button = translated("Aktualisieren") to { run.launch { state.load(app.rk) } }, buttonModifier = Modifier.focusRequester(focus))
            }
        }
    })
}
