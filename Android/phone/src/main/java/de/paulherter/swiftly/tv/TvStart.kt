package de.paulherter.swiftly.tv

import de.paulherter.swiftly.KernRules
import de.paulherter.swiftly.rustcore.RuleTileTarget

import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.positionInParent
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import kotlinx.coroutines.CoroutineScope
import kotlin.math.roundToInt
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Mirrors iOS `Backdrop` / `BackdropsFade`: the landscape backdrop at the top right, fading out
 * towards the text and downwards into the background. Home, title, series and person pages share it.
 *
 * One alpha mask, no overlay painted in `Theme.reason`. Two gradients from `Theme.reason` to
 * transparent drawn over the image assume a flat page background; once `TvImageReason` tints the
 * background after the backdrop, the image ended in a hard edge at the left and bottom where the
 * overlay hit the tinted background in the wrong colour.
 *
 * tvOS uses `BackdropsFade` (`Sources/tvOS/TVComponents.swift`) as a mask: the image itself turns
 * transparent at the left and bottom, and whatever lies behind shows through, in any colour.
 * Rebuilt with `graphicsLayer(compositingStrategy = Offscreen)` (`BlendMode.DstIn` needs its own
 * layer, otherwise it affects everything below instead of just this image) and two `drawRect`
 * calls with `DstIn` instead of SwiftUI's two `.mask` calls. Same anchors as on iOS.
 */
@Composable
fun Backdrop(image: String?, modifier: Modifier = Modifier, duration: Int = 400,
             /** The tile's picture (its memory key): it stands in until the wide one is there (tvOS `Backdrop.stand`). */
             stand: String? = null) {
    val context = androidx.compose.ui.platform.LocalContext.current
    Crossfade(image, animationSpec = tween(duration, easing = TvSpec.easeInOutCurve), label = "kulisse", modifier = modifier.size(590.dp, 350.dp)) { url ->
        Box(Modifier.fillMaxSize()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    // Horizontal: transparent at the left, fully visible at the right (first mask of
                    // `BackdropsFade`, `.leading` to `.trailing`).
                    drawRect(Brush.horizontalGradient(
                        0.00f to Color.White.copy(alpha = 0.00f),
                        0.15f to Color.White.copy(alpha = 0.05f),
                        0.29f to Color.White.copy(alpha = 0.22f),
                        0.45f to Color.White.copy(alpha = 0.50f),
                        0.57f to Color.White.copy(alpha = 0.75f),
                        0.70f to Color.White.copy(alpha = 0.90f),
                        0.85f to Color.White.copy(alpha = 0.98f),
                        1.00f to Color.White.copy(alpha = 1.00f),
                    ), blendMode = BlendMode.DstIn)
                    // Vertical: fully visible at the top, transparent at the bottom (second mask of
                    // `BackdropsFade`, `.top` to `.bottom`).
                    drawRect(Brush.verticalGradient(
                        0.00f to Color.White.copy(alpha = 1.00f),
                        0.50f to Color.White.copy(alpha = 1.00f),
                        0.60f to Color.White.copy(alpha = 0.88f),
                        0.70f to Color.White.copy(alpha = 0.62f),
                        0.80f to Color.White.copy(alpha = 0.34f),
                        0.89f to Color.White.copy(alpha = 0.14f),
                        0.95f to Color.White.copy(alpha = 0.04f),
                        1.00f to Color.White.copy(alpha = 0.00f),
                    ), blendMode = BlendMode.DstIn)
                }) {
            val model = remember(url, stand) {
                if (stand == null || url == null) url
                else coil3.request.ImageRequest.Builder(context).data(url).placeholderMemoryCacheKey(HeldPicture.memoryName(stand)).build()
            }
            ServerPicture(model = model, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
    }
}

/**
 * A page that draws the backdrop inside its own scrolling content (series page) claims it here; `TvBackdropsLayer` then keeps
 * the tinted ground, the header shadow and everything else, and leaves out its fixed copy. Released when the page goes.
 */
object TvScrollingBackdrop {
    var claimed by mutableStateOf(false)
        private set
    private var holders = 0

    @Composable
    fun claim() {
        // A page on its way out gives the fixed picture back at once, so the page below has its own from the first frame.
        if (LocalPageLeaving.current) return
        DisposableEffect(Unit) {
            holders++; claimed = true
            onDispose { holders--; claimed = holders > 0 }
        }
    }
}

/**
 * No tvOS counterpart: SwiftUI has no built-in "bring the focused view into view" for custom
 * lists. Compose reports a request to every enclosing scroll container on each focus change,
 * vertical and horizontal. On a TV (`leanback` feature) the system default is a pivot behaviour
 * that keeps the focused item at 30 % height even when it is already fully visible.
 * `PivotBringIntoViewSpec` itself is `internal` since Foundation 1.7, hence
 * `TvRailsBringIntoView` below as a slim rebuild of the same calculation.
 *
 * When focus moves horizontally inside a `LazyRow` (the focus zoom grows the tile), the growing
 * tile reports again at every intermediate step to the vertical ancestor, the home `LazyColumn`,
 * which snaps it back to 30 %. That is the up-and-down jitter on every left/right press within a row.
 *
 * The vertical row change already has its own deliberate motion via
 * `listsState.animateScrollToItem(...)`, so the built-in bring-into-view is switched off
 * entirely (always 0) around the `LazyColumn`. Inside each `LazyRow`, `TvRailsBringIntoView`
 * applies again so the next tile scrolls along horizontally.
 */
@OptIn(ExperimentalFoundationApi::class)
object TvNoVerticalRightsBringIntoView : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float) = 0f
}

/**
 * Rebuild of the pivot behaviour every `LazyRow` had by default before `LocalBringIntoViewSpec`
 * was overridden: the focused tile moves to 30 % of the strip width, not all the way to the edge,
 * so the next tile stays visible on the right. If the tile no longer fits there (wider than the
 * strip), its end aligns with the strip edge instead of the pivot, as in the system behaviour.
 */
@OptIn(ExperimentalFoundationApi::class)
object TvRailsBringIntoView : BringIntoViewSpec {
    private const val pivot = 0.3f
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        if (containerSize <= 0f) return 0f
        val idealPreEdge = pivot * containerSize
        val spaceAfter = containerSize - idealPreEdge
        val targetPreEdge = if (size <= containerSize && spaceAfter < size) containerSize - size else idealPreEdge
        return offset - targetPreEdge
    }
}

/**
 * Like `TvRailsBringIntoView`, but a fully visible tile stays put. Episode row of the series
 * page: moving down from the header lands focus on the tile closest below the button, the first
 * visible one. The pivot then pushed it to 30 % width, the row moved one episode to the right, and
 * the next down press found the previous episode under the button (4, 3, 2, 1). Now the row only
 * moves if the tile is not fully in view; then it goes to the pivot as before.
 */
