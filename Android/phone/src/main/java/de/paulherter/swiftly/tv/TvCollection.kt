package de.paulherter.swiftly.tv

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.launch

// MARK: Collections on TV (mirrors `LibraryView.swift`, `TitleRails.swift` on tvOS)

/**
 * A collection's tile in the grid: `TileContent` with `subline` ("3 films") and `substitute`:
 * without its own image, the mosaic of the first posters (`Sammlungsmosaik`, posters at half
 * tile size as on tvOS).
 */
@Composable
fun TvCollectionTile(app: SwiftlyApplication, s: CollectionTile, art: String, modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    TvTile(s.poster, s.name, collectionCount(art, s.count), modifier = modifier, focusChanged = focusChanged,
             substitute = if (s.poster == null) ({
                 CollectionMosaic(app, s.id, art, 300, Modifier.fillMaxSize(), corner = TvTheme.cornerTile, symbolText = false)
             }) else null, perform = perform)
}

/**
 * Mirrors `LibraryView(collection:)` on tvOS. **The collection page is a library page**, as on
 * the phone: name, filter and sort order, grid; sorted by year ascending, none of it remembered.
 * The name sits above, so the page starts like the genre page.
 */
@Composable
fun TvCollection(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    val state = remember(target.id, target.role) { CollectionState(target.id, target.role) }
    val run = rememberCoroutineScope()
    LaunchedEffect(state, state.sorting, state.filter) { state.load(app.rk) }
    de.paulherter.swiftly.WatchStateChange(app) { state.load(app.rk) }
    LaunchedEffect(state) { de.paulherter.swiftly.followListsStale(app, { state.running > 0 }) { state.load(app.rk) } }
    val focus = firstFocus(!state.loads)
    val pages = remember(state) { TvMorePages(state) }
    val lattice = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
    val spot = remember(state) { TvGridSpot() }
    val ride = tvTween<Float>(TV_SELECT_MS)
    val jumps = remember(state) { TvLetterJumps() }
    fun jump(letter: String, focusToo: Boolean) = jumps.start(run) {
        state.jumpTarget(app.rk, letter)?.let { tvGridTo(lattice, it, ride); if (focusToo) spot.take(it) }
    }
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        TvGrid(state.items, { run.launch { pages.ask { state.loadMore(app.rk) } } }, focus, open, paged = state, loads = state.loads, withUnderRow = false,
                 lattice = lattice, spot = spot, moreFailed = pages.failed, header = {
            Column(Modifier.padding(bottom = 10.dp)) {
                // The name comes from the server and is not translated, like the genre page title.
                Text(target.name, style = TvTheme.rail, color = Theme.fontText, maxLines = 1,
                     modifier = Modifier.padding(top = 48.dp, bottom = tvDp(48f)))
                // The library's row: filter and order as one capsule each, only the count on the right (tvOS `LibraryView.chipRail`).
                Row(Modifier.height(TvTheme.chipHeight), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                    TvCapsuleWithPanel(Choices.text(Choices.filter, state.filter), Glyph.Filter, state.filterSelection.map { Choice(it, Choices.text(Choices.filter, it)) },
                                       state.filter, fromFirst = true) { state.filter = it }
                    TvCapsuleWithPanel(Choices.text(Choices.sortings, state.sorting), Glyph.Sort, Choices.sortings, state.sorting, fromFirst = true) { state.sorting = it }
                    Spacer(Modifier.weight(1f).widthIn(min = 20.dp))
                    if (state.total > 0) Text(translated("%lld Titel", state.total), style = TvTheme.small, color = Theme.fontVeryQuiet)
                }
                if (state.disrupted) TvDisruption(app, cause = state.cause, buttonModifier = Modifier.focusRequester(focus), retry = { run.launch { state.load(app.rk) } })
                else if (!state.loads && state.items.isEmpty()) {
                    if (state.filter == "alle") TvEmpty(translated("Hier ist noch nichts"), translated("Sobald in dieser Sammlung etwas liegt, taucht es hier auf."),
                        symbol = Glyph.Tray, button = translated("Aktualisieren") to { run.launch { state.load(app.rk) } }, buttonModifier = Modifier.focusRequester(focus))
                    else TvEmpty(translated("Nichts gefunden"), translated("Unter diesem Filter liegt gerade nichts."),
                        symbol = Glyph.Filter, button = translated("Filter zurücksetzen") to { state.filter = "alle" }, buttonModifier = Modifier.focusRequester(focus))
                }
            }
        })
        // The letter strip, as on the library page (`TvLibrary`); tile i is grid item i + 1.
        if (app.settings.alphabet && state.letters.size > 1) {
            val current by remember(state) {
                derivedStateOf { state.items.getOrNull(spot.focused ?: maxOf(0, lattice.firstVisibleItemIndex - 1))?.letter }
            }
            TvAlphabetRail(state.letters, current,
                           Modifier.align(Alignment.TopEnd)
                               // The library's own place: tvOS lays one strip over both pages.
                               .padding(end = TvTheme.edgePage - 16.dp, top = 162.dp, bottom = 30.dp), toGrid = focus, choose = { jump(it, true) }) { jump(it, false) }
        }
    }
}

