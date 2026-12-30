package de.paulherter.swiftly.tv

import de.paulherter.swiftly.eachOnce
import de.paulherter.swiftly.KernRules

import android.app.Activity
import android.content.Intent
import android.speech.RecognizerIntent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import de.paulherter.swiftly.rustcore.SeerrDiscoverRails
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.Destination
import de.paulherter.swiftly.SearchState
import de.paulherter.swiftly.key
import de.paulherter.swiftly.openSeerrCard
import kotlinx.coroutines.launch
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import de.paulherter.swiftly.seerrOwnTile
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.GridTile
import de.paulherter.swiftly.CountMark
import de.paulherter.swiftly.SeparatorLine
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector2D
import androidx.compose.animation.core.VectorConverter
import androidx.compose.runtime.key
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.round
import org.json.JSONArray

/**
 * **Search: the keyboard on the left, the hits next to it, live.** Mirrors `SearchView` on tvOS.
 *
 * Whoever types a word sees the hits after every letter and confirms nothing. The system keyboard is
 * not used (it covers the results, and Apple TV has nothing like it either): the keys are
 * `TvSearchKeyboard`, laid out by the package, so both TVs type the same way. The mic key hands over to
 * the system's speech input if the device has one.
 *
 * What is shown is decided by `Kern.searchScreen` (package: `SearchScreen`), so both TVs agree and it is
 * tested: history, start, loading, blank, hits, nothing, disrupted.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class, ExperimentalFoundationApi::class)
@Composable
fun TvSearch(app: SwiftlyApplication, open: (Destination) -> Unit,
             /** The section is the open one, not just still fading out. */
             active: Boolean = true) {
    val st = app.search
    val focus = remember(st) { SearchFocus(st) }
    val scroll = rememberScrollState()
    val density = LocalDensity.current

    var historyRaw by remember { mutableStateOf(SearchState.historyRead(app)) }
    val history = remember(historyRaw) {
        runCatching { JSONArray(KernRules.searchHistoryList(historyRaw)).let { a -> (0 until a.length()).map { a.getString(it) } } }.getOrDefault(emptyList())
    }
    fun historySet(raw: String) { historyRaw = raw; SearchState.historyWrite(app, raw) }

    // An answer has arrived since the page was cleared. After coming back from a title the hits are still
    // in the state, so this starts out true when the last search belongs to the term.
    var answered by remember { mutableStateOf(st.searched.isNotEmpty() && KernRules.searchTermFits(st.term.trim())) }
    // The first answer takes longer than 300 ms. Only then the placeholder shows: before that nothing
    // flickers between two letters.
    var waited by remember { mutableStateOf(false) }
    var attempt by remember { mutableIntStateOf(0) }
    // The next change of the term is searched at once (a press on an earlier search, speech input).
    val immediate = remember { booleanArrayOf(false) }

    // One attempt per keystroke, but only the last counts: a new term cancels this effect, and with it the
    // running request. 250 ms pause, as on tvOS. A page that comes back with the term it already has
    // searched does not search it once more.
    LaunchedEffect(st.term, attempt) {
        val clean = st.term.trim()
        if (!KernRules.searchTermFits(clean)) {
            // Below two characters nothing is searched, and the hits give way to the history.
            st.hit = emptyList(); st.seerrInfo = null; st.disrupted = false; st.hunts = false; st.searched = ""
            answered = false; waited = false
            return@LaunchedEffect
        }
        if (clean == st.searched && !st.disrupted && !st.hunts) return@LaunchedEffect
        val now = immediate[0]
        immediate[0] = false
        if (!now) delay(250)
        st.searching(app, clean, pause = 0)
        answered = true
    }
    // Watched/watchlist state changed elsewhere: the tile should not show the old state. Hits stay until new ones arrive.
    de.paulherter.swiftly.WatchStateChange(app) {
        val clean = st.term.trim()
        if (KernRules.searchTermFits(clean)) st.searching(app, clean, pause = 0)
    }
    // The placeholder only after 300 ms, and only while nothing at all is on screen.
    val empty = st.hit.isEmpty() && st.seerr.isEmpty()
    LaunchedEffect(st.hunts, empty, answered) {
        waited = false
        if (st.hunts && empty && !answered) { delay(300); waited = true }
    }

    val disrupted = st.disrupted && !de.paulherter.swiftly.AccountSwitchTransition.waits
    val screen = KernRules.searchScreen(st.term, history.size.toLong(), !empty, answered, disrupted, waited)

    // The empty page's Seerr rails (tvOS `discoverRails`): the last visit's rails at once, then the live read; without Seerr nothing is loaded or drawn.
    val seerrOn = app.seerrConnected.value
    LaunchedEffect(seerrOn) {
        if (seerrOn && st.discover == null) {
            val stale = try { withContext(Dispatchers.IO) { app.seerr.lists().restoreDiscover() } }
                        catch (e: CancellationException) { throw e } catch (_: Exception) { null }
            if (stale != null && st.discover == null) st.discover = stale
        }
        val live = if (!seerrOn) null else try { withContext(Dispatchers.IO) { app.seerr.ready().lists().loadDiscover() } }
                   catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        if (live != null || !seerrOn) st.discover = live
    }
    val railsShown = seerrOn && st.discover?.rails?.any { it.tiles.isNotEmpty() } == true

    val splitSeries = st.hit.filter { it.type == "Series" }
    val splitFilms = st.hit.filter { it.type == "Movie" }
    val titles = KernRules.searchTitlesShown(splitSeries.size.toLong(), splitFilms.size.toLong(), st.seerr.size.toLong())
    val hitIds = (splitSeries + splitFilms).map { it.id }
    val shownTiles = SearchTiles.shown(screen, hitIds, st.seerr.map { it.key },
        if (railsShown) railsWithTiles(st.discover).map { r -> r.tiles.map { it.key } } else emptyList())
    val landing: FocusRequester? = when (screen) {
        "hits" -> (focus.lastHit?.takeIf { it in shownTiles } ?: hitIds.firstOrNull())?.let { focus.hit(it) }
            ?: st.seerr.firstOrNull()?.let { focus.hit(SearchTiles.seerr(it.key)) }
        "history", "nothing" -> focus.recent
        "start" -> if (railsShown) focus.rails else null
        else -> null
    }

    // MARK: Speech
    val context = LocalContext.current
    val speech = remember { Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM) }
    // Without anything on the device that answers, the key is not drawn and "delete" takes all six columns.
    val canSpeak = remember { context.packageManager.resolveActivity(speech, 0) != null }
    var speaking by remember { mutableStateOf(false) }
    val speechResult = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        speaking = false
        if (result.resultCode == Activity.RESULT_OK) {
            result.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.trim()?.takeIf { it.isNotEmpty() }?.let {
                immediate[0] = true
                st.term = it
            }
        }
        runCatching { focus.key("speak").requestFocus() }
    }

    // MARK: Focus
    // Whoever goes to "Search" wants to type, not first navigate to a key; coming back from a title, focus
    // stands on its tile again. Asked again until it really stands on this page; leaving the section ends it, so it never
    // pulls anybody back (tvOS `SearchView.task(id: active)`).
    val stands = remember { booleanArrayOf(false) }
    val shownNow by rememberUpdatedState(shownTiles)
    LaunchedEffect(active) {
        val toTile = active && TvSearchReturn.toTile
        TvSearchReturn.toTile = false
        // After an account switch the focus belongs to the profile picture.
        if (!active || TvFocusClaim.heldByTab) return@LaunchedEffect
        for (round in 0 until TV_SEARCH_ROUNDS) {
            when (tvSearchAsk(round, stands[0], toTile, focus.lastHit in shownNow)) {
                TvSearchAsk.Done -> return@LaunchedEffect
                TvSearchAsk.Tile -> focus.back(shownNow)
                TvSearchAsk.Keys -> focus.toKeys()
            }
            delay(tvSearchPause(round))
        }
    }
    // 0 nowhere yet, 1 keyboard, 2 results: remembered is whoever leaves the keyboard with hits. Search runs
    // while typing, a submit like on the phone never happens: one types, sees the hits and goes right. That is
    // the moment something was searched for. "Ga", "Gam" on the way do not count.
    val zone = remember { intArrayOf(0) }
    var inResults by remember { mutableStateOf(false) }
    LaunchedEffect(hitIds) {
        // A new list while typing starts at the top. Standing in the hits it stays where the tile is.
        if (!inResults && scroll.value > 0) scroll.animateScrollTo(0, Motion.change())
    }
    // Back in the hits goes back to the keyboard, not to "Start": every letter has cost work with the
    // remote, and Back must not throw them away. In the keyboard itself the rule of all pages holds
    // (`TvMain`), because this handler only runs while focus stands in the results.
    BackHandler(enabled = inResults) {
        focus.toKeys()
    }
    LaunchedEffect(inResults) { if (!inResults && scroll.value > 0) scroll.animateScrollTo(0, Motion.change()) }

    // The soft shade under the tabs (drawn by `TvMain`) shows once the hits have moved under them.
    // tvOS `SearchView`: from 4 pt on, the hits stand right below the bar.
    val shadeFrom = with(density) { tvDp(4f).roundToPx() }
    TvShadesTabs(TvSection.Search) { scroll.value > shadeFrom }

    val reserve = with(density) { (headerBottom + 14.dp + TvTheme.titleSpacing + 23.dp).toPx() }
    val rowSpec = remember(reserve) { SearchBringIntoView(reserve, with(density) { 40.dp.toPx() }) }
    val spec = remember(density) { SearchColumnCentre(with(density) { SearchLayout.focusedTileCentre.toPx() }) }

    Box(Modifier.fillMaxSize().onFocusChanged { stands[0] = it.hasFocus }) {
        // One glow behind the whole page, centred like Start, Filme and Merkliste; its colour from the first hit, else Start's first picture.
        TvGlow(app, scrolled = { scroll.value / density.density }, image = st.hit.firstOrNull()?.poster ?: tvStartGlowImage(app))
        Row(Modifier.fillMaxSize().padding(start = TvTheme.edgePage), horizontalArrangement = Arrangement.spacedBy(SearchLayout.historyLeft + SearchLayout.resultsShift - TvTheme.edgePage - SearchLayout.keyboardWidth - TvTheme.railsPadding)) {
            // Design: keyboard card 80..540 pt, hits and history from 620 pt.
            TvSearchKeyboard(st.term, { edit -> st.term = edit(st.term) }, focus, speaking,
                // Down from the bottom row (nothing lies below it) lands on the hits, as the way "down to the results".
                below = { landing },
                speak = if (canSpeak) ({
                    speaking = true
                    runCatching { speechResult.launch(speech) }.onFailure { speaking = false }
                }) else null,
                modifier = Modifier.padding(top = TvTheme.listTop)
                    // Down from the bar, Left from the hits and Up from the top row of the hits land on the last key, not on
                    // whichever key lies beside the tile.
                    .focusProperties { enter = { focus.key(focus.lastKey) } }
                    .onFocusChanged { if (it.hasFocus) { zone[0] = 1; TvSearchReturn.inHits = false } }
                    .focusGroup())
            CompositionLocalProvider(LocalBringIntoViewSpec provides spec) {
                // The column starts `railsPadding` further left and its content is pushed back by the same: the scroll container clips at its
                // edge, and the focused tile grows beyond its layout box (tvOS gives rows a leading inset and does not clip the scale).
                // It reaches the screen's right edge, for the suggestion rows that run out there.
                Column(Modifier.fillMaxWidth().fillMaxHeight()
                        .tvFadeUnderBar(headerBottom + 35.dp)
                        .focusProperties {
                            enter = { focus.entry(landing) }
                            exit = { dir -> if (dir == androidx.compose.ui.focus.FocusDirection.Left || dir == androidx.compose.ui.focus.FocusDirection.Up) focus.key(focus.lastKey) else FocusRequester.Default }
                        }
                        .onFocusChanged {
                            inResults = it.hasFocus
                            if (it.hasFocus) {
                                if (zone[0] == 1 && KernRules.searchTermFits(st.term.trim()) && st.hit.isNotEmpty()) {
                                    historySet(KernRules.searchHistoryRemember(st.term, historyRaw))
                                }
                                zone[0] = 2
                                TvSearchReturn.inHits = true
                            }
                        }
                        .focusGroup()
                        .verticalScroll(scroll)
                        .padding(start = TvTheme.railsPadding, top = TvTheme.listTop, bottom = 40.dp)) {
                    Crossfade(screen, animationSpec = Motion.reveal(), label = "suche") { which ->
                        when (which) {
                            // Nothing while loading, no placeholder tiles (tvOS); the hits fade in.
                            "blank", "loading" -> Box(Modifier.height(1.dp))
                            "history" -> Column(verticalArrangement = Arrangement.spacedBy(TvTheme.railsSpacing)) {
                                Recent(history, focus, onPick = { w ->
                                    historySet(KernRules.searchHistoryRemember(w, historyRaw))
                                    immediate[0] = true
                                    st.term = w
                                    focus.toKeys()
                                }, onClear = { historySet(""); focus.toKeys() })
                                if (railsShown) DiscoverRails(st.discover, focus, open, firstFocus = false, rowSpec = rowSpec)
                            }
                            // tvOS `.start`: `discoverRails.padding(.top, TV.Spacing.sm)` (16 pt); the Apple TV measures 36 pt more than the hits page (heading top 269 against 236 px at 1080p).
                            "start" -> if (railsShown) Box(Modifier.padding(top = 17.5.dp)) { DiscoverRails(st.discover, focus, open, firstFocus = true, rowSpec = rowSpec) } else Note()
                            "hits" -> Hits(st, splitSeries, splitFilms, titles, focus, open)
                            "nothing" -> Column(Modifier.width(SearchLayout.resultsWidth), verticalArrangement = Arrangement.spacedBy(TvSpec.searchGroupGap)) {
                                // The way out is the keyboard next to it and the history below. The earlier
                                // "try again" button is gone: the same word searched again finds nothing else.
                                TvEmpty(translated("Nichts gefunden zu „%@“", shortened(st.term)),
                                        translated("Auf deinem Server steht dazu nichts. Manchmal ist es nur ein Buchstabe."),
                                        symbol = Glyph.Magnifier, top = 35.dp)
                                if (history.isNotEmpty()) Recent(history, focus, onPick = { w ->
                                    historySet(KernRules.searchHistoryRemember(w, historyRaw))
                                    immediate[0] = true
                                    st.term = w
                                    focus.toKeys()
                                }, onClear = { historySet(""); focus.toKeys() })
                            }
                            // Failed is not "nothing found": the server did not answer.
                            else -> Box(Modifier.width(SearchLayout.resultsWidth)) { TvDisruption(app, cause = st.cause, top = 35.dp, retry = { attempt++ }) }
                        }
                    }
                }
            }
        }
    }
}