@OptIn(ExperimentalFoundationApi::class)
object TvStaticRail : BringIntoViewSpec {
    override fun calculateScrollDistance(offset: Float, size: Float, containerSize: Float): Float {
        if (containerSize <= 0f) return 0f
        // The page margin (the strip's own edge padding) counts as part of "in view": a tile that hugs the screen edge is moved in.
        val margin = containerSize * 0.042f
        if (offset >= margin * 0.5f && offset + size <= containerSize - margin * 0.5f) return 0f
        // **One tile per press, not one screen at a time.** A tile that is only partly in view (the next one at the edge) used to be
        // sent to the 30 % pivot: three presses did nothing, the fourth threw the whole row about four tiles left, then the same again
        // on the way back. That was the choppy sideways scroll of the series page ("sehr stockig"). Now the row moves just
        // far enough for the tile to stand whole with the page margin beside it, so every press moves it one step, like tvOS' focus scroll.
        // A tile that is not in view at all (the running episode far down the row) still goes to the pivot.
        val seen = offset < containerSize && offset + size > 0f
        if (!seen) return TvRailsBringIntoView.calculateScrollDistance(offset, size, containerSize)
        return if (offset < margin * 0.5f) offset - margin else offset + size - (containerSize - margin)
    }
    /** One curve for every step, whatever the press rate (`TvTheme.focusCurve`, 320 ms); the default spring restarted at each press. */
    override val scrollAnimationSpec: androidx.compose.animation.core.AnimationSpec<Float> =
        androidx.compose.animation.core.tween(320, easing = TvTheme.focusCurve)
}

/** How a section comes into view on focus entry; see `TvSections.enter`. */
enum class TvSectionKind {
    /** Header with button row: page fully at the top, full header visible. */
    Header,
    /** Section flush at the top (with `TvSections.rand`), not beyond `maxValue` at the page end. */
    Flush,
    /**
     * First section of a page without a focusable header (person, Seerr without request button):
     * scroll as little as possible so its bottom edge is visible; the header stays visible.
     */
    NearHeader,
}

/**
 * Mirrors the tvOS focus engine with `focusSection` on `DetailView` / `SeriesView` /
 * `PersonView` / `SeerrDetailView`: when focus enters a section, the whole section is clear
 * (row title, tiles, caption incl. focus-zoom margin); back in the button row the page is fully
 * at the top again.
 *
 * Compose's default "only as far as needed" calculation (`TvAbschnittsweisesBringIntoView`)
 * works with the focused element, not the section: scrolling down cut off the names below the
 * cast images, scrolling up only brought the play button into view and never the title and
 * description above it. So vertical bring-into-view is fully off on these pages
 * (`TvNoVerticalRightsBringIntoView`); each section reports its position and scrolls itself on
 * entry (`hasFocus` changes). Left/right inside moves nothing.
 */
class TvSections internal constructor(val scroll: ScrollState, private val run: CoroutineScope, private val edgePx: Float) {
    internal var content: LayoutCoordinates? = null
    internal var window = 0
    private val situations = HashMap<String, LayoutCoordinates>()
    private var active: String? = null

    private val heights = HashMap<String, Int>()

    internal fun status(key: String, c: LayoutCoordinates, art: TvSectionKind) {
        situations[key] = c
        val before = heights.put(key, c.size.height)
        // A section that grows under the focus (the episodes give way to "Server ist abgetaucht" with its button) is cleared again.
        if (art == TvSectionKind.NearHeader && active == key && before != null && c.size.height > before) settle(key, art)
    }
    internal fun leave(key: String) { if (active == key) active = null }

    internal fun enter(key: String, art: TvSectionKind) {
        if (active == key) return
        active = key
        settle(key, art)
    }

    private fun settle(key: String, art: TvSectionKind) {
        val target = if (art == TvSectionKind.Header) 0f else {
            val c = situations[key] ?: return
            val i = content ?: return
            if (!c.isAttached || !i.isAttached || window <= 0) return
            // Both coordinates are in the scrolled content, so the distance does not depend on the scroll position.
            val top = i.localPositionOf(c, Offset.Zero).y
            val bottom = top + c.size.height
            if (art == TvSectionKind.Flush) top - edgePx else bottom - window
        }
        val should = target.roundToInt().coerceIn(0, scroll.maxValue)
        if (should != scroll.value) run.launch { scroll.animateScrollTo(should, tween(TvTheme.sectionDuration, easing = TvTheme.focusCurve)) }
    }
}

/**
 * The scrolling column for `TvDetail`, `TvSeries`, `TvPerson`, `TvSeerrDetailPage`. Vertical
 * bring-into-view is off; `TvStrip` and the episode strip set `TvRailsBringIntoView` again inside.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvSectionPage(content: @Composable ColumnScope.(TvSections) -> Unit) {
    val scroll = rememberScrollState()
    val run = rememberCoroutineScope()
    val margin = with(LocalDensity.current) { 12.dp.toPx() }
    val sections = remember(scroll) { TvSections(scroll, run, margin) }
    CompositionLocalProvider(LocalBringIntoViewSpec provides TvNoVerticalRightsBringIntoView) {
        Column(Modifier.fillMaxSize().onSizeChanged { sections.window = it.height }
                   .verticalScroll(scroll).onGloballyPositioned { sections.content = it }) {
            content(sections)
        }
    }
}

/** Reports position and focus entry of a section to `TvSections`. */
fun Modifier.tvSection(sections: TvSections, key: String, art: TvSectionKind = TvSectionKind.Flush): Modifier =
    this.onGloballyPositioned { sections.status(key, it, art) }
        .onFocusChanged { if (it.hasFocus) sections.enter(key, art) else sections.leave(key) }

/** The poster as the head's picture, for a title with nothing landscape: asked for at the head's height, not the tile's (blurred when enlarged). */
internal fun headPicture(poster: String?): String? = poster?.replace(Regex("([?&]maxHeight=)\\d+"), "$11200")

/** The head's picture of a tile: the model's wide one, else the tile's own wide one, else its poster. */
internal fun headAddress(wide: String?, tile: Tile): String? = wide ?: tile.landscape ?: headPicture(tile.poster)

/**
 * The facts line of the home header (tvOS `HeaderInfo.factsWords`): a film or series reads the core's line of its own page;
 * an episode says where it stands, "S5 · E1 · episode title", without the year the tile's details row also carries.
 */
internal fun homeFacts(k: Tile, own: String?): String? {
    if (k.type != "Episode") return own ?: k.detailsRow
    // **Only the code and the name, never the length**: the tile's details row reads "S5 · E1 · 2021 · 42 min", and the time left is on the
    // tile below (tvOS `HeaderInfo.factsWords`: "S1 · F2 · name"). The code is the row's leading parts, a letter and a number each ("S5", "E1");
    // the year and the length after them are not part of it, and a row without a code starts with the year.
    val code = k.detailsRow?.split(" · ")?.map { it.trim() }?.takeWhile { EPISODE_CODE_PART.matches(it) }.orEmpty()
    return (code + listOfNotNull(k.episodeName?.takeIf { it.isNotBlank() })).joinToString(" · ").ifEmpty { null }
}

private val EPISODE_CODE_PART = Regex("^\\p{L}{1,3}\\s?\\d+$")

