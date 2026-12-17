package de.paulherter.swiftly.tv

import de.paulherter.swiftly.playOnChosen
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.graphicsLayer
import de.paulherter.swiftly.shared.Motion
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupProperties
import coil3.compose.AsyncImage
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

/**
 * Shared header for movie and series detail pages: facts block, then the button row. The backdrop
 * lives in each page itself as a fixed layer because it sits outside the scrolling column.
 * One function instead of two near-identical blocks, so the pages cannot drift apart.
 *
 * Uses the shared `HeaderInfo` from `TvStart.kt` instead of its own copy (an earlier duplicate
 * had a different description color and lacked rating/certification). Rating and certification
 * live in `HeaderInfo`; only the direct-play badge is passed in via `closing`.
 *
 * `buttonAlpha` fades in the button row while title, facts, description and backdrop are shown
 * immediately: only what is new compared to the home screen fades in (mirrors tvOS `DetailView`).
 */
@Composable
fun TvDetailHeader(title: String, yearRuntime: String, rating: Double?, sharing: String?, description: String?,
                 directPlayFlag: Boolean, hint: String?, buttonAlpha: () -> Float = { 1f }, modifier: Modifier = Modifier,
                 logo: String? = null, heroTrim: Dp = 0.dp,
                 /** "Regie" and the names under the description (tvOS `DetailHeader`), films only. */
                 directors: List<String> = emptyList(),
                 /** The backdrop drawn inside the scrolling content, top right (series page); `null`: `TvMain`'s fixed one stays. */
                 scrollingBackdrop: String? = null, buttons: @Composable () -> Unit) {
    // **The header is as tall as its text, then one section gap** (tvOS `DetailHeader.shell`: `.padding(.top, Theme.contentTop)`,
    // `.padding(.bottom, railGap - railsHeaderPadding - heroTrim)`, no fixed height). A short or missing description therefore
    // pulls the button row and everything below it up, as on tvOS; the backdrop hangs behind and does not size the header.
    // The strips below carry 14 dp more top padding than tvOS's rows (`railsSpacing - railsPadding` against `railsHeaderPadding`),
    // so the gap below is that much smaller; a series' season row starts `heroTrim` higher still, which may take it below zero.
    //
    // `secondLine = null`: detail pages never show it, because an episode has no page of its own
    // and every route to it leads to the series page. See `HeaderInfo`.
    val gapBelow = TvTheme.detailGapBelow
    Box(modifier.fillMaxWidth().layout { measurable, constraints ->
        val placed = measurable.measure(constraints)
        layout(placed.width, (placed.height + (gapBelow - heroTrim).roundToPx()).coerceAtLeast(0)) { placed.place(0, 0) }
    }) {
        // The picture is 350 high, the zone shorter: it does not size the zone (`matchParentSize`), measures unbounded and hangs from the top.
        if (scrollingBackdrop != null) Box(Modifier.matchParentSize()) {
            Backdrop(scrollingBackdrop, Modifier.align(Alignment.TopEnd).wrapContentHeight(Alignment.Top, unbounded = true))
        }
        Column(Modifier.padding(start = TvTheme.edgePage, top = TvTheme.contentTop)) {
            // The description takes its own height, so the button row follows the text without a hole (tvOS `DetailView.block`).
            HeaderInfo(title, null, yearRuntime, rating, sharing, description, logo = logo, descriptionReserved = false) {
                // The normal case says nothing (tvOS `DetailView`, the Direct Play sign is gone): only a title the server
                // converts gets the quiet "Umgewandelt".
                if (!directPlayFlag && hint != null) TvMark(null, translated("Umgewandelt"), Theme.fontQuiet, Strength.Medium)
            }
            // tvOS `badgesPadding`: Spacing.sm at the TV step (22 pt).
            if (directors.isNotEmpty()) Row(Modifier.width(TvTheme.detailWidth).padding(top = 11.dp).height(TvTheme.markHeight),
                                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(translated("Regie"), style = TvTheme.facts, color = Theme.fontQuiet, maxLines = 1)
                Text(directors.joinToString(", "), style = TvTheme.facts, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Row(Modifier.padding(top = TvTheme.spacingAboveButtons).tvInFade(buttonAlpha), horizontalArrangement = Arrangement.spacedBy(12.dp), content = { buttons() })
        }
    }
}

/**
 * Mirrors tvOS `ProofRow`: rating, certification badge, and direct play (or the reason against
 * it) as a tinted badge. Sizes halved. The rating shares the direct-play shell. `eigen` replaces
 * the plan with a free-form badge, e.g. the request status on the Seerr page.
 * If everything is missing the row takes no space; the caller still adds it so the fixed
 * height of the header does not jump.
 */
@Composable
fun TvProofRow(directPlayFlag: Boolean, hint: String?, rating: Double?, sharing: String?,
                 own: Triple<Glyph, String, Color>? = null) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.detailsSpacing)) {
        if (own != null) TvMark(own.first, own.second, own.third, Strength.Semibold)
        rating?.let {
            TvMark(Glyph.StarFilled, de.paulherter.swiftly.rustcore.ratingText(it, de.paulherter.swiftly.shared.Texts.language), Theme.fontQuiet, Strength.Semibold)
        }
        sharing?.takeIf { it.isNotBlank() }?.let { TvMark(null, it, Theme.fontQuiet, Strength.Medium) }
        if (own == null && (directPlayFlag || hint != null)) {
            TvMark(if (directPlayFlag) Glyph.Checkmark else Glyph.Warning, if (directPlayFlag) "Direct Play" else hint.orEmpty(),
                    if (directPlayFlag) Theme.accent else Theme.warning, if (directPlayFlag) Strength.Semibold else Strength.Normal)
        }
    }
}