/** Long words in the middle, so the head of "Nothing found" stays on two lines. */
private fun shortened(word: String): String {
    val clean = word.trim()
    return if (clean.length > 32) clean.take(14) + "…" + clean.takeLast(14) else clean
}

/** The status page of the empty search (tvOS `SwiftlyStatusPage`, pt / 2): a filled disc with the magnifier, one quiet sentence below. */
@Composable
private fun Note() {
    Column(Modifier.width(SearchLayout.resultsWidth).padding(top = 120.dp), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy(20.dp)) {
        TvStatusDisc(Glyph.Magnifier)
        Text(translated("Titel, Serie oder Name. Ab zwei Zeichen wird gesucht."), style = TvTheme.body, color = Theme.fontQuiet,
             textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 300.dp))
    }
}

/**
 * What was searched for last: a card, one row per term, like on the phone. A press puts the word into
 * the field and searches at once. "Clear history" is the last row, not a button beside the card, which
 * would be a focus trap.
 */
@Composable
private fun Recent(history: List<String>, focus: SearchFocus, onPick: (String) -> Unit, onClear: () -> Unit) {
    // Design: heading 44/700 on the bare background, 24 pt above the group; rows are settings rows (84 pt,
    // 40 pt symbol in a 52 pt column, white focus surface over the group), the card is `groupsArea`.
    Column(Modifier.width(SearchLayout.historyWidth)) {
        Text(translated("Zuletzt gesucht"), style = TvTheme.groupTitle, color = Theme.fontText, modifier = Modifier.padding(bottom = 12.dp))
        Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerBox)).background(TvTheme.groupsArea)
                   .padding(horizontal = SettingsLook.groupInset + SettingsLook.groupEdge, vertical = SettingsLook.groupEdge)) {
            history.forEachIndexed { i, w ->
                HistoryRow(w, Glyph.History, if (i == 0) Modifier.focusRequester(focus.recent) else Modifier) { onPick(w) }
                SeparatorLine(start = 0.dp)
            }
            HistoryRow(translated("Verlauf löschen"), Glyph.Papierkorb, if (history.isEmpty()) Modifier.focusRequester(focus.recent) else Modifier) { onClear() }
        }
    }
}