/**
 * Mirrors `Sammlungsreihe` in `TitleRails.swift`: "Part of the collection" on the film page,
 * above "Similar films". **The heading itself is the way to the collection page**: "Teil der Sammlung ›" and the
 * collection's name below it, one focus target with the white plate of the season title.
 * At most two rows, without the open title; no collection, no row.
 * `abschnitt`: the per-row modifier from the page (fade-in, section-wise scrolling).
 * **Loading happens on the film page, not here** (`collectionRailsLoad`), as on iOS: the row
 * fetched its titles itself and pushed into the page later than everything else.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvCollectionRail(rails: List<CollectionRailsData>, open: (Destination) -> Unit, segment: @Composable (Int) -> Modifier = { Modifier }) {
    rails.forEachIndexed { i, rail ->
        Column(segment(i).padding(top = TvTheme.railsSpacing - TvTheme.railsPadding)) {
            TvCollectionHeading(rail.name, Modifier.padding(start = TvTheme.edgePage, bottom = TvTheme.titleSpacing - TvTheme.railsPadding)) {
                open(collectionTarget(rail.id, rail.name, rail.art))
            }
            CompositionLocalProvider(LocalBringIntoViewSpec provides TvStaticRail) {
                LazyRow(contentPadding = PaddingValues(horizontal = TvTheme.edgePage, vertical = TvTheme.railsPadding),
                        horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
                    items(rail.title, key = { it.rowKey }) { k -> TvTitleTile(k, open) }
                }
            }
        }
    }
}

/** Inside the heading's surface, left and right: a quiet button's `md` at the TV step (18 pt). */
private val headingInset = 9.dp

/** The heading of [TvCollectionRail]: its padding hangs out to the left, so the words stand on the headings' line. */
@Composable
private fun TvCollectionHeading(name: String, modifier: Modifier = Modifier, perform: () -> Unit) {
    FocusArea(modifier.offset(x = -headingInset), magnifier = TvTheme.focusPillMagnifier, press = true, perform = perform) { focus ->
        val ink = if (focus) Theme.reason else Theme.fontText
        Column(verticalArrangement = Arrangement.Center, modifier = Modifier.clip(smoothRoundedShape(TvTheme.cornerButton)).background(if (focus) TvTheme.focusWhite else Color.White.copy(alpha = 0f))
                   .heightIn(min = tvDp(66f)).padding(horizontal = headingInset)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(translated("Teil der Sammlung"), style = TvTheme.rail, color = ink, maxLines = 1)
                Symbol(Glyph.AngleRight, tvDp(SwiftlyTokens.TV.Metrics.tileFont), color = ink, strength = Strength.Semibold)
            }
            Text(name, style = TvTheme.body, color = ink.copy(alpha = 0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