/**
 * Mirrors `HeaderInfo` in `Sources/tvOS/TVComponents.swift`: one source for home, movie page
 * and series page, otherwise they drift apart (`loadMore()` and `Titelangaben` did that before).
 * Title, optional second line (episode title), then a line "code · year · runtime" with rating
 * and certification, then the description. Always three lines, two with a second line, so the
 * button row (detail) or the rows (home) sit at the same place on every page.
 *
 * `closing` corresponds to tvOS' `@ViewBuilder var closing`: `TvRemainingTimeMark` on home, a
 * direct-play `TvProofRow` on movie and series pages; one function, no second layout.
 * `TvDetailHeader` (`TvTitle.kt`) calls the same function.
 */
@Composable
fun HeaderInfo(title: String, secondLine: String?, detailsRow: String?, rating: Double?,
                 sharing: String?, description: String?, modifier: Modifier = Modifier,
                 logo: String? = null,
                 /** Start keeps two lines for the description and one for the title; a title page lets the description take its own height
                  *  and a long name a second line (tvOS `part: .description`, `TitleMark(slot: .wrapping)`). */
                 descriptionReserved: Boolean = true,
                 /** Whether the two lines cut the description; the "..." menu then offers the whole text. */
                 onDescriptionCut: (Boolean) -> Unit = {}, closing: @Composable () -> Unit = {}) {
    Column(modifier.width(TvTheme.detailWidth)) {
        // With 'title as logo' (Settings, Appearance) the logo goes here. The slot keeps its 31 dp (62 pt);
        // a taller logo grows upwards into the free space and pushes nothing below.
        // A title page's long name takes a second line; its first line stands where Start has its only one ([tvTitleSlot]).
        val grows = !descriptionReserved && logo == null
        Box(if (grows) Modifier.tvTitleSlot(TvTheme.titleSlot)
            else Modifier.height(TvTheme.titleSlot).wrapContentHeight(Alignment.Bottom, unbounded = true)) {
            TitleMark(title, logo, row = 28.dp) {
                Text(title, style = TvTheme.infoTitle, color = Theme.fontText, maxLines = if (descriptionReserved) 1 else 2, overflow = TextOverflow.Ellipsis,
                     // The Android line box holds the letters 1.5 dp higher than tvOS; only the picture moves, the slot stays.
                     modifier = Modifier.heightIn(min = TvTheme.titleSlot).offset(y = 1.5.dp))
            }
        }
        secondLine?.let {
            // Design: 30/600 fontQuiet, mt 8, 36 high.
            Text(it, style = TvTheme.infoSecondRow, color = Theme.fontQuiet, maxLines = 1,
                 overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 4.dp).height(18.dp))
        }
        // Fixed 22 dp, content may overflow. tvOS: `.frame(height: markHeight)`; with `heightIn(min = ...)` the row
        // grew with a taller badge and pushed description and button row lower than on home.
        // `wrapContentHeight(unbounded = true)` measures the row without a height limit but reports only 22 dp.
        // In the middle of its slot whatever stands in it: a line without badges is lower than the slot and hung from its top, 3 dp higher than
        // with them, so it dropped when stars and age rating arrived on a title page.
        Box(Modifier.padding(top = TvTheme.detailsPadding).height(TvTheme.markHeight), contentAlignment = Alignment.CenterStart) {
        Row(Modifier.wrapContentHeight(Alignment.CenterVertically, unbounded = true), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(TvTheme.detailsSpacing)) {
            // The facts as one quiet line, then the badges (tvOS `DetailsRail(inline:)`: `markFont`, labelTile at the TV step).
            // **The facts give way, the badges never do** (tvOS: the facts text is cut, the badges are `fixedSize`): a long episode title
            // used to push the stars and the age rating out of the column. A weighted child is measured after the unweighted ones.
            detailsRow?.takeIf { it.isNotBlank() }?.let {
                Text(it, style = TvTheme.facts, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.weight(1f, fill = false))
            }
            // Rating and certification appear on every page, home and detail; only the direct-play
            // evidence is detail-only and comes via `closing`.
            TvProofRow(directPlayFlag = false, hint = null, rating = rating, sharing = sharing)
            closing()
        }
        }
        // Two lines always (design body 30/400, line height 1.45), white as on tvOS; mt 22 without, 20 with an episode title.
        Text(description.orEmpty(), style = TvTheme.flowText, color = Theme.fontText,
             maxLines = 2, overflow = TextOverflow.Ellipsis, onTextLayout = { onDescriptionCut(it.multiParagraph.didExceedMaxLines) },
             modifier = Modifier.padding(top = if (secondLine == null) TvTheme.descriptionGap else TvTheme.descriptionGap - 7.dp)
                 .then(if (descriptionReserved) Modifier.height(TvTheme.descriptionHeight(2))
                       // Own height; no text at all is no height (an empty tvOS `Text` is zero high, the padding above stays).
                       else if (description.isNullOrEmpty()) Modifier.height(0.dp)
                       else Modifier.heightIn(max = TvTheme.descriptionHeight(2))))
    }
}

/**
 * The title's slot on a title page. The type's line box is a little taller than the slot and hangs out of it at the top, on Start and here alike:
 * a slot that grew to the line box put the title and everything below it 3 px lower than on Start, and the change between the two pages wobbled.
 * Only a second line makes the slot taller.
 */
internal fun Modifier.tvTitleSlot(slot: Dp): Modifier = layout { measurable, constraints ->
    val placed = measurable.measure(constraints.copy(minHeight = 0, maxHeight = androidx.compose.ui.unit.Constraints.Infinity))
    val (height, top) = tvTitleSlotOf(placed.height, slot.roundToPx())
    layout(placed.width, height) { placed.place(0, top) }
}

/** Height of the slot and where the text starts in it, for a text of one or two lines ([tvTitleSlot]). */
internal fun tvTitleSlotOf(text: Int, slot: Int): Pair<Int, Int> {
    val lines = if (text > slot * 3 / 2) 2 else 1
    val out = (text / lines - slot).coerceAtLeast(0)
    return if (lines == 1) slot to slot - text else (text - out) to -out
}

/**
 * Mirrors `RemainingTimeMark` in `Sources/tvOS/TVComponents.swift`: "12 minutes left" with a clock,
 * "watched" with a checkmark, otherwise nothing.
 */
@Composable
fun TvRemainingTimeMark(remainingTime: String?, watched: Boolean) {
    val (symbol, text) = when {
        remainingTime != null -> Glyph.Clock to remainingTime
        watched -> Glyph.Checkmark to translated("Gesehen")
        else -> return
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        // Design: 24/600 accent, symbol 24, gap 8.
        Symbol(symbol, 12.dp, color = Theme.accent, strength = Strength.Semibold)
        Text(text, style = TvTheme.mark.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = Theme.accent, maxLines = 1)
    }
}

/** What an episode's header takes from its series: stars, age rating, logo and, when the episode has no text of its own, the description. */
internal data class TvSeriesFacts(val rating: Double?, val sharing: String?, val logo: String?, val description: String?)