/** A history row: symbol in its column, then the text, both in the row's one ink (`TvSettingsRow`). */
@Composable
private fun HistoryRow(text: String, symbol: Glyph, modifier: Modifier, perform: () -> Unit) {
    TvSettingsRow(modifier, perform = perform) { focus ->
        Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
            Symbol(symbol, TvSpec.rowSymbol, color = if (focus) Theme.reason else Theme.fontText)
        }
        Text(text, style = TvTheme.button.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium),
             color = if (focus) Theme.reason else Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis,
             modifier = Modifier.padding(start = 14.dp))
    }
}

/** The blocks: series, films, what Seerr knows. Titles only when more than one block stands there. */
@Composable
private fun Hits(st: SearchState, series: List<GridTile>, films: List<GridTile>, titles: Boolean,
                 focus: SearchFocus, open: (Destination) -> Unit) {
    val app = LocalContext.current.applicationContext as SwiftlyApplication
    val run = rememberCoroutineScope()
    Column(verticalArrangement = Arrangement.spacedBy(TvTheme.railsSpacing)) {
        Block(translated("Serien"), series.size, titles) { Tiles(series, { it.id }) { HitTile(it, focus, open) } }
        Block(translated("Filme"), films.size, titles) { Tiles(films, { it.id }) { HitTile(it, focus, open) } }
        Block(st.seerrInfo?.blockTitle ?: translated("Noch nicht auf deinem Server"), st.seerr.size, titles) {
            Tiles(st.seerr, { it.key }) { t ->
                TvSeerrTile(t, modifier = Modifier.focusRequester(focus.hit(SearchTiles.seerr(t.key))),
                       focusChanged = { if (it) focus.lastHit = SearchTiles.seerr(t.key) }) {
                    run.launch { openSeerrCard(app, t, open) }
                }
            }
        }
    }
}

