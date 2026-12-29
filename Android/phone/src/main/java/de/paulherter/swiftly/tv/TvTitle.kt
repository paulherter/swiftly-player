package de.paulherter.swiftly.tv

import de.paulherter.swiftly.eachOnce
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
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.SwiftlyTokens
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
                 directPlayFlag: Boolean, hint: String?, /** One more tinted badge behind the facts: a Seerr title's state. */ mark: Pair<Glyph, String>? = null, buttonAlpha: () -> Float = { 1f }, modifier: Modifier = Modifier,
                 logo: String? = null, heroTrim: Dp = 0.dp,
                 /** "Regie" and the names under the description (tvOS `DetailHeader`), films only. */
                 directors: List<String> = emptyList(),
                 /** The backdrop drawn inside the scrolling content, top right (series page); `null`: `TvMain`'s fixed one stays. */
                 scrollingBackdrop: String? = null, backdropStand: String? = null, onDescriptionCut: (Boolean) -> Unit = {}, buttons: @Composable () -> Unit) {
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
            Backdrop(scrollingBackdrop, Modifier.align(Alignment.TopEnd).wrapContentHeight(Alignment.Top, unbounded = true), stand = backdropStand)
        }
        Column(Modifier.padding(start = TvTheme.edgePage, top = TvTheme.contentTop)) {
            // The description takes its own height, so the button row follows the text without a hole (tvOS `DetailView.block`).
            HeaderInfo(title, null, yearRuntime, rating, sharing, description, logo = logo, descriptionReserved = false,
                       onDescriptionCut = onDescriptionCut) {
                // The normal case says nothing (tvOS `DetailView`, the Direct Play sign is gone): only a title the server
                // converts gets the quiet "Umgewandelt".
                mark?.let { TvBadge(it.first, it.second) }
                if (!directPlayFlag && hint != null) TvMark(null, translated("Umgewandelt"), Theme.fontQuiet, Strength.Medium)
            }
            // tvOS `badgesPadding`, 16 pt; the line is as high as its own text.
            if (directors.isNotEmpty()) Row(Modifier.width(TvTheme.detailWidth).padding(top = 8.dp).height(TvTheme.directorHeight),
                                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(translated("Regie"), style = TvTheme.facts, color = Theme.fontQuiet, maxLines = 1)
                Text(directors.joinToString(", "), style = TvTheme.facts, color = Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Row(Modifier.padding(top = TvTheme.spacingAboveButtons).tvInFade(buttonAlpha), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp), content = { buttons() })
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
            TvBadge(Glyph.StarFilled, de.paulherter.swiftly.rustcore.ratingText(it, de.paulherter.swiftly.shared.Texts.language))
        }
        sharing?.takeIf { it.isNotBlank() }?.let { TvBadge(null, it) }
        if (own == null && (directPlayFlag || hint != null)) {
            TvMark(if (directPlayFlag) Glyph.Checkmark else Glyph.Warning, if (directPlayFlag) "Direct Play" else hint.orEmpty(),
                    if (directPlayFlag) Theme.accent else Theme.warning, if (directPlayFlag) Strength.Semibold else Strength.Normal)
        }
    }
}

/**
 * Rating and age rating: tvOS `ProofRow` draws them as `SwiftlyBadge(.tinted)`, a quiet tint without glass or edge. Word and star in the
 * secondary text colour, the fill the same colour at 15 %. tvOS pt / 2: 48 high, 20 padding, 26 pt text and star, gap 12, corner 12.
 */
@Composable
private fun TvBadge(symbolText: Glyph?, word: String) {
    val ink = TvTheme.badgeInk
    val shape = smoothRoundedShape((de.paulherter.swiftly.design.SwiftlyTokens.TV.Radius.small / de.paulherter.swiftly.design.SwiftlyTokens.TV.factor).dp)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.badgeGlyphGap),
        modifier = Modifier.height(TvTheme.badgeHeight).clip(shape).background(ink.copy(alpha = 0.15f)).padding(horizontal = TvTheme.badgeInner)) {
        symbolText?.let { Symbol(it, TvTheme.badgeGlyph, color = ink) }
        Text(word, style = TvTheme.facts, color = ink, maxLines = 1)
    }
}

