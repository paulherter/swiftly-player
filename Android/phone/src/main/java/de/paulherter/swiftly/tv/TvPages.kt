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
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray

/** Set the first focus once the page exists; without focus the TV accepts no input. */
@Composable
fun firstFocus(ready: Boolean = true): FocusRequester {
    val f = remember { FocusRequester() }
    // Focus goes to the page in the frame after it first appeared complete, not 60 ms later: a Select pressed right after the
    // page opened (a script, a quick thumb) landed on nothing and did nothing, only the second press worked. Only when the target
    // is not attached yet (a lazily built page) it waits the double deadline and tries again.
    LaunchedEffect(ready) {
        if (!ready) return@LaunchedEffect
        androidx.compose.runtime.withFrameNanos { }
        if (runCatching { f.requestFocus(); true }.getOrDefault(false)) return@LaunchedEffect
        delay(2 * TvTheme.focusDeadline); runCatching { f.requestFocus() }
    }
    return f
}

/**
 * Mirrors the grid of `LibraryView`: **seven columns**, 104 dp wide with a 25 dp gap
 * (7 x 208 + 6 x 50 + 2 x 80 = 1916 points on tvOS). Header as a full row above the grid.
 *
 * **Load more from the third-to-last row** (`gridColumns * 3`), as on tvOS, so more content
 * is there before focus reaches the bottom.
 *
 * `loads`: while nothing is there yet, placeholder tiles show instead of an empty grid
 * (counterpart of `GridPlaceholder` on tvOS).
 */