/**
 * Mirrors `ProofMark` (`Sources/tvOS/Style.swift`): one shell for every chip of the info row. Neutral
 * chips (year, runtime, rating, age rating) are white text on white 12 %, Direct Play is accent text on
 * the quiet accent surface, other tones keep their 15 % tint. 44 pt high, 16 pad, symbol 20, gap 8,
 * corner 12 (tvOS pt / 2).
 */
@Composable
fun TvMark(symbolText: Glyph?, word: String, color: Color, strength: Strength = Strength.Semibold, digits: Boolean = false) {
    val neutral = color == Theme.fontQuiet
    val fill = when {
        neutral -> Color.White.copy(alpha = 0.12f)
        color == Theme.accent -> Theme.accentQuiet
        else -> color.copy(alpha = 0.15f)
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.markCharacterSpacing),
        modifier = Modifier.height(TvTheme.markHeight).clip(smoothRoundedShape(6.dp)).background(fill)
            .padding(horizontal = TvTheme.markInner)) {
        symbolText?.let { Symbol(it, TvTheme.markCharacter, color = if (neutral) Theme.font else color, strength = strength) }
        Text(word, style = TvTheme.mark.let { if (digits) it.copy(fontFeatureSettings = "tnum") else it },
             color = if (neutral) Theme.font else color, maxLines = 1)
    }
}