/**
 * Mirrors `ProofMark` (`Sources/tvOS/Style.swift`): one shell for every chip of the info row. Neutral
 * chips (year, runtime, rating, age rating) are white text on white 12 %, Direct Play is accent text on
 * the quiet accent surface, other tones keep their 15 % tint. As high as the facts line it stands in (32 pt) with the
 * same 26 pt text, 16 pad, symbol 20, gap 8, corner 12 (tvOS pt / 2).
 */
@Composable
fun TvMark(symbolText: Glyph?, word: String, color: Color, strength: Strength = Strength.Semibold, digits: Boolean = false) {
    val neutral = color == Theme.fontQuiet
    val fill = when {
        color == Theme.accent -> Theme.accentQuiet
        else -> color.copy(alpha = 0.15f)
    }
    // One glass for every capsule on the TV: the neutral chips rest on the same `.knopf` glass as the round buttons and the
    // player controls, with their symbol and word pure white (`text.on-glass`); tinted ones keep their tint on a plain fill.
    val shape = smoothRoundedShape((de.paulherter.swiftly.design.SwiftlyTokens.TV.Radius.small / de.paulherter.swiftly.design.SwiftlyTokens.TV.factor).dp)
    val ink = if (neutral) de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color else color
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.markCharacterSpacing),
        modifier = Modifier.height(TvTheme.directorHeight).clip(shape)
            .then(if (neutral) Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Knopf, shape) else Modifier.background(fill))
            .padding(horizontal = TvTheme.markInner)) {
        symbolText?.let { Symbol(it, TvTheme.markCharacter, color = ink, strength = strength) }
        Text(word, style = TvTheme.facts.let { if (digits) it.copy(fontFeatureSettings = "tnum") else it },
             color = ink, maxLines = 1)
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
internal fun TvMoreButton(more: TvMore, select: (String) -> Unit) {
    val menu = rememberTvMenuFade(TV_MENU_MS)
    val opened = menu.opened
    /** The panel shows the devices of "Abspielen auf …" instead of the entries. */
    var onDevices by remember { mutableStateOf(false) }
    // Restore focus to the "..." button first, then close the menu. The other way round, removing
    // the focused row would drop focus onto the first focusable node briefly and a later restore
    // would show as a jump. The button owns its `FocusRequester`; `sharing` opens the locked exit
    // (`exit = Cancel` also blocks programmatic `requestFocus`).
    val button = remember { FocusRequester() }
    val sharing = remember { booleanArrayOf(false) }
    fun close() {
        if (!menu.opened) return
        sharing[0] = true
        runCatching { button.requestFocus() }
        menu.close()
    }
    Box {
        TvButton(null, Glyph.More, modifier = Modifier.focusRequester(button), height = TvTheme.playHeight, description = translated("Mehr")) {
            if (menu.opened) close() else { sharing[0] = false; onDevices = false; menu.open() }
        }
        if (menu.present) {
            // While it fades out, Back is swallowed: it must not leave the page.
            BackHandler(onBack = { close() })
            val first = remember { FocusRequester() }
            LaunchedEffect(onDevices, opened) { if (opened) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } } }
            // 8 dp below the button. Focusable while open, as in `TvCapsuleWithPanel`, otherwise keys bypass the menu.
            Popup(offset = IntOffset(0, with(LocalDensity.current) { (TvTheme.playHeight + 8.dp).roundToPx() }),
                  onDismissRequest = { close() }, properties = PopupProperties(focusable = opened)) {
                // Inside the panel: a clicked row must not register itself as the trigger in `FocusRemember`,
                // or the next close would restore focus to that row instead of the "..." button.
                CompositionLocalProvider(LocalWithinPanel provides true, de.paulherter.swiftly.design.LocalFocusHold provides !opened) {
                    // tvOS `ActionPanel`: 620 wide, `raised`, a hairline, 10 around rows of 72 (pt / 2 here).
                    Column(Modifier.graphicsLayer { alpha = menu.alpha.value }.width(310.dp).clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.raised)
                            .border(0.5.dp, Theme.margin, smoothRoundedShape(TvTheme.cornerArea)).padding(5.dp)
                            .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
                        val rows = if (onDevices) more.devices else more.choices
                        rows.forEachIndexed { i, e ->
                            key(e.value) {
                                TvMenuRow(e.text, if (i == 0) Modifier.focusRequester(first) else Modifier, symbol = if (onDevices) Glyph.Tv else more.icons[e.value]) {
                                    if (!menu.opened) return@TvMenuRow
                                    if (e.value == PLAY_ON_GROUP) onDevices = true
                                    else { close(); select(e.value) }
                                }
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
    val captionRoom = castCaptionRoom(folks)
    TvStrip(translated("Besetzung"), modifier, state = state,
            rowModifier = Modifier.focusProperties {
                enter = {
                    val info = state.layoutInfo
                    val middle = (info.viewportStartOffset + info.viewportEndOffset) / 2f
                    info.visibleItemsInfo.minByOrNull { kotlin.math.abs(it.offset + it.size / 2f - middle) }
                        ?.let { requesters.getOrNull(it.index) } ?: FocusRequester.Default
                }
            }.focusGroup()) {
        itemsIndexed(folks, key = { _, p -> p.rowKey }) { i, p -> TvCast(p, Modifier.focusRequester(requesters[i]), captionRoom) { open(p) } }
    }
}

/**
 * The height of the tallest caption among [folks]. A two-line name makes its tile taller, and the row is lazy and only as high as what is
 * on screen: with this room for every caption, scrolling a longer name in moves nothing below.
 */
@Composable
fun castCaptionRoom(folks: List<WithAct>): Dp {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = LocalDensity.current
    return remember(folks, density) {
        with(density) {
            val box = androidx.compose.ui.unit.Constraints(maxWidth = TvSpec.castWidth.roundToPx())
            folks.maxOfOrNull { p ->
                measurer.measure(castName(p.name, measurer, density) ?: p.name, TvTheme.tileCaption, maxLines = 2, constraints = box).size.height +
                    (p.role?.let { measurer.measure(it, castRole, maxLines = 1, constraints = box).size.height + castCaptionGap.roundToPx() } ?: 0)
            }?.toDp() ?: 0.dp
        }
    }
}

/** The role under a cast name: `caption.small` at the TV step (26 pt), without the tabular digits of a tile's facts. */
private val castRole = TvTheme.tileSubline.copy(fontFeatureSettings = null)
/** Between name and role (tvOS `captionGap`, 4 pt). */
private val castCaptionGap = 2.dp

/** The name broken by words for the cast column, or `null` where the text system wraps it itself ([wordFit]). */
private fun castName(name: String, measurer: androidx.compose.ui.text.TextMeasurer, density: androidx.compose.ui.unit.Density): String? =
    // A small reserve for rounding between this measure and the drawn text.
    wordFit(name, 2, with(density) { TvSpec.castWidth.toPx() }) { measurer.measure(it, TvTheme.tileCaption, softWrap = false, maxLines = 1).size.width * 1.02f }

/**
 * Mirrors `SwiftlyTileCaption.wordFit` (tvOS): greedy word wrap into at most [lines] lines. Words break only between words, and a double
 * name too wide for one line only at its own hyphen ("Anna-" / "Katharina"), never inside a part. When the text does not fit, the last
 * line ends with "…" after the last whole part. A first part wider than the column is left to the text system (`null`).
 */
internal fun wordFit(text: String, lines: Int, width: Float, measure: (String) -> Float): String? {
    // Pieces with what joins them to the next one: a space between words, nothing after a hyphen.
    val pieces = ArrayList<Pair<String, String>>()
    for (word in text.split(' ').filter { it.isNotEmpty() }) {
        if (measure(word) <= width || '-' !in word) pieces += word.replace('-', '\u2011') to " "
        else {
            val parts = word.split('-')
            parts.forEachIndexed { n, part -> pieces += if (n < parts.size - 1) part + "\u2011" to "" else part to " " }
        }
    }
    val first = pieces.firstOrNull() ?: return null
    if (measure(first.first) > width) return null
    val rows = arrayListOf(first.first)
    var joiner = first.second
    for ((piece, next) in pieces.drop(1)) {
        val joined = rows.last() + joiner + piece
        if (measure(joined) <= width) { rows[rows.size - 1] = joined; joiner = next; continue }
        if (rows.size < lines && measure(piece) <= width) { rows += piece; joiner = next; continue }
        var last = rows.last()
        while (measure("$last…") > width) {
            val cut = last.indexOfLast { it == ' ' || it == '\u2011' }
            if (cut < 0) break
            last = last.substring(0, cut)
        }
        rows[rows.size - 1] = "$last…"
        break
    }
    return rows.joinToString("\n")
}

/**
 * Mirrors `SwiftlyTile(person:)` on the TV: round, 66 dp (`tvPersonWidth`, 88 pt x 1.5 = 132 pt), below it the name in up to two lines
 * and the role in one. [captionRoom] is the height the row's tallest caption takes.
 */
@Composable
fun TvCast(p: WithAct, modifier: Modifier = Modifier, captionRoom: Dp = 0.dp, perform: () -> Unit) {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = LocalDensity.current
    val name = remember(p.name, density) { castName(p.name, measurer, density) }
    // The same focus look as every tile (`TvTile`): magnification, and the name steps from quiet to white
    // and drops with it.
    var lit by remember { mutableStateOf(false) }
    val drop by animateFloatAsState(if (lit) TvTheme.captionDrop.value else 0f,
        if (motionReduced()) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "castDrop")
    Column(modifier.width(TvSpec.castWidth), horizontalAlignment = Alignment.CenterHorizontally) {
        FocusArea(magnifier = TvTheme.focusMagnifierTile, focusChanged = { lit = it }, perform = perform) {
            // Without a picture the plain surface stands there, no symbol (tvOS `SwiftlyTile(person:)`).
            Box(Modifier.size(TvSpec.castWidth).clip(CircleShape).background(Theme.area).tvFocusLight(lit, CircleShape)) {
                ServerPicture(model = p.image, contentDescription = p.name, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            }
        }
        Column(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm)).heightIn(min = captionRoom).graphicsLayer { translationY = drop.dp.toPx() },
               horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(castCaptionGap)) {
            // Broken by words already: the text system must not wrap again.
            Text(name ?: p.name, style = TvTheme.tileCaption, color = if (lit) Theme.fontText else Theme.fontQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis,
                 softWrap = name == null, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
            p.role?.let { Text(it, style = castRole, color = Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis) }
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
    var cause by remember(target.id) { mutableStateOf<String?>(null) }
    /** Why the rows below got no answer; the page shows no notice for them, but asks again. */
    var bottomCause by remember(target.id) { mutableStateOf<String?>(null) }
    val run = rememberCoroutineScope()
    val playsNow = app.play.value != null

    val presses = remember(target.id) { PressedMarks() }

    suspend fun newLoad() {
        val begun = presses.loadBegins()
        try { t = presses.over(titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }), begun).also { app.titleCache[target.id] = it }; cause = null }
        catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    /**
     * Everything below the header arrives at once (mirrors iOS `ItemDetailView.bottomPresent`, like
     * `TitlePage.load` on the phone). Collection, similar, extras and cast used to arrive one by
     * one and push into the page, so focus could sit on a row that then moved down. Now the page
     * waits for all requests and fades the rows in together. If one fails, only its row is missing.
     */
    suspend fun load() {
        val begun = presses.loadBegins()
        coroutineScope {
            val a = async { try { titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }) }
                            catch (e: CancellationException) { throw e } catch (e: Exception) { cause = de.paulherter.swiftly.failureWord(e); null } }
            val b = async { try { de.paulherter.swiftly.TitleField.read(JSONObject(withContext(Dispatchers.IO) { app.rk.titleField(target.id).await() })) }
                            catch (e: CancellationException) { throw e } catch (e: Exception) { de.paulherter.swiftly.TitleField.failed(e) } }
            val d = async { collectionRailsLoad(app.rk, target.id) }
            val e = async { watchersLoad(app, target.id) }
            val read = a.await(); val surroundings = b.await(); val rails = d.await(); val seen = e.await()
            // No suspension point from here on: everything lands in the same frame.
            val new = read?.let { presses.over(it, begun) }
            new?.let { t = it; app.titleCache[target.id] = it; cause = null }
            bottomCause = surroundings.cause
            disrupted = new == null && t == null
            surroundings.similar?.let { similar = it }
            // Only what the server lists as extras; the trailer is not a tile of this row (tvOS `DetailView.extras` = `bottom.extras`).
            surroundings.extras?.let { extras = it }
            collections = rails
            watchers = seen
            bottomPresent = true
        }
    }
    LaunchedEffect(target.id) { load() }
    // All parts at once (F-433): collection, similar titles, extras and cast leave without a word.
    de.paulherter.swiftly.AsksWhenServerSilent(app, de.paulherter.swiftly.partsSilent(cause, bottomCause)) { load() }
    // After watching and after the end report (only then does the server know the position), reload
    // only the title.
    var hasPlay by remember(target.id) { mutableStateOf(false) }
    LaunchedEffect(target.id, playsNow, app.playbackEnded.intValue, app.watchStateChanged.intValue) {
        if (playsNow) hasPlay = true else if (hasPlay) newLoad()
    }
    /** The film did not come at all: the whole page is the notice (tvOS `DetailView`). */
    val gone = disrupted && t == null
    val main = firstFocus(!gone)
    val again = firstFocus(gone)
    var retrying by remember(target.id) { mutableStateOf(false) }
    /** The header cut the description; "Beschreibung" in the "..." menu shows it whole. */
    var descriptionCut by remember(target.id) { mutableStateOf(false) }
    var descriptionOpen by remember(target.id) { mutableStateOf(false) }
    /** Only a trailer the TV can play is offered in "Mehr" (tvOS `hasTrailer`). */
    var hasTrailer by remember(target.id) { mutableStateOf(false) }
    LaunchedEffect(target.id) { hasTrailer = trailerPlayable(app, target.id) }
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
    // The picture scrolls with the page, as on the series page (tvOS `DetailHeader.shell`).
    val backdropOwn = title?.let { it.backdrop ?: it.headerImage } ?: preOff?.backdrop
    TvScrollingBackdrop.claim()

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

    /** Switch first, then ask; if the server says no, only this mark goes back (the page may have loaded meanwhile), and the page says why. */
    fun press(mark: PageMark, an: Boolean, question: suspend () -> String) {
        t = t?.marked(mark, an)
        val press = presses.pressed(mark, an)
        run.launch {
            val reason = withContext(Dispatchers.IO) { question() }
            val now = if (reason.isNotEmpty()) presses.refused(press) else presses.saved(press)
            t = t?.marked(mark, now)
            if (reason.isNotEmpty()) message = errorString(reason)
            app.titleCache[target.id]?.let { app.titleCache[target.id] = it.marked(mark, now) }
        }
    }

    if (gone) {
        Box(Modifier.fillMaxSize().background(Theme.reason), contentAlignment = Alignment.Center) {
            TvDisruption(app, cause = cause, buttonModifier = Modifier.focusRequester(again), top = 0.dp, retrying = retrying,
                         retry = { run.launch { retrying = true; try { load() } finally { retrying = false } } })
        }
        return
    }
    Box(Modifier.fillMaxSize()) {
        TvSectionPage { a ->
                TvDetailHeader(name, factsLine ?: if (title != null) title.yearRuntime else preOff?.details.orEmpty(),
                             if (title != null) title.rating else preOff?.rating,
                             if (title != null) title.sharing else preOff?.sharing,
                             if (title != null) title.description else preOff?.description,
                             directPlayFlag = title?.proofShown == true && title.lossless,
                             hint = if (title?.proofShown == true && !title.lossless) title.method else null,
                             buttonAlpha = fadeInAlpha, modifier = Modifier.tvSection(a, "kopf", TvSectionKind.Header),
                             logo = if (app.settings.titleAsLogo) title?.logo else null, directors = title?.direction.orEmpty(),
                             scrollingBackdrop = backdropOwn, backdropStand = title?.tileImage, onDescriptionCut = { descriptionCut = it }) {
                    // Mirrors `DetailView.starte`: without a plan it reports instead of silently doing nothing.
                    TvButton(translated(if (de.paulherter.swiftly.KernRules.begun(title?.resumeFrom)) "Fortsetzen" else "Abspielen"), Glyph.Play, Modifier.focusRequester(main), play = true,
                            progress = title?.progress?.takeIf { title.resumeFrom != null },
                            // Long OK or the menu key: only the versions, the default checked. With one version the held OK is swallowed (a no-op),
                            // so only a normal press plays.
                            lengthy = de.paulherter.swiftly.versionMenu(app, title, target.id, title?.resumeFrom) ?: {}) {
                        if (title != null && (title.planPresent || title.seed)) de.paulherter.swiftly.playDefault(app, target.id, title.resumeFrom)
                        else message = translated("Der Server hat keine Datei zu diesem Titel.")
                    }
                    if (app.settings.watchlist) {
                        val marked = de.paulherter.swiftly.watchlistMark(title != null, title?.seed == true, bottomPresent, title?.remembered == true)
                        TvButton(null, if (marked == true) Glyph.BookmarkFilled else Glyph.Bookmark, height = TvTheme.playHeight,
                                description = translated("Merkliste"), active = marked == true) {
                            val an = de.paulherter.swiftly.watchlistPress(marked) ?: return@TvButton
                            press(PageMark.Watchlist, an) { app.rk.remember(target.id, an).await() }
                        }
                    }
                    // `TvMoreButton` instead of `app.sheet`: on tvOS the menu opens directly below the button, not as
                    // a panel on the right edge. See its doc comment.
                    val tt = title
                    if (tt != null) {
                        val watchedNow = tt.watched
                        val row = TvRowActions.forMovie(tt.planPresent, app.gemeinsam.value.mayCreate)
                        // Watched sits in the row (tvOS: Play, Merkliste, Gesehen, Mehr); "Von vorn" and Gemeinsam schauen are in Mehr.
                        val watchedSwap: () -> Unit = { press(PageMark.Watched, !watchedNow) { app.rk.watched(target.id, !watchedNow).await() } }
                        TvButton(null, if (watchedNow) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle, height = TvTheme.playHeight,
                                description = translated("Gesehen"), active = watchedNow, perform = watchedSwap)
                        val more = tvMore(app, series = false, planKnown = tt.planPresent, begun = tt.resumeFrom != null, together = row.together,
                                          trailer = hasTrailer, watched = watchedNow, descriptionCut = descriptionCut)
                        TvMoreButton(more) { choice ->
                            if (choice == TV_MORE_WATCHED) { watchedSwap(); return@TvMoreButton }
                            if (choice == TV_MORE_DESCRIPTION) { descriptionOpen = true; return@TvMoreButton }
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
                        TvButton(null, Glyph.More, height = TvTheme.playHeight, description = translated("Mehr")) {}
                    }
                }
                // tvOS `DetailView` (the iPad's order): cast, watched by, extras, collection, similar titles.
                if (bottomPresent) {
                    val folks = title?.actors.orEmpty()
                    if (folks.isNotEmpty()) TvCastStrip(folks, Modifier.tvEnters(bottomAlpha).tvSection(a, "besetzung")) { p ->
                        open(Destination(p.id, p.name, "Person", p.role, name))
                    }
                    TvWatchedBy(watchers, Modifier.tvEnters(bottomAlpha).tvSection(a, "gesehenvon"))
                    if (extras.isNotEmpty()) TvStrip(translated("Extras"), Modifier.tvEnters(bottomAlpha).tvSection(a, "extras")) {
                        items(extras, key = { it.rowKey }) { x -> TvTile(x.image, x.name, null, landscape = true) { app.play.value = PlayRequest(x.id, null) } }
                    }
                    // The collection above similar titles: it is the closer relation (`CollectionRail` in `TitleRails.swift`).
                    TvCollectionRail(collections, open) { i -> Modifier.tvEnters(bottomAlpha).tvSection(a, "sammlung$i") }
                    if (similar.isNotEmpty()) TvStrip(translated("Ähnliche Titel"), Modifier.tvEnters(bottomAlpha).tvSection(a, "aehnliche")) {
                        items(similar, key = { it.rowKey }) { k -> TvTitleTile(k, open) }
                    }
                }
                Spacer(Modifier.height(40.dp))
        }
        message?.let { text ->
            TvHintStrip(text, Modifier.align(Alignment.TopCenter).padding(top = 74.dp)) { message = null }
        }
        if (descriptionOpen) TvDescriptionFull(name, title?.description.orEmpty()) { descriptionOpen = false }
    }
}

/** The factor a line of [natural] width takes to fit into [room], never below [least]. */
internal fun tvFitting(natural: Float, room: Float, least: Float = 0.6f): Float =
    if (natural <= room || natural <= 0f) 1f else (room / natural).coerceAtLeast(least)

/** "24. Juni 1962" in the device language, same conversion as `PersonPage.longDate`. */
private fun tvLongDate(iso: String): String? =
    runCatching { LocalDate.parse(iso).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG)) }.getOrNull()

/** The text column of the person page (tvOS `PersonView.block`, 1000 pt). */
private val personText = 500.dp
/** The person page's header zone: the first row's heading stands 308 dp below the top (tvOS 616 pt), its strip brings its own gap along. */
private val personHeader = 308.dp - (TvTheme.railsSpacing - TvTheme.railsPadding)

/**
 * Mirrors tvOS `PersonView`, built like a detail page: round picture, name, birth, place, role in
 * the accent color. The banner is the first landscape image and stays.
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
    var cause by remember(target.id) { mutableStateOf<String?>(null) }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    de.paulherter.swiftly.WatchStateChange(app) { attempt++ }
    LaunchedEffect(target.id, attempt) {
        failed = false
        try { state = personLoad(app, target).also { app.peopleCache[target.id] = it } }
        catch (e: CancellationException) { throw e } catch (e: Exception) { cause = de.paulherter.swiftly.failureWord(e); failed = true }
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
            withContext(Dispatchers.IO) { app.seerr.ready().lists().personCredits(tmdb.toLong()) }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val seerrReady = requestable != null || !seerrPresent || (s != null && tmdb == null)
    // The page's own answer ends after sixty titles; the row's end asks the core for the next sixty (tvOS `PersonView`, `titleVisible`).
    val later = remember(target.id) { personLater(app, target) }
    val titles = later.row(s?.title.orEmpty())
    // The banner stays on the first picture (tvOS `PersonView`: `bannerPoint = 0`).
    val banner = s?.banner?.firstOrNull()
    val focus = firstFocus(s != null || failed)

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // Mirrors `PersonView` `.imageReason(url: bannerNow)`: the background follows the landscape image.
        TvImageReason(banner)
        Backdrop(banner, Modifier.align(Alignment.TopEnd))
        // Mirrors `HeaderShadow()` as on Start and Detail. The background of this page is opaque, so
        // without it the shadow vanished abruptly on opening a person.
        Box(Modifier.fillMaxWidth()) { HeaderShadow() }
        TvSectionPage { a ->
                // tvOS puts `.padding(.top, 140 + headerOffsetDetail)` inside `.frame(height: heroHeightDetail)`: the `Box` carries
                // the zone's height and the `Row` the padding.
                Box(Modifier.fillMaxWidth().height(personHeader)) {
                    Row(Modifier.padding(start = TvTheme.edgePage, top = 98.dp),
                        horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.lg))) {
                        Box(Modifier.size(TvTheme.posterWidth).clip(CircleShape).background(Theme.area), contentAlignment = Alignment.Center) {
                            Symbol(Glyph.PersonFilled, 33.dp, color = Theme.fontVeryQuiet)
                            ServerPicture(model = s?.image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                        }
                        Column(Modifier.width(personText)) {
                            // A long name grows smaller, down to 60 %, before it is cut (tvOS `minimumScaleFactor(0.6)`).
                            val measurer = androidx.compose.ui.text.rememberTextMeasurer()
                            val room = with(LocalDensity.current) { personText.toPx() }
                            val step = remember(target.name, room) {
                                tvFitting(measurer.measure(target.name, TvTheme.titleLarge, softWrap = false, maxLines = 1).size.width.toFloat(), room)
                            }
                            Text(target.name, style = TvTheme.titleLarge.copy(fontSize = TvTheme.titleLarge.fontSize * step), color = Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            // Two lines as on tvOS (`PersonView.block`): birth date and place in their own `VStack`, not
                            // joined with "·".
                            val birth = s?.born?.let(::tvLongDate)?.let { translated("Geboren %@", it) }
                            Column(Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs))) {
                                Text(birth.orEmpty(), style = TvTheme.tileCaption, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(s?.place.orEmpty(), style = TvTheme.tileCaption, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (!target.role.isNullOrEmpty() && target.origin != null) {
                                Text(translated("%@ in %@", target.role, target.origin), style = TvTheme.tileCaption,
                                     color = Theme.accent, maxLines = 1, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.xs)))
                            }
                            s?.description?.let { Text(it, style = TvTheme.flowText, color = Theme.fontVeryQuiet, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm))) }
                        }
                    }
                }
                // Without year, with badge, like `TitleStrip` on tvOS (`withUnderRow: false`,
                // `mark: DisplayRules.tileMark(...)`). The badge is already in the JSON, same rule as the
                // library grid.
                // The heading stands from the start and the row keeps its place while the titles are on their way.
                if (s == null && !failed) TvStrip(translated("Auf deinem Server")) { item { Spacer(Modifier.size(TvTheme.posterWidth, TvTheme.posterHeight + TvTheme.captionTop + TvTheme.captionLine)) } }
                else if (s != null && s.title.isNotEmpty()) TvStrip(translated("Auf deinem Server"), Modifier.tvSection(a, "server", TvSectionKind.NearHeader)) {
                    items(titles.size, key = { titles[it].rowKey }) { i ->
                        if (i == titles.lastIndex) LaunchedEffect(titles.size) { seerrRun.launch { later.next() } }
                        TvTitleTile(titles[i], open, if (i == 0) Modifier.focusRequester(focus) else Modifier)
                    }
                }
                requestable?.takeIf { it.isNotEmpty() }?.let { list ->
                    TvStrip(translated("Kann angefragt werden"), Modifier.tvSection(a, "anfragbar",
                               if (s?.title.isNullOrEmpty()) TvSectionKind.NearHeader else TvSectionKind.Flush)) {
                        items(list.eachOnce(), key = { it.key }) { t ->
                            TvSeerrTile(t) { seerrRun.launch { openSeerrCard(app, t, open) } }
                        }
                    }
                }
                // Failed is not empty: "Nothing else on your server with ..." is a statement about the
                // library, and nobody checked if the server did not answer.
                if (s == null && failed) {
                    TvDisruption(app, cause = cause, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                } else if (s != null && s.disrupted && s.title.isEmpty()) {
                    TvDisruption(app, cause = s.cause, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                } else if (s != null && seerrReady && s.title.isEmpty() && requestable.orEmpty().isEmpty()) {
                    Text(translated("Auf deinem Server gibt es sonst nichts mit %@.", target.name), style = TvTheme.tileCaption, color = Theme.fontQuiet,
                         modifier = Modifier.padding(start = TvTheme.edgePage, top = tvDp(SwiftlyTokens.TV.Spacing.lg)))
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
    val state = remember(target.id) { de.paulherter.swiftly.GenreState { since, count -> app.rk.genrePage(target.id, since, count).await() } }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    val run = rememberCoroutineScope()
    de.paulherter.swiftly.WatchStateChange(app) { attempt++ }
    LaunchedEffect(state, attempt) { state.load() }
    val focus = firstFocus(!state.loads)
    val pages = remember(state) { TvMorePages(state) }
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // Mirrors `GenreView.swift`: `withUnderRow: false`, as in the library grid.
        TvGrid(state.items, { run.launch { pages.ask { state.loadMore() } } }, focus, open, paged = state, loads = state.loads, withUnderRow = false, moreFailed = pages.failed, header = {
            Column {
                Text(target.name, style = TvTheme.rail, color = Theme.fontText, maxLines = 1,
                     modifier = Modifier.padding(top = 48.dp, bottom = TvTheme.titleSpacing))
                if (state.disrupted) TvDisruption(app, cause = state.cause, buttonModifier = Modifier.focusRequester(focus), retry = { attempt++ })
                else if (state.items.isEmpty() && !state.loads) {
                    TvEmpty(translated("Nichts in diesem Genre"),
                           translated("In diesem Genre gibt es auf deinem Server gerade keine Filme und Serien."),
                           symbol = Glyph.Tag, button = translated("Aktualisieren") to { attempt++ }, buttonModifier = Modifier.focusRequester(focus))
                }
            }
        })
    }
}