private fun railsWithTiles(rails: SeerrDiscoverRails?) = rails?.rails?.filter { it.tiles.isNotEmpty() }.orEmpty()

/**
 * Seerr's trending / popular / coming-soon rails on the empty search page (tvOS `discoverRails`): the core's order and
 * titles, one horizontal row per rail. A title the own server already has opens its normal page (`openSeerrCard`).
 */
@Composable
private fun DiscoverRails(rails: SeerrDiscoverRails?, focus: SearchFocus, open: (Destination) -> Unit, firstFocus: Boolean, rowSpec: BringIntoViewSpec) {
    val app = LocalContext.current.applicationContext as SwiftlyApplication
    val run = rememberCoroutineScope()
    val shown = railsWithTiles(rails)
    // The library's tile of every film and series card (looked up four at a time, as the phone's rails do); a card it has none for stays a Seerr tile.
    // Looked up again on every visit; until then the tile of the last visit stands.
    val own = app.search.railOwn
    LaunchedEffect(rails) {
        val todo = shown.flatMap { it.tiles }.filter { it.art == "movie" || it.art == "tv" }.distinctBy { it.key }
        todo.chunked(4).forEach { group ->
            kotlinx.coroutines.coroutineScope {
                group.map { card -> launch { seerrOwnTile(app, card)?.let { own[card.key] = it } } }
            }
        }
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(TvTheme.railsSpacing - TvTheme.railsPadding)) {
        shown.forEachIndexed { r, rail ->
            Column(verticalArrangement = Arrangement.spacedBy((TvTheme.titleSpacing - TvTheme.railsPadding).coerceAtLeast(0.dp))) {
                Text(rail.title, style = TvTheme.groupTitle, color = Theme.fontText)
                // Room above and below: the focused tile grows beyond its layout size and must not be cut.
                // Every title once: a key used twice in a lazy row crashes the app (the core also de-duplicates).
                val tiles = rail.tiles.eachOnce()
                // A lazy row clips to its own bounds: it starts `railsPadding` left of the tiles, so the focused tile's growth is not cut, and runs to the screen's right edge.
                CompositionLocalProvider(LocalBringIntoViewSpec provides rowSpec) {
                LazyRow(Modifier.fillMaxWidth().layout { row, room ->
                            val more = TvTheme.railsPadding.roundToPx()
                            val placed = row.measure(room.copy(minWidth = room.maxWidth + more, maxWidth = room.maxWidth + more))
                            layout(room.maxWidth, placed.height) { placed.place(-more, 0) }
                        }, contentPadding = PaddingValues(start = TvTheme.railsPadding, end = TvTheme.edgePage, top = TvTheme.railsPadding, bottom = TvTheme.railsPadding),
                        horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
                    items(tiles.size, key = { tiles[it].key }) { i ->
                        val t = tiles[i]
                        val id = SearchTiles.rail(r, t.key)
                        val first = (if (firstFocus && r == 0 && i == 0) Modifier.focusRequester(focus.rails) else Modifier).focusRequester(focus.hit(id))
                        val held: (Boolean) -> Unit = { if (it) focus.lastHit = id }
                        // A title the own server has is its normal tile (its watched tick or "4 offen", "Serie · 2021"), not a Seerr state
                        // (tvOS `railTile`: `seerr.own` first, the Seerr tile only for the rest).
                        val mine = own[t.key]
                        if (mine != null) TvTile(mine.poster, mine.title, mine.subline, progress = mine.progress, mark = mine.mark, markCount = mine.markCount, modifier = first, focusChanged = held) {
                            open(Destination(mine.id, mine.title, mine.type))
                        } else TvSeerrTile(t, modifier = first, focusChanged = held) { run.launch { openSeerrCard(app, t, open) } }
                    }
                }
                }
            }
        }
    }
}