/**
 * Mirrors tvOS `MoreButton`: the menu opens directly below the button, anchored left, without a
 * title row, icons on the left. Unlike `TvPanel` (right screen edge, with title row).
 *
 * Focus stays inside the menu (`focusGroup` with locked exit) until it closes; Back closes only
 * the menu, not the page.
 *
 * On close, focus returns to the "..." button via `FocusRemember`/`LocalWithinPanel` from
 * `TvTheme.kt`, as in `TvPanel`. `warOffen` records that the menu really was open: without it
 * the restore call would run on first composition (`opened` starts `false`) and could discard the
 * `FocusRemember` of an unrelated trigger on the page.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TvMoreButton(entries: List<Choice>, icons: Map<String, Glyph> = emptyMap(), select: (String) -> Unit) {
    var opened by remember { mutableStateOf(false) }
    // Restore focus to the "..." button first, then close the menu. The other way round, removing
    // the focused row would drop focus onto the first focusable node briefly and a later restore
    // would show as a jump. The button owns its `FocusRequester`; `sharing` opens the locked exit
    // (`exit = Cancel` also blocks programmatic `requestFocus`).
    val button = remember { FocusRequester() }
    val sharing = remember { booleanArrayOf(false) }
    fun close() {
        sharing[0] = true
        runCatching { button.requestFocus() }
        opened = false
    }
    Box {
        TvButton(null, Glyph.More, modifier = Modifier.focusRequester(button), description = translated("Mehr")) {
            if (opened) close() else { sharing[0] = false; opened = true }
        }
        if (opened) {
            BackHandler(onBack = { close() })
            val first = remember { FocusRequester() }
            LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } }
            // 44 dp below the button, same as the season list on the phone (`SeasonHeader` in
            // `SeriesPage.kt`). `focusable = true` as in `TvCapsuleWithPanel`, otherwise keys bypass the menu.
            Popup(offset = IntOffset(0, with(LocalDensity.current) { 44.dp.roundToPx() }),
                  onDismissRequest = { close() }, properties = PopupProperties(focusable = true)) {
                // Inside the panel: a clicked row must not register itself as the trigger in `FocusRemember`,
                // or the next close would restore focus to that row instead of the "..." button.
                CompositionLocalProvider(LocalWithinPanel provides true) {
                    Column(Modifier.width(340.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.area)
                            .padding(vertical = 6.dp)
                            .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
                        entries.forEachIndexed { i, e ->
                            TvRow(e.text, icons[e.value], modifier = if (i == 0) Modifier.focusRequester(first) else Modifier) {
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

/**
 * A titled row, mirrors `railsSection`/`strip` from `TitleRails.swift`.
 *
 * `TvRailsBringIntoView` is set again explicitly (see `TvNoVerticalRightsBringIntoView` in
 * `TvStart.kt`): the pages embedding this row disable vertical bring-into-view on their column
 * and scroll by section themselves (`TvSectionPage`). Without this line the `LazyRow` would
 * inherit the disabled spec and stop scrolling to the next tile.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvStrip(title: String, modifier: Modifier = Modifier, rowModifier: Modifier = Modifier,
            state: androidx.compose.foundation.lazy.LazyListState = androidx.compose.foundation.lazy.rememberLazyListState(),
            content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
    Column(modifier.padding(top = TvTheme.railsSpacing - TvTheme.railsPadding)) {
        TvRailsTitle(title)
        // **A row below the episodes starts at its left edge** (tvOS: a row only scrolls to bring the focused tile into view). Down from the
        // episodes lands on the tile that lies under the one just left; the 30 % pivot of `TvRailsBringIntoView` then threw "Besetzung" and
        // "Ähnliches" to the right on arrival, with the state of the row above. A tile that is already whole stays where it is.
        CompositionLocalProvider(LocalBringIntoViewSpec provides TvStaticRail) {
            LazyRow(modifier = rowModifier, state = state, contentPadding = PaddingValues(horizontal = TvTheme.edgePage, vertical = TvTheme.railsPadding),
                    horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing), content = content)
        }
    }
}

/**
 * **"Besetzung", and where focus lands in it.** On tvOS every way into the cast row (Down from the episodes, Up from the rows below) lands
 * on the tile that stands nearest the middle of the screen, whatever stood above (measured on tvOS: always "Rolle 4" of ten, from any
 * episode); Compose alone would pick the tile under the one just left, a different one for every episode. So an entry from outside
 * takes the visible tile whose centre is closest to the middle of the row's visible width.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvCastStrip(folks: List<WithAct>, modifier: Modifier = Modifier, open: (WithAct) -> Unit) {
    val state = androidx.compose.foundation.lazy.rememberLazyListState()
    val requesters = remember(folks) { List(folks.size) { FocusRequester() } }
    TvStrip(translated("Besetzung"), modifier, state = state,
            rowModifier = Modifier.focusProperties {
                enter = {
                    val info = state.layoutInfo
                    val middle = (info.viewportStartOffset + info.viewportEndOffset) / 2f
                    info.visibleItemsInfo.minByOrNull { kotlin.math.abs(it.offset + it.size / 2f - middle) }
                        ?.let { requesters.getOrNull(it.index) } ?: FocusRequester.Default
                }
            }.focusGroup()) {
        itemsIndexed(folks, key = { _, p -> p.rowKey }) { i, p -> TvCast(p, Modifier.focusRequester(requesters[i])) { open(p) } }
    }
}

/** Mirrors `SwiftlyTile(person:)` on the TV: round, 66 dp (`tvPersonWidth`, 88 pt x 1.5 = 132 pt), name and role below. */
@Composable
fun TvCast(p: WithAct, modifier: Modifier = Modifier, perform: () -> Unit) {
    // The same focus look as every tile (`TvTile`): magnification plus the lift shadow, and the name steps from quiet to white
    // and drops with it.
    var lit by remember { mutableStateOf(false) }
    val drop by animateFloatAsState(if (lit) TvTheme.captionDrop.value else 0f,
        if (motionReduced()) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "castDrop")
    Column(modifier.width(TvSpec.castWidth), horizontalAlignment = Alignment.CenterHorizontally) {
        FocusArea(focusChanged = { lit = it }, lift = true, liftCorner = 100.dp, perform = perform) {
            Box(Modifier.size(TvSpec.castWidth).clip(CircleShape).background(Theme.area), contentAlignment = Alignment.Center) {
                Symbol(Glyph.PersonFilled, 30.dp, color = Theme.fontVeryQuiet)
                AsyncImage(model = p.image, contentDescription = p.name, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            }
        }
        Column(Modifier.padding(top = 7.dp).graphicsLayer { translationY = drop.dp.toPx() }, horizontalAlignment = Alignment.CenterHorizontally) {
            Text(p.name, style = TvTheme.tile, color = if (lit) Theme.font else Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
            p.role?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
    }
}

/**
 * Mirrors tvOS `DetailView`: 510 high, not 1080. Backdrop right, text left, rows below start at
 * the same height as on the home screen. No back arrow (the remote handles Back). One main button
 * with text, then three square ones (restart, watchlist, more); "Watched", "Watch together" (and "Shuffle" on series) sit in the row, not in the panel. Initial
 * focus is on the main button.
 *
 * The trailer is not a tile of the extras row (tvOS lists only the server's extras there).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvDetail(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    var t by remember(target.id) { mutableStateOf(app.titleCache[target.id] ?: de.paulherter.swiftly.titleSeed(app, target.id)) }
    var similar by remember(target.id) { mutableStateOf<List<GridTile>>(emptyList()) }
    var extras by remember(target.id) { mutableStateOf<List<Extra>>(emptyList()) }
    var watchers by remember(target.id) { mutableStateOf<List<de.paulherter.swiftly.Watcher>>(emptyList()) }
    var collections by remember(target.id) { mutableStateOf<List<CollectionRailsData>>(emptyList()) }
    /** Everything below the header has been answered, see `load`. */
    var bottomPresent by remember(target.id) { mutableStateOf(false) }
    /** The title did not load the first time; without this the page stayed empty. */
    var disrupted by remember(target.id) { mutableStateOf(false) }
    val run = rememberCoroutineScope()
    val playsNow = app.play.value != null

    suspend fun newLoad() {
        try { t = titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }).also { app.titleCache[target.id] = it } }
        catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    /**
     * Everything below the header arrives at once (mirrors iOS `ItemDetailView.bottomPresent`, like
     * `TitlePage.load` on the phone). Collection, similar, extras and cast used to arrive one by
     * one and push into the page, so focus could sit on a row that then moved down. Now the page
     * waits for all requests and fades the rows in together. If one fails, only its row is missing.
     */
    suspend fun load() {
        coroutineScope {
            val a = async { try { titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }) }
                            catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
            val b = async { try { JSONObject(withContext(Dispatchers.IO) { app.rk.titleField(target.id).await() }) }
                            catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
            val d = async { collectionRailsLoad(app.rk, target.id) }
            val e = async { watchersLoad(app, target.id) }
            val new = a.await(); val surroundings = b.await(); val rails = d.await(); val seen = e.await()
            // Only what the server lists as extras; the trailer is not a tile of this row (tvOS `DetailView.extras` = `bottom.extras`).
            val newExtras = surroundings?.let { it.fieldList("extras") { x -> Extra(x.getString("id"), x.getString("name"), x.fieldText("bild"), x.fieldText("laufzeit")) } }
            // No suspension point from here on: everything lands in the same frame.
            new?.let { t = it; app.titleCache[target.id] = it }
            disrupted = new == null && t == null
            surroundings?.let { o ->
                similar = o.fieldList("aehnliche") { gridTileRead(it) }
                newExtras?.let { extras = it }
            }
            collections = rails
            watchers = seen
            bottomPresent = true
        }
    }
    LaunchedEffect(target.id) { load() }
    // After watching and after the end report (only then does the server know the position), reload
    // only the title.
    var hasPlay by remember(target.id) { mutableStateOf(false) }
    LaunchedEffect(target.id, playsNow, app.playbackEnded.intValue, app.watchStateChanged.intValue) {
        if (playsNow) hasPlay = true else if (hasPlay) newLoad()
    }
    val main = firstFocus()
    val title = t
    // The core's facts line of the title ("2016 · Drama"), the same words as on Start (tvOS `hero.secondaryLine`).
    var factsLine by remember(target.id) { mutableStateOf<String?>(null) }
    LaunchedEffect(target.id) { factsLine = de.paulherter.swiftly.HomeVmFeed.factsLines(app, listOf(target.id))[target.id] }
    // Until `Kern.title` answers, the header shows what the home screen already showed (`TvPreOff`),
    // so nothing jumps when the data arrives. Only direct play, buttons and rows come later.
    val preOff = remember(target.id) { TvHandoff.of(target.id) }
    val name = title?.name ?: preOff?.title ?: target.name
    // `TvMain` draws backdrop and background (`TvBackdropsLayer`), same URL as on Start.
    TvBackdropReport(title?.let { it.backdrop ?: it.headerImage }, ready = title != null)

    // Mirrors tvOS `DetailView.inFade`: fades in on appearing, not on loading, every time,
    // whether the cache already has the data or not. Backdrop, title, facts line and description
    // show immediately (`TvDetailHeader`/`HeaderInfo` ignore `inFade`); only the button row and
    // the rows below are new compared to the home screen. Otherwise everything would pop in at once.
    //
    // `rememberTvFadeIn` instead of a plain `animateFloatAsState`; see there for why the old
    // version did not visibly fade on the emulator.
    val inFade = rememberTvFadeIn(target.id)
    val fadeInAlpha = { inFade.value }
    // The rows below fade in only after `load` is done, together, not one by one.
    val bottom = rememberTvFadeIn(target.id, ready = bottomPresent)
    val bottomAlpha = { inFade.value * bottom.value }
    // Mirrors the `MainView.errorMessage` banner, wired like on the phone (`TitlePage.meldung`).
    // Android has no shared error source like `AppModel.errorMessage`, hence its own state.
    var message by remember { mutableStateOf<String?>(null) }

    Box(Modifier.fillMaxSize()) {
        TvSectionPage { a ->
                TvDetailHeader(name, factsLine ?: if (title != null) title.yearRuntime else preOff?.details.orEmpty(),
                             if (title != null) title.rating else preOff?.rating,
                             if (title != null) title.sharing else preOff?.sharing,
                             if (title != null) title.description else preOff?.description,
                             directPlayFlag = title?.proofShown == true && title.lossless,
                             hint = if (title?.proofShown == true && !title.lossless) title.method else null,
                             buttonAlpha = fadeInAlpha, modifier = Modifier.tvSection(a, "kopf", TvSectionKind.Header),
                             logo = if (app.settings.titleAsLogo) title?.logo else null, directors = title?.direction.orEmpty()) {
                    // Mirrors `DetailView.starte`: without a plan it reports instead of silently doing nothing.
                    TvButton(translated(if (de.paulherter.swiftly.KernRules.begun(title?.resumeFrom)) "Fortsetzen" else "Abspielen"), Glyph.Play, Modifier.focusRequester(main), play = true,
                            // Long OK or the menu key: only the versions, the default checked. With one version the held OK is swallowed (a no-op),
                            // so only a normal press plays.
                            lengthy = de.paulherter.swiftly.versionMenu(app, title, target.id, title?.resumeFrom) ?: {}) {
                        if (title != null && (title.planPresent || title.seed)) de.paulherter.swiftly.playDefault(app, target.id, title.resumeFrom)
                        // Without a title nobody knows whether a file exists; ask again first.
                        else if (title == null && disrupted) { disrupted = false; run.launch { load() } }
                        else message = translated("Der Server hat keine Datei zu diesem Titel.")
                    }
                    if (app.settings.watchlist) {
                        TvButton(null, if (title?.remembered == true) Glyph.BookmarkFilled else Glyph.Bookmark,
                                description = translated("Merkliste"), active = title?.remembered == true) {
                            val an = !(title?.remembered ?: false)
                            title?.let { t = it.copy(remembered = an) }
                            // Like "Watched": revert and report. Before, the mark silently jumped back.
                            run.launch {
                                val reason = withContext(Dispatchers.IO) { app.rk.remember(target.id, an).await() }
                                if (reason.isNotEmpty()) { title?.let { t = it }; message = errorString(reason) }
                            }
                        }
                    }
                    // `TvMoreButton` instead of `app.sheet`: on tvOS the menu opens directly below the button, not as
                    // a panel on the right edge. See its doc comment.
                    val tt = title
                    if (tt != null) {
                        val watchedNow = tt.watched
                        val row = TvRowActions.forMovie(tt.planPresent, app.gemeinsam.value.mayCreate)
                        // Watched sits in the row (tvOS: Play, Merkliste, Gesehen, Mehr); "Von vorn" and Gemeinsam schauen are in Mehr.
                        TvButton(null, if (watchedNow) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle,
                                description = translated("Gesehen"), active = watchedNow) {
                            run.launch {
                                t = tt.copy(watched = !watchedNow)
                                val reason = withContext(Dispatchers.IO) { app.rk.watched(target.id, !watchedNow).await() }
                                if (reason.isNotEmpty()) { t = tt.copy(watched = watchedNow); message = errorString(reason) }
                            }
                        }
                        // `TitleActions.forMovie`: "Watched" first (reachable from the button row, see
                        // `gesehenHandlung`), "Restart"/"Reset" only with progress.
                        val more = tvMore(app, series = false, planKnown = tt.planPresent, begun = tt.resumeFrom != null, together = row.together)
                        TvMoreButton(more.choices, more.icons) { choice ->
                            run.launch {
                                when (choice) {
                                    TV_MORE_TRAILER -> trailerStart(app, context, target.id, canOpenWeb = false)?.let { message = it }
                                    "vonvorn" -> if (tt.planPresent || tt.seed) de.paulherter.swiftly.playDefault(app, target.id, null)
                                                 else message = translated("Der Server hat keine Datei zu diesem Titel.")
                                    TV_MORE_TOGETHER -> tvCreateOpen(app, target.id, tt.name)
                                    "zuruecksetzen" -> {
                                        val reason = withContext(Dispatchers.IO) { app.rk.watched(target.id, false).await() }
                                        if (reason.isNotEmpty()) message = errorString(reason)
                                        else { message = translated("Der Fortschritt ist zurückgesetzt."); newLoad() }
                                    }
                                    "metadaten" -> {
                                        val reason = withContext(Dispatchers.IO) { app.rk.metadataRefresh(target.id).await() }
                                        message = if (reason.isEmpty()) translated("Der Server liest die Metadaten neu ein.") else errorString(reason)
                                    }
                                    else -> app.playOnChosen(choice, target.id, tt.resumeFrom ?: -1.0)
                                }
                            }
                        }
                    } else {
                        TvButton(null, Glyph.More, description = translated("Mehr")) {}
                    }
                }
                if (disrupted && title == null) TvDisruption(app, retry = { disrupted = false; run.launch { load() } })
                // tvOS `DetailView` (the iPad's order): cast, watched by, extras, collection, similar titles.
                if (bottomPresent) {
                    val folks = title?.actors.orEmpty()
                    if (folks.isNotEmpty()) TvCastStrip(folks, Modifier.tvInFade(bottomAlpha).tvSection(a, "besetzung")) { p ->
                        open(Destination(p.id, p.name, "Person", p.role, name))
                    }
                    TvWatchedBy(watchers, Modifier.tvInFade(bottomAlpha).tvSection(a, "gesehenvon"))
                    if (extras.isNotEmpty()) TvStrip(translated("Extras"), Modifier.tvInFade(bottomAlpha).tvSection(a, "extras")) {
                        items(extras, key = { it.rowKey }) { x -> TvTile(x.image, x.name, x.runtime, landscape = true) { app.play.value = PlayRequest(x.id, null) } }
                    }
                    // The collection above similar titles: it is the closer relation (`CollectionRail` in `TitleRails.swift`).
                    TvCollectionRail(collections, open) { i -> Modifier.tvInFade(bottomAlpha).tvSection(a, "sammlung$i") }
                    if (similar.isNotEmpty()) TvStrip(translated("Ähnliche Titel"), Modifier.tvInFade(bottomAlpha).tvSection(a, "aehnliche")) {
                        items(similar, key = { it.rowKey }) { k -> TvTile(k.poster, k.title, k.subline) { open(Destination(k.id, k.title, k.type)) } }
                    }
                }
                Spacer(Modifier.height(40.dp))
        }
        message?.let { text ->
            TvHintStrip(text, Modifier.align(Alignment.TopCenter).padding(top = 74.dp)) { message = null }
        }
    }
}

/** "24. Juni 1962" in the device language, same conversion as `PersonPage.longDate`. */
private fun tvLongDate(iso: String): String? =
    runCatching { LocalDate.parse(iso).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG)) }.getOrNull()