/** The same from the core's facts of the series (tvOS `HomePageModel.seriesFacts(for:)`), until the series itself is loaded. */
internal fun seriesFactsOf(d: de.paulherter.swiftly.rustcore.TileDetails?, logo: (String, String?) -> String?): TvSeriesFacts? =
    d?.let { TvSeriesFacts(it.communityRating, it.ageRating?.takeIf(String::isNotBlank), logo(it.id, it.logoImageTag), it.overview?.takeIf(String::isNotBlank)) }

/**
 * The header zone's facts per title: what the core kept from before stands in the first frame, the server's answer replaces it
 * (tvOS `HomePageModel.headerDetails`). A kept title is still asked for: only [answered] ones are not.
 */
internal data class TvHeaderDetails(val shown: Map<String, de.paulherter.swiftly.rustcore.TileDetails> = emptyMap(), val answered: Set<String> = emptySet()) {
    fun withKept(kept: Map<String, de.paulherter.swiftly.rustcore.TileDetails>) = copy(shown = kept + shown)
    fun toAsk(ids: List<String>) = ids.filter { it !in answered }
    fun withAnswer(fresh: Map<String, de.paulherter.swiftly.rustcore.TileDetails>) = TvHeaderDetails(shown + fresh, answered + fresh.keys)
}

/** One tile a row has on screen: its place in the row, its left edge from the first tile's resting place, its width. */
internal class TvRowTile(val index: Int, val offset: Int, val size: Int)

/**
 * **Where Up and Down land in a Start row** (tvOS `HomeView`, `frontmostMark`): the tile at the row's front, not the one under the tile just
 * left. The front is the first tile that stands whole from the page edge on; a row caught between two tiles takes the first it shows.
 */
internal fun tvFrontTile(seen: List<TvRowTile>, end: Int): Int? =
    (seen.firstOrNull { it.offset >= -1 && it.offset + it.size <= end } ?: seen.firstOrNull())?.index

/** The rows of the TV's Start page: the same calculation as on the phone, the iPhone and the Apple TV (`HomeVm`). */
internal suspend fun tvHomeRows(core: de.paulherter.swiftly.rustcore.Core, account: de.paulherter.swiftly.rustcore.AccountRef,
                                wish: de.paulherter.swiftly.HomeVmFeed.Wish): de.paulherter.swiftly.HomeVmFeed.Answer =
    de.paulherter.swiftly.HomeVmFeed.load(core, account, wish)

/** The tile with what only the header zone reads (tvOS `Item.withHeaderFacts`); unchanged until the core's answer is there. */
private fun Tile.withHeader(d: de.paulherter.swiftly.rustcore.TileDetails?): Tile =
    if (d == null) this else copy(rating = d.communityRating, sharing = d.ageRating, description = d.overview)

/**
 * Mirrors tvOS `HomeView`: a fixed header zone with the rows below. The header zone shows what
 * currently has focus; the image changes after 250 ms and fades for 300 ms, the text changes
 * immediately. Rows and their order come from the package as on the phone.
 *
 * Four states, as on tvOS: loading (two placeholder rows, one landscape), disturbed (server not
 * answering, with "try again"), empty (no content at all) and the rows themselves.
 */