@Composable
private fun Block(title: String, count: Int, titled: Boolean, tiles: @Composable () -> Unit) {
    if (count == 0) return
    Column(verticalArrangement = Arrangement.spacedBy(TvTheme.titleSpacing)) {
        if (titled) Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title, style = TvTheme.rail, color = Theme.fontText)
            CountMark(count)
        }
        tiles()
    }
}

/**
 * `searchColumns` posters per row. **While typing on, a title that stays slides to its new place and a new one fades in** (tvOS
 * `SearchView`: `.animation(Motion.change, value: hitIds)`), so every tile keeps its identity wherever it moves.
 */
@Composable
private fun <T> Tiles(items: List<T>, id: (T) -> String, tile: @Composable (T) -> Unit) {
    Layout(content = {
        items.distinctBy(id).forEach { item -> key(id(item)) { Box(Modifier.tvGlides()) { tile(item) } } }
    }) { tiles, room ->
        val placed = tiles.map { it.measure(room.copy(minWidth = 0, minHeight = 0)) }
        val across = (TvTheme.posterWidth + TvTheme.gridColumn).roundToPx()
        val gap = TvTheme.latticeRow.roundToPx()
        val rows = placed.chunked(TvSpec.searchColumns)
        val heights = rows.map { row -> row.maxOf { it.height } }
        val tall = heights.sum() + gap * (rows.size - 1).coerceAtLeast(0)
        layout(across * TvSpec.searchColumns - TvTheme.gridColumn.roundToPx(), tall) {
            var top = 0
            rows.forEachIndexed { r, row ->
                row.forEachIndexed { c, p -> p.place(c * across, top) }
                top += heights[r] + gap
            }
        }
    }
}