/**
 * Mirrors tvOS `PersonView`, built like a detail page: round picture, name, birth, place, role in
 * the accent color. The banner cross-fades between the landscape images every six seconds.
 * "Nothing else" waits for Seerr (`seerrReady`), otherwise the message flashes before the
 * filmography is there (same as `PersonView.swift`).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvPerson(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    var state by remember(target.id) { mutableStateOf(app.peopleCache[target.id]) }
    // A failed request must not leave a dead end: the page would be empty with nothing focusable.
    // Show the error state with "Try again", focused.
    var failed by remember(target.id) { mutableStateOf(false) }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    de.paulherter.swiftly.WatchStateChange(app) { attempt++ }
    LaunchedEffect(target.id, attempt) {
        failed = false
        try { state = personLoad(app, target).also { app.peopleCache[target.id] = it } }
        catch (e: CancellationException) { throw e } catch (_: Exception) { failed = true }
    }
    val s = state
    var requestable by remember(target.id) { mutableStateOf<List<de.paulherter.swiftly.rustcore.SeerrTileCard>?>(null) }
    val tmdb = s?.tmdb
    val seerrPresent = app.seerrConnected.value
    val seerrRun = rememberCoroutineScope()
    LaunchedEffect(tmdb, seerrPresent) {
        if (tmdb == null || !seerrPresent) return@LaunchedEffect
        // What the person did that is not on the server: the core's list (`SeerrListsScreen.person_credits`, as on the phone).
        requestable = try {
            withContext(Dispatchers.IO) { app.seerr.lists().personCredits(tmdb.toLong()) }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val seerrReady = requestable != null || !seerrPresent || (s != null && tmdb == null)
    val banner = s?.banner.orEmpty()
    var spot by remember(target.id) { mutableIntStateOf(0) }
    // With "Reduce motion" the first landscape image stays: the switching is the only thing on the
    // page that moves by itself, and the system shortens only the fade, not the switch.
    val calm = motionReduced()
    LaunchedEffect(banner.size, calm) { if (banner.size > 1 && !calm) while (true) { delay(6000); spot++ } }
    val focus = firstFocus(s != null || failed)

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // Mirrors `PersonView` `.imageReason(url: bannerNow)`: the background follows the landscape image.
        TvImageReason(banner.getOrNull(if (banner.isEmpty()) 0 else spot % banner.size))
        // Soft and slow: 1.2 s between the title landscape images.
        Backdrop(banner.getOrNull(if (banner.isEmpty()) 0 else spot % banner.size), Modifier.align(Alignment.TopEnd), duration = 1200)
        // Mirrors `HeaderShadow()` as on Start and Detail. The background of this page is opaque, so
        // without it the shadow vanished abruptly on opening a person.
        Box(Modifier.fillMaxWidth()) { HeaderShadow() }
        TvSectionPage { a ->
                // 306.5 dp, the same total height as `TvDetailHeader` (halved `Theme.heroHeightDetail`). tvOS puts
                // `.padding(.top, 140 + headerOffsetDetail)` inside `.frame(height: heroHeightDetail)`. A single
                // `Row` carrying both padding (98 dp) and its own height (177 dp) gave 275 dp with the padding
                // outside the fixed zone. Now the `Box` carries the total height and the `Row` the padding.
                Box(Modifier.fillMaxWidth().height(306.5.dp)) {
                    Row(Modifier.padding(start = TvTheme.edgePage, top = 98.dp),
                        horizontalArrangement = Arrangement.spacedBy(24.dp)) {
                        Box(Modifier.size(TvTheme.posterWidth).clip(CircleShape).background(Theme.area), contentAlignment = Alignment.Center) {
                            Symbol(Glyph.PersonFilled, 33.dp, color = Theme.fontVeryQuiet)
                            AsyncImage(model = s?.image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        }
                        Column(Modifier.width(480.dp)) {
                            Text(target.name, style = TvTheme.titleLarge, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            // Two lines as on tvOS (`PersonView.block`): birth date and place in their own `VStack`, not
                            // joined with "·".
                            val birth = s?.born?.let(::tvLongDate)?.let { translated("Geboren %@", it) }
                            Column(Modifier.padding(top = 5.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                Text(birth.orEmpty(), style = TvTheme.tile, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(s?.place.orEmpty(), style = TvTheme.tile, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (!target.role.isNullOrEmpty() && target.origin != null) {
                                Text(translated("%@ in %@", target.role, target.origin), style = TvTheme.body.copy(fontWeight = FontWeight.Medium),
                                     color = Theme.accent, maxLines = 1, modifier = Modifier.padding(top = 6.dp))
                            }
                            s?.description?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 10.dp)) }
                        }
                    }
                }
                // Without year, with badge, like `TitleStrip` on tvOS (`withUnderRow: false`,
                // `mark: DisplayRules.tileMark(...)`). The badge is already in the JSON, same rule as the
                // library grid.
                if (s != null && s.title.isNotEmpty()) TvStrip(translated("Auf deinem Server"), Modifier.tvSection(a, "server", TvSectionKind.NearHeader)) {
                    items(s.title.size, key = { s.title[it].id }) { i ->
                        val k = s.title[i]
                        TvTile(k.poster, k.title, null, mark = k.mark, markCount = k.markCount,
                                 modifier = if (i == 0) Modifier.focusRequester(focus) else Modifier) { open(Destination(k.id, k.title, k.type)) }
                    }
                }
                requestable?.takeIf { it.isNotEmpty() }?.let { list ->
                    TvStrip(translated("Kann angefragt werden"), Modifier.tvSection(a, "anfragbar",
                               if (s?.title.isNullOrEmpty()) TvSectionKind.NearHeader else TvSectionKind.Flush)) {
                        items(list.distinctBy { it.key }, key = { it.key }) { t ->
                            TvSeerrTile(t) { seerrRun.launch { openSeerrCard(app, t, open) } }
                        }
                    }
                }
                // Failed is not empty: "Nothing else on your server with ..." is a statement about the
                // library, and nobody checked if the server did not answer.
                if (s == null && failed) {
                    TvDisruption(app, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                } else if (s != null && s.disrupted && s.title.isEmpty()) {
                    TvDisruption(app, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                } else if (s != null && seerrReady && s.title.isEmpty() && requestable.orEmpty().isEmpty()) {
                    Text(translated("Auf deinem Server gibt es sonst nichts mit %@.", target.name), style = TvTheme.body, color = Theme.fontQuiet,
                         modifier = Modifier.padding(start = TvTheme.edgePage, top = 30.dp))
                }
                Spacer(Modifier.height(40.dp))
        }
    }
}

/**
 * Mirrors `GenreView`: the same grid as the library, with the genre name above instead of a chip
 * row, newest first. The name comes from the server and is not translated (`RailTitle(name:)`),
 * hence `TvTheme.rail` and not `titleLarge`.
 */