@OptIn(ExperimentalComposeUiApi::class, ExperimentalFoundationApi::class)
@Composable
fun TvStartPage(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val e = app.settings
    val seerrFlow = remember(app) { app.seerrHomeFlow() }
    var rails by remember { mutableStateOf(app.startRails) }
    var disrupted by remember { mutableStateOf(false) }
    // Why the core says the page has no answer (`homeFailure`), for "the server does not answer over rows that are already there".
    var failure by remember { mutableStateOf<String?>(null) }
    val run = rememberCoroutineScope()
    // How many loads are on their way; see `StartPage`: the lifecycle effect fires on the first composition too.
    var running by remember { mutableIntStateOf(0) }
    // Focus bookkeeping for reloads (see `focusAfterReload`): whether a tile in the rows holds focus right now, where it
    // lies ("row|id", as in `lastAtTitle`), and where it must go after the rows were replaced.
    var rowsFocused by remember { mutableStateOf(false) }
    var lastAtTitle by rememberSaveable { mutableStateOf<String?>(null) }
    var focusWant by remember { mutableStateOf<String?>(null) }

    /** [alone]: the media server's rows without the Seerr block, which has its own state. */
    suspend fun load(quiet: Boolean = false, alone: Boolean = false) {
        // An account switch in progress does the loading; returning to the page does not (it would fetch the old account).
        if (de.paulherter.swiftly.AccountSwitchTransition.waits && !de.paulherter.swiftly.AccountSwitchTransition.switched) return
        running++
        val shelfTurn = app.tvShelfTurn()
        if (!alone) run.launch { seerrFlow.load() }
        val key = de.paulherter.swiftly.startKey(e)
        try { runCatching {
            // The core's `HomeVm`, the model the Apple TV reads: which rows there are is decided there, for every device alike.
            tvHomeRows(withContext(Dispatchers.IO) { app.rk.core() }, app.rk.account() ?: throw IllegalStateException("home"),
                       withContext(Dispatchers.IO) { de.paulherter.swiftly.HomeVmFeed.wish(app) })
        }.onSuccess { answer ->
            // A reload the core started (`followListsStale`) never takes an answer that says the server is away: the rows stay.
            if (quiet && answer.disturbed) return@onSuccess
            val answered = answer.rails
            adoptResolvedLibraryNames(e, answered)
            val why = answer.failure
            // **A silent server over rows that are already there**: an answer that says "no answer" has no rows of its own, and
            // taking it blanked the page. The rows stay (as on tvOS) and the notice stands above them.
            val keeps = answered.isEmpty() && de.paulherter.swiftly.homeSilent(why) && !rails.isNullOrEmpty()
            val list = if (keeps) rails.orEmpty() else answered.also { app.startRails = it; app.continueHiddenAfterLoad(it) }
            failure = why
            // A reload must not move the user: while a tile holds focus, note where focus goes once the rows are replaced
            // (the same tile, else the one that took its place, else the row above); `TvStartPage` puts it there after layout.
            if (rowsFocused && !keeps) focusWant = focusAfterReload(lastAtTitle, rails?.withoutRemoved(app.continueHidden.value), list.withoutRemoved(app.continueHidden.value))
            rails = list
            disrupted = answer.disturbed
            if (!disrupted) { app.startLoaded = System.currentTimeMillis(); app.startKey = key } else app.startKey = ""
            // Mirrors `shelfWrite()` in `HomeView.swift`: on every home load, write the same categories
            // for the Watch Next shelf.
            if (!disrupted) app.tvShelfUpdate(shelfTurn, list)
        // A load that was called off says nothing about the server: right after a sign-in the settings from the server change `startKey`, the
        // first load gives way to the next, and "Server ist abgetaucht" flashed up in between.
        }.onFailure { if (it is kotlinx.coroutines.CancellationException) throw it; if (!quiet) disrupted = true } } finally { running-- }
    }
    LaunchedEffect(app.seerrConnected.value, app.seerrAddress()) { seerrFlow.load() }
    LaunchedEffect(de.paulherter.swiftly.startKey(e)) {
        if (!de.paulherter.swiftly.startFresh(app, de.paulherter.swiftly.startKey(e))) load()
    }
    // The reloads the core starts by itself (another device, the link back, a delete): the rows patch in quietly.
    LaunchedEffect(Unit) { de.paulherter.swiftly.followListsStale(app, { running > 0 }) { load(quiet = true) } }
    de.paulherter.swiftly.AsksWhenServerSilent(app, de.paulherter.swiftly.homeSilent(failure)) { load(alone = true) }
    // The player refreshes without delay; the foreground refreshes with a 30 s grace period.
    // Same flow as `StartPage.kt` on the phone. The player is its own activity on the TV too
    // (picture-in-picture, foreground service), not an overlay as on tvOS, so "comes back" here is
    // `Lifecycle.State.STARTED`.
    val playsNow = app.play.value != null
    var hasPlay by remember { mutableStateOf(false) }
    LaunchedEffect(playsNow) { if (playsNow) hasPlay = true else if (hasPlay) { hasPlay = false; load() } }
    // Once more when the end report is through; only then does the server know the position.
    val ended = app.playbackEnded.intValue + app.watchStateChanged.intValue
    val endedInitial = remember { ended }
    LaunchedEffect(ended) { if (ended != endedInitial) load() }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (running == 0 && KernRules.refreshDue(app.startLoaded)) load()
        }
    }

    // Mirrors `lastAtTitle` in `HomeView.swift`: where focus really was, as "row|id".
    // `rememberSaveable`, not `remember`: `TvMain` removes the home page from composition when a
    // subpage opens or the section changes, and restores it via the `SaveableStateHolder`. With
    // `remember` it started from zero afterwards: focus on the first tile, `focusRail` 0 and thus
    // `animateScrollToItem(0)`, so the page jumped to the top.
    fun tileTo(mark: String?, l: List<Rail>?): Tile? {
        val parts = mark?.split('|', limit = 2) ?: return null
        return l?.getOrNull(parts[0].toIntOrNull() ?: -1)?.tiles?.firstOrNull { it.id == parts.getOrNull(1) }
    }
    var current by remember { mutableStateOf(tileTo(lastAtTitle, rails)) }
    val list = rails?.withoutRemoved(app.continueHidden.value)
    // The core's facts line of every title in the rows, one request once the rows are there (tvOS `factsLines`): the same
    // words as the title's own page, so nothing shifts when it opens. An episode keeps its own code line.
    var headerDetails by remember { mutableStateOf(TvHeaderDetails()) }
    val details = headerDetails.shown
    LaunchedEffect(list?.flatMap { r -> r.tiles.map { it.id } }?.distinct()) {
        val ids = list?.flatMap { r -> r.tiles.map { it.id } }?.distinct().orEmpty()
        if (ids.isEmpty()) return@LaunchedEffect
        if (headerDetails.shown.isEmpty()) headerDetails = headerDetails.withKept(de.paulherter.swiftly.HomeVmFeed.keptDetails(app))
        val missing = headerDetails.toAsk(ids)
        if (missing.isNotEmpty()) headerDetails = headerDetails.withAnswer(de.paulherter.swiftly.HomeVmFeed.tileDetails(app, missing))
    }
    // **An episode's header reads its series' stars and age rating** (tvOS `HeaderInfo(series:)`, `HomeView.series(toward:)`): the big title above
    // the line is the series, and so are the facts. The episode's own values were the bug: its age rating is mostly empty and its stars
    // are another number than the series page shows. Loaded once per series after the rows are there (tvOS `SeriesCache.prefetchBundle`),
    // keyed by the series' name, which is the tile's name for an episode; until one arrives the core's kept facts of the series stand there
    // (`seriesFactsOf`), else the badges stay out, never the episode's.
    var seriesFacts by remember { mutableStateOf(emptyMap<String, TvSeriesFacts>()) }
    LaunchedEffect(list?.flatMap { r -> r.tiles.filter { it.type == "Episode" }.map { it.id } }?.distinct()) {
        val todo = list.orEmpty().flatMap { r -> r.tiles.filter { it.type == "Episode" } }.filter { it.name !in seriesFacts }.distinctBy { it.name }
        todo.chunked(3).forEach { group ->
            val got = coroutineScope {
                group.map { e -> async(Dispatchers.IO) {
                    runCatching { seriesRead(app.rk.series(e.id).await()) }.getOrNull()?.let { s ->
                        e.name to TvSeriesFacts(s.rating, s.sharing?.takeIf { w -> w.isNotBlank() }, s.logo, s.description?.takeIf { w -> w.isNotBlank() })
                    }
                } }.awaitAll().filterNotNull()
            }
            if (got.isNotEmpty()) seriesFacts = seriesFacts + got
        }
    }
    val stands = rails != null && !disrupted
    LaunchedEffect(stands) { app.homeStands.value = stands }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { app.homeStands.value = false } }
    // **The server does not answer over rows that are already there** (`noticeOverRows` on tvOS): the rows stay and the notice
    // takes the header zone. Without rows, or for a refused sign-in or an unreadable answer, the whole page is the notice.
    val noticeOverRows = disrupted && !de.paulherter.swiftly.AccountSwitchTransition.waits && de.paulherter.swiftly.homeSilent(failure) && !list.isNullOrEmpty()
    // The header shows the focused tile. A tile just removed from the row (long OK menu) must leave the header in the same
    // frame: derived here from the visible rows, not from a later focus event.
    val listedIds = list?.flatMap { r -> r.tiles.map { it.id } }?.toSet()
    val shown = current?.takeIf { listedIds == null || it.id in listedIds } ?: list?.firstOrNull()?.tiles?.firstOrNull()
    LaunchedEffect(list) { if (current == null || current != shown) current = shown }
    // With the restored title, show the matching image immediately; otherwise the backdrop fades in
    // from empty after coming back.
    //
    // The core's hero picture, not `landscape`. `landscape` is the tile image; the detail page used a different
    // URL, so a different image in memory, its own tone, and a pixelated backdrop on home. The hero
    // is the same URL as `Title.backdrop` / `Series.backdrop` (tvOS `heroURL`).
    fun backdropFrom(k: Tile?) = k?.let { headAddress(de.paulherter.swiftly.HomeVmFeed.heroImage(it.id), it) }
    var image by remember { mutableStateOf(backdropFrom(current)) }
    LaunchedEffect(shown) { delay(250); image = backdropFrom(shown) }

    // Pass along what is already known when opening, see `TvPreOff`. An episode leads to the series
    // page, whose details, rating and description are the series', not the episode's: only name and
    // backdrop there. For a series the target page shows only the year.
    fun openWithPreOff(tile: Tile) {
        val k = tile.withHeader(details[tile.id])
        val episode = k.type == "Episode"
        val details = when (k.type) {
            "Episode" -> null
            "Series" -> k.detailsRow?.substringBefore(" · ")?.takeIf { it.length == 4 && it.all(Char::isDigit) }
            else -> k.detailsRow
        }
        TvHandoff.remember(k.id, TvPreOff(k.name, details, k.rating.takeUnless { episode }, k.sharing.takeUnless { episode },
                                         k.description.takeUnless { episode }, backdropFrom(k)))
        open(Destination(k.id, k.name, k.type))
    }

    // One section fits the window: when focus moves to another row, the tvOS focus engine clears
    // row title and tiles together instead of leaving the previous row half cut off. `listsState`
    // is the Kotlin counterpart: the row of the focused item moves to the top edge of the window.
    //
    // `Column` + `verticalScroll`, not `LazyColumn`. With the lazy list, scrolling up was sometimes
    // instant instead of smooth: when the row above was no longer composed, focus search pulled it in
    // via beyond-bounds layout, and the row change did not find it in `visibleItemsInfo`; the
    // `animateScrollToItem` fallback then jumped with its own short motion. Down never hit this
    // because the next row was already partly in the layout. Home has few rows (fixed ones plus
    // genres), so all are composed now; the horizontal `LazyRow`s stay lazy. `rememberScrollState`
    // is saveable, so returning from a subpage lands at the same position.
    val listsState = rememberScrollState()
    var focusRail by rememberSaveable { mutableStateOf(0) }
    // Position of each row in the content (top, height; px), independent of the scroll position, via `positionInParent`.
    val railsStatus = remember { mutableStateMapOf<Int, Pair<Int, Int>>() }
    // Kept over a subpage like the scroll position: a row is one window high, so coming back with an unknown height the rows were
    // laid out shorter first, the position was cut to them, and the row under focus stood too low with its titles cut off.
    var window by rememberSaveable { mutableIntStateOf(0) }

    // Entering the rows: only onto a tile that is currently in view.
    //
    // `focusRestorer` restores the last focused tile wherever it is. If it lay above the window
    // (lazy lists keep the focused tile "pinned" and composed, just outside the viewport), focus sat
    // invisibly under the hero zone: Right led from there to the profile image, Down went one row
    // too far. And with vertical bring-into-view off, nothing scrolled after it.
    //
    // So `entryTarget` decides from the layout: the remembered tile if fully in view (tvOS:
    // `defaultFocus(lastAtTitle)`), otherwise the frontmost visible tile of the topmost visible
    // row (tvOS: `frontmostMark`). The tvOS default always points at a
    // tile. Each tile has its own `FocusRequester` so `enter` can redirect exactly there; only tiles
    // present in the layout are reliably attached.
    val askFor = remember { HashMap<String, FocusRequester>() }
    val railStates = remember { HashMap<Int, LazyListState>() }
    fun petition(mark: String) = askFor.getOrPut(mark) { FocusRequester() }
    fun entryTarget(): FocusRequester? {
        val l = list ?: return null
        val top = listsState.value
        if (window <= 0) return null
        val visibleRails = l.indices.filter { i ->
            val (y, h) = railsStatus[i] ?: return@filter false
            // At least the lower half in view: during a row change the upper row sits a few pixels beyond
            // the edge and should still count.
            y - top + h / 2 >= 0 && y - top < window
        }
        // By the tile's place, not by the row's key: the requesters are named after the title's id.
        fun wholeVisible(i: Int): List<String> {
            val row = railStates[i]?.layoutInfo ?: return emptyList()
            return row.visibleItemsInfo
                .filter { it.offset >= row.viewportStartOffset && it.offset + it.size <= row.viewportEndOffset }
                .mapNotNull { l[i].tiles.getOrNull(it.index)?.id }
        }
        lastAtTitle?.let { m ->
            val i = m.substringBefore('|').toIntOrNull() ?: -1
            if (i in visibleRails && m.substringAfter('|') in wholeVisible(i)) return petition(m)
        }
        val topmost = visibleRails.minOrNull() ?: return null
        val id = wholeVisible(topmost).firstOrNull() ?: return null
        return petition("$topmost|$id")
    }
    // On appearing (first build, back from a subpage, section switch to "Start") the same path:
    // wait until the layout is set (list and row state are restored by then), then go straight to
    // the entry target. No fixed delay, no detour via the first tile.
    // Not while the profile picker is open: the page below it is out of reach of focus (`LocalFocusLocked`), a request then does
    // nothing, and when the picker closes nobody asked again, so focus fell to the first item of the top bar. The effect starts
    // again when the lock ends.
    val focusLocked = LocalFocusLocked.current
    // Keyed on `disrupted` too: this effect reads `list` through `entryTarget`'s closure, and the closure of the run that started
    // while the error page was up holds the empty list of that time. After a successful "Erneut versuchen" it would look at no
    // rows for ever and focus fell to the top bar; the flip to "not disrupted" starts it afresh with the new rows.
    val rowsReady = list != null && (!disrupted || noticeOverRows)
    val heldByTab = remember { TvFocusClaim.heldByTab }
    LaunchedEffect(rowsReady, focusLocked) {
        if (heldByTab) return@LaunchedEffect
        if (list == null || (disrupted && !noticeOverRows) || focusLocked) return@LaunchedEffect
        val target = snapshotFlow { entryTarget() }.first { it != null }
        // The request can come before the tile is attached; ask again for a few frames until a tile of the rows has focus.
        var tries = 0
        while (tries < 40) {
            tries++
            runCatching { target?.requestFocus() }
            withFrameNanos { }
            if (rowsFocused) break
        }
    }
    // After a reload replaced the rows while a tile held focus: the focused tile may be gone (a new "next episode"), and
    // Compose would then hand focus to the top bar. Put it on the tile `focusAfterReload` named as soon as that tile is
    // attached; nothing to do when focus is still on it. A few frames at most, then give up quietly.
    LaunchedEffect(focusWant) {
        val mark = focusWant ?: return@LaunchedEffect
        for (frame in 0 until 30) {
            withFrameNanos { }
            if (rowsFocused && lastAtTitle == mark) break
            if (petition(mark).findsTarget()) break
        }
        focusWant = null
    }
    // Reasoning for both values at the row change right below.
    val railsSwitchDuration = 500
    val railsSwitchCurve = remember { CubicBezierEasing(0.25f, 0.1f, 0.25f, 1f) }
    // Like `inFade` on the detail pages: when the home page comes back (back from a subpage),
    // the rows fade in again while backdrop and header info stay. Counterpart to fading out the
    // header bar in `TvMain`.
    val railsFadeIn = rememberTvFadeIn(Unit)
    // Row change: the same motion every time, fixed duration, fixed curve.
    //
    // A spring (damping 1, stiffness 260) took over the velocity of the previous motion when
    // interrupted, so faster presses gave faster, shorter motions. The goal is always the same
    // softness regardless of press speed.
    //
    // So each row change is a time curve that restarts from the current position on a new target,
    // with the same duration, no velocity carry-over and no jump. The new `LaunchedEffect` cancels
    // the old one (`scroll {}` is a mutex; the running motion ends where it stands), and `distance` is
    // computed from the layout of that moment, i.e. from the actual position.
    //
    // 500 ms: a row is a bit over one tile height of travel (~200 dp); shorter looks hectic from
    // three metres away, longer lets the list visibly lag behind focus. Curve
    // `CubicBezier(0.25, 0.1, 0.25, 1)` (CSS "ease"): accelerates quickly so the list follows the
    // press at once, then a long soft run-out, which is what makes it feel smooth. Unlike
    // `easeInOut` it does not start sluggishly, so a restart mid-motion does not look like a stall.
    //
    // Left/right in a row does not change `focusRail`, so this effect does not run and the vertical
    // jitter stays away (see `TvNoVerticalRightsBringIntoView` below).
    LaunchedEffect(focusRail, list) {
        if (list == null) return@LaunchedEffect
        // The row flush at the top; all rows are composed and their position is known after the first
        // layout, so no fallback with its own motion (see `listsState`).
        val target = if (focusRail == 0) 0 else snapshotFlow { railsStatus[focusRail]?.first }.first { it != null } ?: 0
        val should = target.coerceIn(0, listsState.maxValue)
        if (should == listsState.value) return@LaunchedEffect
        // `animateScrollTo` starts from the current position; the new effect cancels the old one.
        listsState.animateScrollTo(should, tween(railsSwitchDuration, easing = railsSwitchCurve))
    }

    // As on Apple: "nothing loaded" differs from "nothing there".
    val inSwitch = de.paulherter.swiftly.AccountSwitchTransition.waits
    val allEmpty = list != null && list.isEmpty() && !disrupted && !inSwitch

    // Mirrors `HomeView` `.imageReason(url: backdropsURL)` and `landscapeImage`, drawn in `TvMain`
    // (`TvBackdropsLayer`) so they simply stay when a page opens. Header shadow likewise there.
    // Error and empty state have no backdrop.
    TvBackdropReport(if ((disrupted && !inSwitch && !noticeOverRows) || allEmpty) null else image)
    // The error page: focus goes to "Erneut versuchen" (once the profile picker no longer locks the page), and the button waits
    // while the retry is on its way (`running`), as the phone does it (`StartPage`: the symbol breathes, the buttons wait).
    var retryBusy by remember { mutableStateOf(false) }
    val retryFocus = firstFocus(disrupted && !inSwitch && !noticeOverRows && !focusLocked)
    val retryNow: () -> Unit = {
        // A refused connection answers in a few milliseconds: hold the waiting state for 700 ms so a press is seen to do something.
        run.launch {
            retryBusy = true
            val began = android.os.SystemClock.elapsedRealtime()
            try { load() } finally {
                val rest = 700 - (android.os.SystemClock.elapsedRealtime() - began)
                if (rest > 0) kotlinx.coroutines.delay(rest)
                retryBusy = false
            }
        }
    }
    Box(Modifier.fillMaxSize()) {
        when {
            // The whole page is the notice: centred in the screen like on Filme, Serien and Merkliste, not tucked under the tabs.
            disrupted && !inSwitch && !noticeOverRows -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                TvDisruption(app, buttonModifier = Modifier.focusRequester(retryFocus), retrying = retryBusy || running > 0,
                    cause = failure, top = 0.dp, retry = retryNow)
            }
            allEmpty -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                TvEmpty(translated("Hier ist noch nichts"), translated("Sobald auf dem Server etwas liegt, taucht es hier auf."), Glyph.PlayRectangle, top = 0.dp)
            }
            else -> {
                Column(Modifier.fillMaxSize()) {
                    Box(Modifier.fillMaxWidth().height(TvTheme.heroHeight)) {
                        // Mirrors `inquiry` in `HomeView.swift`: the same component as the detail page
                        // (`HeaderInfo`), with the episode name as second line and the remaining-time badge at the end,
                        // instead of a second layout of its own.
                        //
                        // `TvTheme.contentTop` (tvOS `Theme.contentTop`, 220 pt), not `headerBottom + 34.dp`: the same line
                        // `TvDetailHeader` (`TvTitle.kt`) starts its column on. The header bar is its own layer
                        // above this zone (see `TvMain.kt`) and does not shift the content; `headerBottom` was left over
                        // from a version that did and put the home title 12 dp lower than the detail page's.
                        //
                        // The text changes at once with the focus, without a fade (tvOS `HomeView`); only the picture waits and fades.
                        // While the server is silent over the rows, the notice takes the place of the readout: the readout belongs to a
                        // title, the notice to the whole page (tvOS `HomeView`).
                        //
                        // The swap is one eased crossfade (`Motion.change`, 280 ms; none with animations off), not a cut. The zone has its own
                        // height and the rows sit below it in their own scroll area, so nothing below moves, scrolled or not.
                        Crossfade(noticeOverRows, animationSpec = Motion.change(), label = "serverhinweis") { notice ->
                            if (notice) TvDisturbNotice(app, loads = retryBusy || running > 0,
                                modifier = Modifier.padding(start = TvTheme.edgePage, top = TvTheme.contentTop), retry = retryNow)
                            else {
                                val k = shown?.withHeader(details[shown.id])
                                if (k != null) {
                                    val episode = k.type == "Episode"
                                    val ofSeries = if (episode) seriesFacts[k.name] ?: seriesFactsOf(k.seriesId?.let { details[it] }) { id, tag -> app.rk.logoImage(id, tag) } else null
                                    // tvOS `HeaderInfo(secondLine:)` is declared but never drawn: an episode reads the series
                                    // title, then ONE facts line "S5 · E1 · episode title" with the rating chip behind it.
                                    // The remaining time is not repeated up here, the tile below says it (tvOS: `{ EmptyView() }`).
                                    HeaderInfo(k.name, null, homeFacts(k, details[k.id]?.detailsLine?.takeIf { it.isNotBlank() }),
                                                 if (episode) ofSeries?.rating else k.rating,
                                                 if (episode) ofSeries?.sharing else k.sharing,
                                                 // An episode without a text of its own reads its series' (tvOS `HeaderInfo`).
                                                 k.description?.takeIf { it.isNotBlank() } ?: ofSeries?.description,
                                                 Modifier.padding(start = TvTheme.edgePage, top = TvTheme.contentTop),
                                                 // The logo as on the title's own page; an episode shows its series' one.
                                                 logo = if (!e.titleAsLogo) null else if (episode) ofSeries?.logo
                                                        else app.rk.logoImage(k.id, details[k.id]?.logoImageTag))
                                }
                            }
                        }
                    }
                    // `enter`: every entry from outside (down from the header bar, programmatic) lands on
                    // `entryTarget`, see there. No target in the layout: Compose searches itself (`Default`).
                    //
                    // Vertical is off, see `TvNoVerticalRightsBringIntoView`: the row change above
                    // (`animateScrollToItem`) already moves the list deliberately, and an extra bring-into-view made
                    // everything twitch up and down on horizontal moves within a row. Each `LazyRow` below has the
                    // system default (`TvRailsBringIntoView`, the rebuild of it) back, so the next tile keeps
                    // scrolling along there.
                    CompositionLocalProvider(LocalBringIntoViewSpec provides TvNoVerticalRightsBringIntoView) {
                        Column(Modifier.weight(1f).onSizeChanged { window = it.height }
                                   .tvInFade { railsFadeIn.value }
                                   .focusProperties { enter = { entryTarget() ?: FocusRequester.Default } }
                                   .onFocusChanged { rowsFocused = it.hasFocus }
                                   .focusGroup().verticalScroll(listsState).padding(bottom = 40.dp),
                               verticalArrangement = Arrangement.spacedBy(TvTheme.railsSpacing - TvTheme.railsPadding * 2)) {
                            // **One row = one page of the window** (tvOS `page(_:)`, `Theme.startRowPage`): the hero fills the screen,
                            // the first row sits right under it and the next row starts exactly at the fold, so nothing of it
                            // shows until focus scrolls down. Before the window is measured the rows keep their own height.
                            val page = if (window > 0) Modifier.height(with(LocalDensity.current) { window.toDp() }) else Modifier
                            // No "Läuft gerade" on the TV's Start: Live TV is its own tab (tvOS `HomeView`).
                            // Nothing until the rows are there (tvOS `HomeView`): no placeholder tiles, the rows fade in when they come.
                            val switches = de.paulherter.swiftly.AccountSwitchTransition.waits
                            val shownRails = if (switches || seerrFlow.holdsPage()) emptyList() else list.orEmpty()
                            de.paulherter.swiftly.homeLayout(app, shownRails, seerrFlow).forEach { row ->
                              if (row is de.paulherter.swiftly.HomeRowItem.SeerrRow) key("seerr-${row.part}") {
                                  de.paulherter.swiftly.TvSeerrPartView(app, seerrFlow, row.part, open)
                              } else if (row is de.paulherter.swiftly.HomeRowItem.RailRow) { val i = row.index; val r = row.rail; key("rail-${r.identity()}") {
                                Column(Modifier.then(page).railEntrance(i).onGloballyPositioned { c ->
                                    val status = c.positionInParent().y.roundToInt() to c.size.height
                                    if (railsStatus[i] != status) railsStatus[i] = status
                                }) {
                                    TvRailsTitle(r.title)
                                    // Own saveable row state (the one `LazyRow` creates itself otherwise); `entryTarget` reads
                                    // from it which tiles are in view.
                                    val row = rememberLazyListState()
                                    DisposableEffect(row, i) {
                                        railStates[i] = row
                                        onDispose { if (railStates[i] === row) railStates.remove(i) }
                                    }
                                    // A row moves only when the focused tile is not whole (tvOS), never to the 30 % pivot.
                                    CompositionLocalProvider(LocalBringIntoViewSpec provides TvStaticRail) {
                                        LazyRow(state = row, modifier = Modifier.focusProperties {
                                                    // Only a press of Up or Down: a requested focus (coming back, a reload) names its own tile.
                                                    enter = { way ->
                                                        val at = if (way != FocusDirection.Up && way != FocusDirection.Down) null
                                                                 else tvFrontTile(row.layoutInfo.visibleItemsInfo.map { TvRowTile(it.index, it.offset, it.size) },
                                                                                  row.layoutInfo.viewportEndOffset)
                                                        at?.let { r.tiles.getOrNull(it) }?.let { petition("$i|${it.id}") } ?: FocusRequester.Default
                                                    }
                                                }.focusGroup(), contentPadding = PaddingValues(horizontal = TvTheme.edgePage, vertical = TvTheme.railsPadding),
                                                horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
                                            itemsIndexed(r.tiles, key = { _, k -> k.rowKey }) { _, k ->
                                                // "Continue watching" shows the time left: "S2 · E5 · 12 min left".
                                                TvTile(if (r.landscape) k.landscape ?: k.poster else k.poster, k.name,
                                                         (if (r.landscape) k.continueWatchingRow else null) ?: k.subline, r.landscape,
                                                         // Every tile carries its progress, portrait too (tvOS `HomeView`: `progress: playedPercentage`).
                                                         k.progress,
                                                         // No badge on the Home page (tvOS `HomeView.tile` passes no mark): open count, seen tick and season count live on Movies, Series and Search only.
                                                         modifier = Modifier.focusRequester(petition("$i|${k.id}")),
                                                         focusChanged = { if (it) { current = k; focusRail = i; lastAtTitle = "$i|${k.id}" } },
                                                         // Menu key or long OK: the same tile menu as on the phone.
                                                         lengthy = {
                                                             de.paulherter.swiftly.tileMenuPanel(app, de.paulherter.swiftly.TileMenuRequest(
                                                                 k.id, k.name, k.type, null, r.landscape, k.detailsRow, continueWatching = r.landscape, resumeSeconds = k.positionSeconds, runtimeSeconds = k.runtimeSeconds,
                                                                 watchKnown = true, watched = k.watched)) { z ->
                                                                 if (z.id == k.id) openWithPreOff(k) else open(z)
                                                             }
                                                         }) {
                                                    // "Continue watching" plays directly, as on tvOS.
                                                    if (KernRules.tileTarget(r.key, k.type) == RuleTileTarget.PLAY) run.launch {
                                                        // Without a file it says so and stays (tvOS `HomeView.start`), it does not open the page instead.
                                                        if (!de.paulherter.swiftly.continueWatchingAsking(app, k.id))
                                                            app.message.value = translated("Der Server hat keine Datei zu diesem Titel.")
                                                    }
                                                    else openWithPreOff(k)
                                                }
                                            }
                                        }
                                    }
                                }
                            } } }
                        }
                    }
                }
            }
        }
    }
}