/** Slides from its old place to its new one and fades in when it is new. */
@Composable
private fun Modifier.tvGlides(): Modifier {
    val run = rememberCoroutineScope()
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val change = Motion.change<IntOffset>()
    val shown = remember { Animatable(0f) }
    val appear = tvTween<Float>(TV_REVEAL_MS)
    LaunchedEffect(Unit) { shown.animateTo(1f, appear) }
    var place by remember { mutableStateOf<IntOffset?>(null) }
    val moved = remember { arrayOfNulls<Animatable<IntOffset, AnimationVector2D>>(1) }
    return this.onPlaced { place = it.positionInParent().round() }
        .offset {
            val target = place ?: return@offset IntOffset.Zero
            val at = moved[0] ?: Animatable(target, IntOffset.VectorConverter).also { moved[0] = it }
            if (at.targetValue != target) run.launch { if (calm) at.snapTo(target) else at.animateTo(target, change) }
            at.value - target
        }
        .graphicsLayer { alpha = shown.value }
}

/** Kind and year of a film or series: one poster is too narrow for the runtime and the season count of the whole hit line (F-237). */
internal fun posterHitLine(line: String?): String? {
    val parts = line?.split(" · ") ?: return null
    return listOfNotNull(parts.first(), parts.drop(1).firstOrNull { it.length == 4 && it.all(Char::isDigit) }).joinToString(" · ")
}