@Composable
fun TvGenre(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    var title by remember(target.id) { mutableStateOf<List<GridTile>?>(null) }
    // `disrupted` means failed, empty means empty. `catch { emptyList() }` turned every network error
    // into "nothing in this genre", same as on the phone.
    var disrupted by remember(target.id) { mutableStateOf(false) }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    de.paulherter.swiftly.WatchStateChange(app) { attempt++ }
    LaunchedEffect(target.id, attempt) {
        disrupted = false
        try {
            title = JSONArray(withContext(Dispatchers.IO) { app.rk.genre(target.id).await() }).let { a -> (0 until a.length()).map { gridTileRead(a.getJSONObject(it)) } }
        } catch (e: CancellationException) { throw e } catch (_: Exception) {
            // What is already shown stays; the failure does not replace an existing list.
            if (title.isNullOrEmpty()) { disrupted = true; title = emptyList() }
        }
    }
    val list = title
    val focus = firstFocus(list != null)
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // Mirrors `GenreView.swift`: `withUnderRow: false`, as in the library grid.
        TvGrid(list.orEmpty(), focus = focus, open = open, loads = list == null, withUnderRow = false, header = {
            Column {
                Text(target.name, style = TvTheme.rail, color = Theme.font, maxLines = 1,
                     modifier = Modifier.padding(top = 48.dp, bottom = TvTheme.titleSpacing))
                if (disrupted) TvDisruption(app, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                else if (list != null && list.isEmpty()) {
                    TvEmpty(translated("Nichts in diesem Genre"),
                           translated("In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien."),
                           symbol = Glyph.Tag)
                }
            }
        })
    }
}