// `TvStartFehler` is replaced by `TvDisruption` (`TvPages.kt`): the server formula is worded
// identically on all platforms and names the address, so one can see at a glance whether the
// server is down or the wrong network is in use.

/**
 * Mirrors `HeaderShadow` in `Sources/tvOS/TVComponents.swift`: a quiet shadow under the header
 * bar, not a long header gradient, so the bar stays legible without making home look different
 * from a detail page. Simplified to a sampled vertical gradient plus a soft spot at the top
 * right, behind the profile mark of the header bar, where the backdrop is brightest and the
 * even gradient alone is not enough.
 */
@Composable
internal fun HeaderShadow() {
    val height = headerBottom + 45.dp
    // 30 % while a look's glow is on, so the scrim does not swallow it (`tvScrimScale`).
    val k = tvScrimScale
    Box(Modifier.fillMaxWidth().height(height)
            .background(Brush.verticalGradient(
                0f to Theme.reason.copy(alpha = 0.46f * k), 0.35f to Theme.reason.copy(alpha = 0.30f * k),
                0.65f to Theme.reason.copy(alpha = 0.12f * k), 1f to Color.Transparent)))
    // The spot sits at the top right, behind the profile mark of the header bar, where the backdrop
    // is brightest and the even gradient alone is not enough. A `Canvas`, because the centre is
    // needed in screen pixels, not fractions.
    androidx.compose.foundation.Canvas(Modifier.fillMaxWidth().height(height + 40.dp)) {
        val center = androidx.compose.ui.geometry.Offset(size.width * 0.945f, size.height * 0.06f)
        val radius = 260.dp.toPx()
        drawCircle(
            brush = Brush.radialGradient(
                listOf(Theme.reason.copy(alpha = 0.52f * k), Theme.reason.copy(alpha = 0.20f * k), Color.Transparent),
                center = center, radius = radius),
            radius = radius, center = center)
    }
}