@Composable
private fun HitTile(k: GridTile, focus: SearchFocus, open: (Destination) -> Unit) =
    TvTitleTile(k, open, Modifier.focusRequester(focus.hit(k.id)), withUnderRow = true, underRow = posterHitLine(k.subline), focusChanged = { if (it) focus.lastHit = k.id })

/**
 * Scrolls the hits only as far as needed, but keeps the block title above a first-row tile (and the top
 * bar's strip) in view: `reserve` is the room that must stay free above the focused tile. Without it a
 * tile in the first row could scroll to the very top and leave its title under the bar (tvOS: the safe-area
 * inset of the results).
 */
/**
 * **The vertical scroll of the results column, as tvOS does it**: the focused tile (its row, so Left/Right do not move the page) is
 * centred on [centre] (645 px) when the page can scroll that far (measured on the Apple TV at 1080p: tile top 503 px, tile 312 px, centre 659
 * px, the same for the second and third row; the first row at rest does not scroll). Only the column uses it; the horizontal rows
 * keep [SearchBringIntoView].
 */
@OptIn(ExperimentalFoundationApi::class)
private class SearchColumnCentre(private val centre: Float) : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        if (containerSize <= 0f) return 0f
        val distance = offset + size / 2f - centre
        return if (kotlin.math.abs(distance) < 2f) 0f else distance
    }
}

@OptIn(ExperimentalFoundationApi::class)
private class SearchBringIntoView(private val reserve: Float, private val below: Float) : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        if (containerSize <= 0f) return 0f
        if (offset < reserve) return offset - reserve
        val bottom = containerSize - below
        if (offset + size > bottom) return minOf(offset + size - bottom, offset - reserve)
        return 0f
    }
}