@Composable
fun TvGrid(tiles: List<GridTile>, loadMore: () -> Unit = {}, focus: FocusRequester? = null,
             open: (Destination) -> Unit, loads: Boolean = false, placeholderRails: Int = 2,
             withUnderRow: Boolean = true,
             /** Passed in where the page scrolls the grid itself (the letter strip). */
             lattice: androidx.compose.foundation.lazy.grid.LazyGridState = rememberLazyGridState(),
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
    val ids = tiles.map { it.id }
    val plan = remember(ids) { (if (track.held) idAfterReload(track.heldId, track.ids, ids) else null).also { track.ids = ids } }
    var wanted by remember { mutableStateOf<String?>(null) }
    val wantedFocus = remember { FocusRequester() }
    LaunchedEffect(ids) {
        val id = plan ?: return@LaunchedEffect
        wanted = id
        for (frame in 0 until 30) {
            withFrameNanos { }
            if (track.held && track.heldId == id) break
            if (runCatching { wantedFocus.requestFocus() }.isSuccess) break
        }
    }
    val focusIndex = comeBack?.let { id -> tiles.indexOfFirst { it.id == id } }?.takeIf { it >= 0 } ?: 0
    // The tile Left from the letter rail lands on: the one focused last when it is in view, else the first in view
    // (the requester must sit on a composed tile, or Left is swallowed).
    val landing by remember(tiles) {
        derivedStateOf {
            val seen = lattice.layoutInfo.visibleItemsInfo.map { it.index - 1 }.filter { it in tiles.indices }
            if (focusIndex in seen || seen.isEmpty()) focusIndex else seen.first()
        }
    }
    val end by remember { derivedStateOf { (lattice.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0) >= lattice.layoutInfo.totalItemsCount - TvTheme.gridColumns * 3 } }
    LaunchedEffect(end, tiles.size) { if (end && tiles.isNotEmpty()) loadMore() }
    // **The look's glow behind the page** (`.lookGlow()` on tvOS): from the screen's top edge, moving
    // up with the content (read while drawing, so scrolling never recomposes).
    val glowApp = LocalContext.current.applicationContext as SwiftlyApplication
    val glowDensity = LocalDensity.current.density
    Box(Modifier.fillMaxSize()) {
    TvGlow(glowApp, scrolled = {
        if (lattice.firstVisibleItemIndex > 0) TV_GLOW_SCROLL_MAX else lattice.firstVisibleItemScrollOffset / glowDensity
    }, image = tiles.firstOrNull()?.poster ?: tvStartGlowImage(glowApp))
    LazyVerticalGrid(PosterColumns, state = lattice, modifier = Modifier.fillMaxSize(),
                     contentPadding = PaddingValues(start = TvTheme.edgePage, end = TvTheme.edgePage, bottom = 40.dp),
                     horizontalArrangement = Arrangement.spacedBy(TvTheme.gridColumn),
                     verticalArrangement = Arrangement.spacedBy(TvTheme.latticeRow)) {
        // The row gap is the design's 58 pt *below the caption*; the chip row sits 48 pt above the grid, so the
        // header gives back the difference.
        item(span = { GridItemSpan(maxLineSpan) }) {
            Box(Modifier.layout { measurable, constraints ->
                val placeable = measurable.measure(constraints)
                val trim = (TvTheme.latticeRow - TvTheme.capsuleRailPadding).roundToPx().coerceAtLeast(0)
                layout(placeable.width, placeable.height - trim) { placeable.place(0, 0) }
            }) { header() }
        }
        if (loads && tiles.isEmpty()) {
            items(TvTheme.gridColumns * placeholderRails) { TvTilePlaceholder() }
        } else {
            items(tiles.size, key = { tiles[it].id }) { i ->
                val k = tiles[i]
                // **No year under the title in Library/Watchlist** (`withUnderRow: false` on tvOS). Search keeps
                // it, where it reads "Series · 2008" instead of a year.
                val menu = de.paulherter.swiftly.LocalTileMenu.current
                // The progress on every portrait tile (tvOS `LibraryView`: `progress: playedPercentage`).
                TvTile(k.poster, k.title, if (withUnderRow) k.subline else null, progress = k.progress,
                         mark = k.mark, markCount = k.markCount,
                         lengthy = menu?.let { m -> { m(de.paulherter.swiftly.TileMenuRequest(k.id, k.title, k.type, k.poster, false, k.subline)) } },
                         modifier = (if (i == landing && focus != null) Modifier.focusRequester(focus) else Modifier)
                             .then(if (k.id == wanted) Modifier.focusRequester(wantedFocus) else Modifier),
                         focusChanged = { track.held = it; if (it) { recent = k.id; track.heldId = k.id } }) {
                    open(Destination(k.id, k.title, k.type))
                }
            }
        }
        more()
    }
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

/** Mirrors `TilePlaceholder` on tvOS: poster size, below it two breathing lines. */
@Composable
internal fun TvTilePlaceholder() {
    Column(Modifier.width(TvTheme.posterWidth)) {
        LoadField(Modifier.size(TvTheme.posterWidth, TvTheme.posterHeight), TvTheme.cornerTile)
        LoadField(Modifier.fillMaxWidth().height(11.dp).padding(top = 9.dp), 3.dp)
        LoadField(Modifier.size(42.dp, 9.dp).padding(top = 5.dp), 3.dp)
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
           /** The distance above the symbol; the search page sits higher than a full page. */
           top: androidx.compose.ui.unit.Dp = 80.dp,
           /** "Trying right now": the symbol breathes and the buttons wait (dimmed, no action), like the phone's `EmptyState.loads`. */
           loads: Boolean = false) {
    val pulse = if (loads) LoadingPulse() else null
    Column(Modifier.fillMaxWidth().padding(top = top), horizontalAlignment = Alignment.CenterHorizontally) {
        symbol?.let {
            // **44, not 38**: tvOS uses 88, here half. It was the only number in the file next to the scale.
            // No circle around it: the phone's empty state has one, tvOS omits it, and that stays.
            Symbol(it, 44.dp, Modifier.padding(bottom = 10.dp).graphicsLayer { alpha = pulse?.value ?: 1f }, color = Theme.fontVeryQuiet)
        }
        Text(headerLine, style = TvTheme.rail, color = Theme.font)
        Text(text, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center,
             modifier = Modifier.padding(top = 8.dp).widthIn(max = 480.dp))
        if (quietButton == null) button?.let { (title, perform) ->
            TvButton(title, modifier = Modifier.padding(top = 16.dp).then(buttonModifier), released = !loads, perform = perform)
        } else Row(Modifier.padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            button?.let { (title, perform) -> TvButton(title, modifier = buttonModifier, released = !loads, perform = perform) }
            TvButton(quietButton.first, released = !loads, perform = quietButton.second)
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
fun TvDisruption(app: SwiftlyApplication, address: String? = null, buttonModifier: Modifier = Modifier, top: androidx.compose.ui.unit.Dp = 80.dp,
                retrying: Boolean = false, cause: String? = null, retry: (() -> Unit)? = null) {
    // The cause comes from the page's own state (`cause`, e.g. `homeFailure`) or the core (`RustKern.lastFailure`); a Seerr page (own `address`) keeps the plain wording.
    val failure = if (address == null) de.paulherter.swiftly.pageFailureCause(cause, app.rk.lastFailure) else null
    val (heading, sentence) = de.paulherter.swiftly.homeTrouble(address ?: app.serverAddress(), failure)
    val why = de.paulherter.swiftly.PageFailure.of(failure)
    if (why == de.paulherter.swiftly.PageFailure.Refused) androidx.compose.runtime.LaunchedEffect(failure) { app.revokedFromPage() }
    TvEmpty(heading, sentence,
           symbol = if (why.offersSignIn) why.glyph else Glyph.ServerRoute,
           button = if (why.offersSignIn) translated("Neu anmelden") to { app.signInAgainFromPage() } else retry?.let { translated("Erneut versuchen") to it },
           quietButton = if (why.offersSignIn) retry?.let { translated("Erneut versuchen") to it } else null,
           buttonModifier = buttonModifier, top = top, loads = retrying)
}

/**
 * The same notice over rows that are already there (`DisturbNotice` on tvOS): the page keeps its stored rows and the server
 * does not answer. It stands in the header zone above the rows, left-aligned like the page, and the button waits while a retry
 * runs. Where there are no rows, [TvDisruption] is the whole page.
 */
@Composable
fun TvDisturbNotice(app: SwiftlyApplication, loads: Boolean, modifier: Modifier = Modifier, retry: () -> Unit) {
    val pulse = if (loads) LoadingPulse() else null
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(TvSpec.noticeGap)) {
        Symbol(Glyph.ServerRoute, TvSpec.noticeSymbol, Modifier.graphicsLayer { alpha = pulse?.value ?: 1f }, color = Theme.fontVeryQuiet)
        Column {
            Text(translated("Server ist abgetaucht"), style = TvTheme.rail, color = Theme.font)
            Text(translated("%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?", app.serverAddress()), style = TvTheme.body,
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
    val collections = state.listSelected
    val focus = firstFocus(!state.loads || collections)
    val lattice = rememberLazyGridState()
    // The soft shade under the tabs shows only once the grid has moved under them (tvOS: contentOffset.y > 40 pt).
    LaunchedEffect(lattice) {
        snapshotFlow { lattice.firstVisibleItemIndex > 0 || lattice.firstVisibleItemScrollOffset > 20 * 2 }
            .collect { TvLibraryScroll.scrolled = it }
    }
    DisposableEffect(Unit) { onDispose { TvLibraryScroll.scrolled = false } }
    Box(Modifier.fillMaxSize()) {
        TvGrid(if (collections) emptyList() else state.items, { run.launch { state.loadMore(app.rk) } }, focus, open,
                 loads = state.loads && !collections, withUnderRow = false, lattice = lattice, header = {
            Column(Modifier.padding(top = headerBottom + 14.dp)) {
                // **A fixed height with and without capsules** (tvOS: `.frame(height: chipHeight)`): "Sammlungen"
                // has no filter and sort, and the row would shift on switching.
                Row(Modifier.height(TvTheme.chipHeight), verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    // **The choice as a capsule, only when there is something to choose.** Library names come from
                    // the server and are shown as they are.
                    if (state.isMenu) {
                        TvCapsuleWithPanel(state.label(state.choice), null,
                                         state.offering.map { Choice(it.value, state.label(it.value)) },
                                         state.choice, categories = state.categories) { new ->
                            if (new != state.choice) {
                                state.select(new)
                                run.launch { state.load(app.rk) }
                            }
                        }
                        // Vertical divider, 2 x 60 % of the chip height on tvOS. Without a filter ("Sammlungen") it
                        // separates nothing and is dropped.
                        if (!collections) Box(Modifier.size(1.dp, TvTheme.chipHeight * 0.6f).background(Theme.margin))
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
                                         Choices.sortings, state.sorting) { state.sortingSet(it) }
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
                } else if (state.disrupted) TvDisruption(app, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
                else if (!state.loads && state.items.isEmpty()) {
                    if (state.filter == "alle") TvEmpty(translated("Hier ist noch nichts"), translated("Sobald in dieser Bibliothek etwas liegt, taucht es hier auf."),
                        symbol = Glyph.Store, button = translated("Aktualisieren") to { run.launch { state.load(app.rk) } }, buttonModifier = Modifier.focusRequester(focus))
                    else TvEmpty(translated("Nichts gefunden"), translated("Unter diesem Filter liegt gerade nichts."),
                        symbol = Glyph.Filter, button = translated("Filter zurücksetzen") to { state.filterReset() }, buttonModifier = Modifier.focusRequester(focus))
                }
            }
        }, more = {
            if (state.playlistsSelected) items(state.playlistList.size, key = { "liste" + state.playlistList[it].rowKey }) { i ->
                val s = state.playlistList[i]
                TvPlaylistTile(s, if (i == 0) Modifier.focusRequester(focus) else Modifier) {
                    open(playlistTarget(s.id, s.name, art))
                }
            } else if (collections) items(state.collectionList.size, key = { "sammlung" + state.collectionList[it].rowKey }) { i ->
                val s = state.collectionList[i]
                TvCollectionTile(app, s, art, if (i == 0) Modifier.focusRequester(focus) else Modifier) {
                    open(collectionTarget(s.id, s.name, art))
                }
            }
        })
        // **The letter strip in the right margin** where it means something (switched on, "By name", a
        // grid of titles). The grid's first item is the header, so tile i is item i + 1.
        if (app.settings.alphabet && !collections && state.letters.size > 1) {
            val current by remember(state) {
                derivedStateOf { state.letterAt(maxOf(0, lattice.firstVisibleItemIndex - 1)) }
            }
            TvAlphabetRail(state.letters, current,
                           Modifier.align(Alignment.TopEnd)
                               // tvOS: trailing -32 from the page edge, top at 330 - 5 pt, bottom 60 pt.
                               .padding(end = TvTheme.edgePage - 16.dp, top = 162.dp, bottom = 30.dp), toGrid = focus) { letter ->
                run.launch { state.jumpTarget(app.rk, letter)?.let { lattice.animateScrollToItem(it + 1) } }
            }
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
@OptIn(ExperimentalComposeUiApi::class)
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
                             /** The trigger's own requester, so a row below can send Up to it. */
                             capsule: FocusRequester = remember { FocusRequester() }, select: (String) -> Unit) {
    var opened by remember { mutableStateOf(false) }
    // `exit = Cancel` also blocks programmatic `requestFocus` to the outside; `sharing` opens the
    // exit exactly for the way back to the capsule.
    val sharing = remember { booleanArrayOf(false) }
    fun close() {
        sharing[0] = true
        runCatching { capsule.requestFocus() }
        opened = false
    }
    val margin = with(LocalDensity.current) { TvTheme.edgePage.roundToPx() }
    val padding = with(LocalDensity.current) { 8.dp.roundToPx() }
    Box {
        val toggle = { if (opened) close() else { sharing[0] = false; onOpened(); opened = true } }
        if (seasonTitle) TvSeasonTitle(text, Modifier.focusRequester(capsule), active = opened, canFocus = canFocus || opened, perform = toggle)
        else TvCapsule(text, Modifier.focusRequester(capsule), symbol = symbol, active = opened, perform = toggle)
        if (opened) {
            BackHandler(onBack = { close() })
            val first = remember { FocusRequester() }
            // Opens on the current choice (the first row when none is chosen or several are ticked).
            val start = if (ticked == null) entries.indexOfFirst { it.value == selected }.coerceAtLeast(0) else 0
            LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } }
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
            // `onDismissRequest`.
            Popup(popupPositionProvider = status, onDismissRequest = { close() },
                  properties = PopupProperties(focusable = true)) {
                CompositionLocalProvider(LocalWithinPanel provides true) {
                    // Design menu: #303030, r24, pad 10, selection menus 420 wide (pt / 2 here).
                    Column(Modifier.width(210.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.raised)
                            .heightIn(max = 420.dp).verticalScroll(rememberScrollState()).padding(5.dp)
                            .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }
                            .focusGroup()) {
                        entries.forEachIndexed { i, e ->
                            categories[e.value]?.let { over ->
                                // The `Handlungstafel` heading: divider, below it the heading in capitals, inset like the row
                                // text.
                                Box(Modifier.padding(horizontal = 16.dp).fillMaxWidth().height(1.dp).background(Theme.line))
                                Text(over.uppercase(), style = Theme.group, color = Theme.fontVeryQuiet,
                                     modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp))
                            }
                            val an = if (ticked != null) e.value in ticked else e.value == selected
                            TvMenuRow(e.text, check = an, selected = an,
                                    modifier = (if (i == start) Modifier.focusRequester(first) else Modifier)
                                        .semantics { this.selected = an }) {
                                if (e.value !in inactive) {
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

/** Mirrors `WatchlistView` on tvOS: a section of its own, because the TV has no downloads. */
@Composable
fun TvWatchlist(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val state = app.watchlist
    val run = rememberCoroutineScope()
    val genres = remember { selectionRead(KernRules.savedGenres()) }
    LaunchedEffect(state.genre, state.sorting) { state.load(app.rk) }
    de.paulherter.swiftly.WatchStateChange(app) { state.load(app.rk) }
    val focus = firstFocus(!state.loads)
    TvGrid(state.items, { run.launch { state.loadMore(app.rk) } }, focus, open, loads = state.loads, withUnderRow = false, header = {
        Column(Modifier.padding(top = headerBottom + 14.dp)) {
            // Built as on Filme and Serien (tvOS `WatchlistView.chipRail`): the kind as a capsule with its menu, the rule,
            // then sorting with its glyph, left; only the count on the right.
            Row(Modifier.height(TvTheme.chipHeight), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                TvCapsuleWithPanel(genres.firstOrNull { it.value == state.genre }?.text ?: genres.firstOrNull()?.text.orEmpty(), null,
                                   genres.map { Choice(it.value, it.text) }, state.genre) { state.genreSet(it) }
                Box(Modifier.size(1.dp, TvTheme.chipHeight * 0.6f).background(Theme.margin))
                TvCapsuleWithPanel(Choices.text(Choices.sortings, state.sorting), Glyph.Sort,
                                   Choices.sortings, state.sorting) { state.sortingSet(it) }
                Spacer(Modifier.weight(1f).widthIn(min = 20.dp))
                if (state.total > 0) Text(translated("%lld Titel", state.total), style = TvTheme.small, color = Theme.fontVeryQuiet)
            }
            // No way-out button here, unlike in Library: tvOS' `WatchlistView.empty` has none either. There is
            // nothing to refresh or reset, only the hint where to add titles.
            if (de.paulherter.swiftly.AccountSwitchTransition.waits) { /* No error or empty state while switching accounts. */ }
            else if (state.disrupted) TvDisruption(app, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
            else if (!state.loads && state.items.isEmpty()) {
                TvEmpty(translated("Noch nichts gemerkt"),
                    translated("Auf jeder Film- und Serienseite steht „Merkliste“ in der Knopfreihe. Was du dort auswählst, sammelt sich hier."),
                    symbol = Glyph.BookmarkFilled)
            }
        }
    })
}
