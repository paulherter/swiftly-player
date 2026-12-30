package de.paulherter.swiftly

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import kotlinx.coroutines.launch
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.parts.SwiftlyHeaderCompact
import de.paulherter.swiftly.design.parts.SwiftlyHeaderMode
import de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle
import de.paulherter.swiftly.design.parts.SwiftlyHeaderTitleStyle
import de.paulherter.swiftly.design.parts.SwiftlyPageHeader
import de.paulherter.swiftly.design.parts.swiftlyRecedesForPlayer
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.SwiftlyBackButton
import de.paulherter.swiftly.design.parts.LocalSwiftlyTopVeilReach
import de.paulherter.swiftly.design.parts.SwiftlyEdgeFade
import de.paulherter.swiftly.design.parts.SwiftlyHeaderSurface
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.design.parts.launchHeader

// **The page frames**, twins of `Sources/Shared/PageFrames.swift`. Every page is an instance of one of them, and the frame owns
// what sits between the components: the header and how content runs under its glass, the header targets, the margins above the
// tab bar. A page only brings its content (and its own rows under the title).
//
// - `TabPage`: a root page of a tab (Start, the libraries, Downloads as a tab, Search).
// - `Subpage`: every page one level deeper. List layout: the content is the page's scroll view. Form layout (`Subpage(app, form = …)`):
//   the sign-in pages, a glow on top, the frame's scroll view around the content, the buttons in a dock at the bottom.

/** The title of a pushed page: the subpage header's text and the way back (`PushedTitle`). */
class PushedTitle(
    val title: String, val back: () -> Unit,
    /** The way back on its own line, the title under it. */ val stacked: Boolean = true,
    /** The first page of a place sheet: no way back, the big title left and the X right (iOS `PushedTitle.opensPlace`). */ val opensPlace: Boolean = false,
)

/**
 * **A root page.** [content] gets the header's height as its top room and lays out its own scroll view (the room under the tab
 * bar is [LocalTabRoom]); it runs under the header, which blurs it (the page is the header's haze source).
 *
 * @param offset the finger's path in dp, 0 at rest (the page's scroll state).
 * @param trailing controls before the watchlist and profile marks (`HeaderTargets` front).
 * @param below the page's rows under the title; they get the scroll distance to fade with the finger (A4).
 */
@Composable
fun TabPage(
    app: SwiftlyApplication,
    title: String,
    offset: () -> Float,
    open: (Destination) -> Unit,
    compact: SwiftlyHeaderCompact? = SwiftlyHeaderCompact(title),
    trailing: @Composable () -> Unit = {},
    below: (@Composable (Float) -> Unit)? = null,
    /** In place of the plain title: the library's title menu ("Filme ⌄"). */
    titleSlot: (@Composable () -> Unit)? = null,
    /** The page's first picture: without a look glow of its own ("Dynamisch") the top glow takes its colour from it (iOS `glowImage`). */
    glowImage: String? = null,
    /** The wide layout has no title line on this page: the top row (search and profile) is its whole header (iOS `titleless`). */
    titleless: Boolean = false,
    /** The Search area on a wide window: the top row's field is its live field. */
    search: PadSearch? = null,
    content: @Composable (top: Dp) -> Unit,
) {
    JankScreen(title)
    val wide = LocalWide.current
    val margin = Theme.margin(wide)
    val chooseArea = LocalSectionSelect.current
    // Wide: the veil comes once content runs under the bar row, not before (iOS `veilLead`): after the header's own room and the about
    // 20 a root page's first row keeps above itself. Where the header shows a title and rows, the content runs under those first.
    var belowRows by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val veil = pageVeil(offset, lead = VeilRowLead + if (titleless) (PadTitleTop + belowRows + PadTitlelessBottom).value else 0f)
    // Wide: the veil is measured against everything above the title row (iOS `veilBar`), and where the header shows its own title and
    // rows under the bar row it hangs down over those too (iOS `headerHasRows`). Without it the veil ended above the title.
    var topRow by remember { mutableStateOf(0.dp) }
    var headerHeight by remember { mutableStateOf(0.dp) }
    val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val outerReach = LocalSwiftlyTopVeilReach.current
    // A page that already lengthens the veil by its own rows (Live TV) does not have them counted twice.
    val veilReach = if (!wide) outerReach else SwiftlyEdgeFade.ownBarReach(
        statusBar, ownBar = PadTopRowGap + topRow + PadTitleTop,
        rows = if (titleless) outerReach else maxOf(outerReach, headerHeight - statusBar - PadTopRowGap - topRow),
    )
    // The look's glow behind every root page, going up with the content (iOS `.lookGlow(image:)` in `TabPage`). Ground and glow are
    // part of the blur source, as the iPhone's veil blurs everything behind it (see `HeaderAndContent`).
    Box(Modifier.fillMaxSize()) {
    HeaderAndContent(ground = Theme.reason, behind = {
        // Winter's snow: over the ground and the glow, under the page's content (the few crystals in front are in `MainView`).
        if (!app.isTv) de.paulherter.swiftly.support.SnowBehind(app)
        if (!app.isTv) de.paulherter.swiftly.support.LookHomeGlow(app, Modifier.align(androidx.compose.ui.Alignment.TopCenter), glowImage) { kotlin.math.min(offset(), 300f) }
    }, header = {
        CompositionLocalProvider(LocalSwiftlyTopVeilReach provides veilReach) {
            SwiftlyPageHeader(
                SwiftlyHeaderMode.Tab, leadingInset = margin, trailingInset = margin,
                modifier = Modifier.onSizeChanged { headerHeight = with(density) { it.height.toDp() } },
                scrolled = offset(), veilScrolled = veil(), compact = compact,
                // Wide: the sidebar holds the areas, so the header's targets are the top row's (field and picture) and only the page's own stand here.
                top = if (wide) PadTopRowGap else 0.dp,
                bottom = if (wide && titleless) PadTitlelessBottom else de.paulherter.swiftly.design.parts.SwiftlyHeaderTheme.bottom.dp,
                showsRow = !(wide && titleless),
                above = if (wide) { {
                    Box(Modifier.onSizeChanged { topRow = with(density) { it.height.toDp() } }) { PadTopSearch(app, { chooseArea(Region.Search) }, open, search) }
                    androidx.compose.foundation.layout.Spacer(Modifier.height(PadTitleTop))
                } } else null,
                trail = { if (wide) trailing() else HeaderTargets(app, open) { trailing() } },
                below = { if (below != null) androidx.compose.foundation.layout.Column(Modifier.onSizeChanged { belowRows = with(density) { it.height.toDp() } }) { below(offset()) } },
            ) {
                // Wide: the title row is PadTitleRowExtra taller than its line (title glyphs on top), so the count mark, the chips and the grid stand where they do on the iPad.
                Box(if (wide && !titleless) Modifier.heightIn(min = de.paulherter.swiftly.design.SwiftlyTokens.TypeScale.titleTab.lineHeight.dp + PadTitleRowExtra) else Modifier.launchHeader()) {
                    titleSlot?.invoke() ?: SwiftlyHeaderTitle(title)
                }
            }
        }
    }) { top ->
        // Only the content steps back under the opening player; header, glow and bar stay still.
        val entrance = LocalPageEntrance.current?.let { Modifier.railEntrance(it) } ?: Modifier
        Box(Modifier.fillMaxSize().swiftlyRecedesForPlayer().then(entrance)) { content(top) }
    }
    }
}

/** The distance from which a wide page's veil stands, and what a root page's first row keeps above itself (iOS `PageTopVeil.trigger`, `veilLead`). */
private const val VeilTrigger = 2f
private const val VeilRowLead = 20f

/**
 * **The distance the top veil answers to.** The phone's veil follows the finger. In a wide window it comes at one point and fades in
 * by time, and out the same way (iOS `PageTopVeil`); [lead] is how far the content travels before it reaches the bar.
 */
@Composable
private fun pageVeil(offset: () -> Float, lead: Float = 0f): () -> Float {
    if (!LocalWide.current) return offset
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val now by rememberUpdatedState(offset)
    // The pages report their first hundred points only.
    val from by rememberUpdatedState((lead + VeilTrigger).coerceAtMost(98f))
    val stands by remember { derivedStateOf { now() >= from } }
    val strength = animateAlphaAsState(if (stands) 1f else 0f,
        if (calm) SwiftlyMotion.reducedFade() else SwiftlyTokens.Motion.blurIn.spec(), calm, "topVeil")
    return { strength.value * SwiftlyTokens.Backdrop.headerFullScroll }
}

/**
 * The place in the entrance after an account switch at which a root page's content comes in as a whole (iOS `accountSwitchPart(1)`);
 * `null`: the page staggers its own rows (Start).
 */
val LocalPageEntrance = androidx.compose.runtime.compositionLocalOf<Int?> { null }

/** How often the open tab was tapped again while its first page stood alone (iOS `tabStillTimes`). */
val LocalTabStillTimes = androidx.compose.runtime.compositionLocalOf { 0 }

/** Runs [act] on every further tap on the open tab; the count the page came up with triggers nothing. */
@Composable
fun TabStillEffect(act: suspend () -> Unit) {
    val times = LocalTabStillTimes.current
    val seen = androidx.compose.runtime.remember { intArrayOf(times) }
    val now = androidx.compose.runtime.rememberUpdatedState(act)
    androidx.compose.runtime.LaunchedEffect(times) { if (seen[0] != times) { seen[0] = times; now.value() } }
}

/** **A second tap on the open tab scrolls its page to the top** (iOS `PostTop`, on the toggle role). */
@Composable
fun ToTopEffect(list: androidx.compose.foundation.lazy.LazyListState) {
    val calm = de.paulherter.swiftly.shared.motionReduced()
    TabStillEffect {
        list.toTop(calm, list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset, list.layoutInfo.viewportSize.height) { list.scrollToItem(0) }
    }
}

@Composable
fun ToTopEffect(grid: androidx.compose.foundation.lazy.grid.LazyGridState) {
    val calm = de.paulherter.swiftly.shared.motionReduced()
    TabStillEffect {
        grid.toTop(calm, grid.firstVisibleItemIndex, grid.firstVisibleItemScrollOffset, grid.layoutInfo.viewportSize.height) { grid.scrollToItem(0) }
    }
}

/** A lazy page does not know how far down it stands: from beyond the first item it starts one screen under the top. */
private suspend fun androidx.compose.foundation.gestures.ScrollableState.toTop(calm: Boolean, index: Int, offset: Int, screen: Int, jump: suspend () -> Unit) {
    if (!calm && (index > 0 || offset > 0)) {
        val way = if (index == 0) offset.toFloat() else { jump(); scrollBy(screen.toFloat()) }
        animateScrollBy(-way, de.paulherter.swiftly.shared.Motion.toggle())
    }
    jump()
}

/**
 * What stays free below a list subpage's header: iOS `SubpageHeader.bottom` = 18 (Style.swift:973, used by every list
 * subpage through `fadingUnderSubpageHeader`), not the page header's own 12. The 6 dp missing put the content of every
 * subpage (Verwaltung's tabs, Wiedergabe's first group) that much higher than on the iPhone (runde9 cell 18).
 */
private val SUBPAGE_HEADER_BOTTOM = 18.dp

/** The room a page's list keeps free at its end for the system's gesture bar: the posters run under the bar to the screen's edge (iOS safe area). */
@Composable
internal fun gestureBarRoom(): Dp = androidx.compose.foundation.layout.WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

/** The picture the Start page last took its top glow from; Search and Live TV glow in its colour until they have a picture of their own (iOS `StartGlow`). */
object StartGlow { var image: String? = null }

/**
 * **A page one level deeper**, list layout: the way back and the title in the pushed header (stacked by default: the way back
 * pinned on its own line, the big title under it leaves with the content and the small one fades into the bar). No tab bar.
 */
@Composable
fun Subpage(
    pushed: PushedTitle,
    offset: () -> Float,
    right: @Composable () -> Unit = {},
    below: (@Composable (Float) -> Unit)? = null,
    /** The page's scroll state: its big title never comes to rest half behind the way back ([HeaderRest]). */
    rest: androidx.compose.foundation.gestures.ScrollableState? = null,
    content: @Composable (top: Dp) -> Unit,
) {
    JankScreen(pushed.title)
    // The first page of a place sheet is a tab-like row (big title left, X right, no way back), as iOS `PageFrames.swift` builds it.
    val placeClose = if (pushed.opensPlace) LocalPlaceClose.current else null
    // A page deeper inside a place sheet: one pinned row, the way back left, the small title in the middle, the X right (iOS `placeDeep`).
    val padColumn = LocalPadColumn.current
    val placeDeep = if (placeClose == null && !padColumn) LocalPlaceDeepClose.current else null
    val veil = pageVeil(offset)
    val pushedTop = LocalPushedTop.current
    // Only where the title travels: not in the pinned row of a place sheet, not in the split profile's columns.
    val resting = rest?.takeIf { placeClose == null && placeDeep == null && !padColumn && pushed.stacked && pushed.title.isNotEmpty() }
    val density = LocalDensity.current.density
    val way by rememberUpdatedState(offset)
    val settling = remember(resting, density) { resting?.let { HeaderRestConnection(it, density) { way() } } }
    var room by remember { mutableStateOf(0f) }
    androidx.compose.runtime.LaunchedEffect(resting, density) {
        if (resting == null) room = 0f
        else androidx.compose.runtime.snapshotFlow { resting.overflowPx() }.collect { px ->
            val new = if (px == null) 0f else HeaderRest.room(px / density, room)
            // Half a point: rounding of the measured sizes must not write again and again.
            if (kotlin.math.abs(new - room) >= 0.5f) room = new
        }
    }
    HeaderAndContent(header = {
        run {
            if (placeDeep != null) {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    scrolled = offset(), veilScrolled = veil(), pinned = true, compact = SwiftlyHeaderCompact(pushed.title),
                    top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp + if (LocalWide.current) PadTopRowGap else 0.dp, // iOS Theme.placeSheetTop
                    bottom = SUBPAGE_HEADER_BOTTOM,
                    underStatusBar = LocalWide.current, // the phone's sheet card already stands below the status bar
                    lead = { PageBack(pushed.back) },
                    trail = { right(); PlaceCloseButton(placeDeep) },
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title, SwiftlyHeaderTitleStyle.Subpage) }
            } else if (placeClose != null || padColumn) {
                // The first page of a place sheet, and every page in a column of the split profile: the big title left, no way back.
                // Wide: the veil counts the room above the title as part of the bar (iOS `swiftlyTopVeilMeasured(ownBar:)`).
                val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
                val reach = LocalSwiftlyTopVeilReach.current +
                    if (LocalWide.current) SwiftlyEdgeFade.ownBarReach(statusBar, PadTopRowGap + Theme.headerTop) else 0.dp
                CompositionLocalProvider(LocalSwiftlyTopVeilReach provides reach) { SwiftlyPageHeader(
                    SwiftlyHeaderMode.Tab, leadingInset = Theme.edgeSpacing, trailingInset = Theme.backInset,
                    scrolled = offset(), veilScrolled = veil(), compact = SwiftlyHeaderCompact(pushed.title),
                    top = if (LocalWide.current) PadTopRowGap + Theme.headerTop else de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp, // iOS Theme.placeHeaderTop / placeSheetTop
                    underStatusBar = LocalWide.current, // the phone's sheet card already stands below the status bar
                    trail = {
                        // The X of the split profile lies over the right column's corner: what the page itself carries stands left of it.
                        Box(Modifier.padding(end = if (LocalCloseOverColumn.current) (de.paulherter.swiftly.design.SwiftlyTokens.Size.controlHeight + de.paulherter.swiftly.design.SwiftlyTokens.Spacing.md).dp else 0.dp)) { right() }
                        if (placeClose != null) PlaceCloseButton(placeClose)
                    },
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title) } }
            } else if (pushedTop != null) {
                val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
                // With a title the veil counts the row and the room above the title as the bar (iOS `pushedBar`).
                val reach = LocalSwiftlyTopVeilReach.current + if (pushed.title.isEmpty()) 0.dp
                    else SwiftlyEdgeFade.ownBarReach(statusBar, PadTopRowGap + de.paulherter.swiftly.design.parts.SwiftlyTopRow.height + PadTitleTop)
                CompositionLocalProvider(LocalSwiftlyTopVeilReach provides reach) { SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.edgeSpacing, trailingInset = Theme.edgeSpacing,
                    scrolled = offset(), veilScrolled = veil(), showsRow = pushed.title.isNotEmpty(),
                    top = PadTopRowGap, bottom = SUBPAGE_HEADER_BOTTOM,
                    above = { PageTop(pushedTop, pushed.back) },
                    trail = right,
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title, SwiftlyHeaderTitleStyle.Subpage) } }
            } else {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    scrolled = offset(), veilScrolled = veil(), stacked = pushed.stacked, compact = SwiftlyHeaderCompact(pushed.title),
                    bottom = SUBPAGE_HEADER_BOTTOM,
                    lead = { PageBack(pushed.back) },
                    trail = right,
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title, SwiftlyHeaderTitleStyle.Subpage) }
            }
        }
    }) { top ->
        CompositionLocalProvider(LocalTabRoom provides 0.dp, LocalBarRoom provides 0.dp, LocalHeaderRestRoom provides room.dp) {
            Box(Modifier.fillMaxSize().swiftlyRecedesForPlayer().then(if (settling != null) Modifier.nestedScroll(settling) else Modifier)) { content(top) }
        }
    }
}

/** How strong the glow of a form page is (iOS `LookGlow`): the soft one on most steps, the bright one on the welcome and the waiting steps. */
enum class LookGlow(val key: String, val strength: Float? = null) {
    Soft("soft"),
    /** The sign-in pages' stronger glow: 32 percent at its centre (iOS `LookGlow.bright.opacity`, `Look.swift:133`); the core's `bright` is the stored old choice, drawn as `soft`. */
    Bright("bright", 0.32f),
}

/**
 * **A page one level deeper**, form layout: twin of `Subpage(form:)` in `PageFrames.swift`. A glow on top, the frame builds the
 * scroll view around [content] (at most `formWidth` wide beside the side margin, `sm` above, `xl` below; every page starts at the same
 * height, so the title does not jump from page to page), the buttons in [dock] sit at the bottom of the screen above the keyboard. [form] is the page's title; `null` is the first
 * start, where the page is the whole screen and only the arrow stands on top (none without [back]).
 */
@Composable
fun Subpage(
    app: SwiftlyApplication,
    form: String?,
    back: (() -> Unit)? = null,
    glow: LookGlow = LookGlow.Soft,
    /** The row marked with [loginMiddle] stands in the vertical middle of the page (iOS `Subpage(form:middleRow:)`, the Quick Connect code). */
    middleRow: Boolean = false,
    /** The whole block stands in the middle of the screen, whatever the header takes (the greeting; iOS `blockCentred`). Has no [dock]. */
    blockCentred: Boolean = false,
    dock: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit = {},
    content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit,
) {
    val spacing = de.paulherter.swiftly.design.SwiftlyTokens.Spacing
    val palette = app.looks.palette.value
    // Wide (tablet): the buttons belong to the group, right under it, and the block starts lower (iOS `wide ? 96 : sm`, with the
    // Quick Connect page's block in the window's middle). Narrow keeps them at the bottom edge, above the keyboard.
    val wide = LocalWide.current
    val centredBlock = middleRow && wide
    val blockTop = if (!wide) spacing.sm.dp else if (centredBlock) spacing.xl.dp else 96.dp
    val wideDock: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit = {
        if (wide) androidx.compose.foundation.layout.Column(
            Modifier.fillMaxWidth().padding(top = spacing.xl.dp),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(spacing.xs.dp),
        ) { dock() }
    }
    // The form is a whole screen: it takes every touch itself, so nothing below it (a page of the app) is ever reached through a gap.
    Box(Modifier.fillMaxSize().background(Theme.reason).pointerInput(Unit) { detectTapGestures { } }) {
        de.paulherter.swiftly.support.LookGlowLayer(palette.glowColor, palette.glowTint, glow.strength ?: app.looks.glowOpacity[glow.key] ?: palette.glowOpacity,
                                                    Modifier.align(androidx.compose.ui.Alignment.TopCenter))
        if (blockCentred) ScreenCentredBlock(content)
        androidx.compose.foundation.layout.Column(Modifier.fillMaxSize().imePadding()) {
            // Deeper inside a place sheet (the profile's "Konto hinzufügen"): one pinned row, the way back left, the small title in the
            // middle, the X right (iOS `SubpageHeader` `inPlace`), as the list subpages there.
            val placeDeep = if (back != null && !LocalPadColumn.current) LocalPlaceDeepClose.current else null
            if (form != null && placeDeep != null && back != null) {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    glass = false, pinned = true, compact = SwiftlyHeaderCompact(form), bottom = 0.dp,
                    top = spacing.lg.dp + if (wide) PadTopRowGap else 0.dp, // iOS Theme.placeSheetTop
                    underStatusBar = wide, // the phone's sheet card already stands below the status bar
                    lead = { PageBack(back) },
                    trail = { PlaceCloseButton(placeDeep) },
                ) { SwiftlyHeaderTitle(form, SwiftlyHeaderTitleStyle.Subpage) }
            } else if (form != null) {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    glass = false, stacked = back != null, compact = SwiftlyHeaderCompact(form), bottom = 0.dp,
                    lead = { if (back != null) PageBack(back) else Box(Modifier.size(12.dp, 44.dp)) },
                ) { SwiftlyHeaderTitle(form, SwiftlyHeaderTitleStyle.Subpage) }
            } else {
                // The arrow of the first page of a flow on the detail pages' place: its circle on the page margin (iOS PageFrames.swift:537,
                // `Theme.backInset`; `margin - 12` only where backInset is the TV's 2); a placeholder without one.
                androidx.compose.foundation.layout.Row(Modifier.statusBarsPadding()
                    .padding(horizontal = if (Theme.backInset == 2.dp) Theme.edgeSpacing - 12.dp else Theme.backInset)) {
                    if (back != null) PageBack(back) else Box(Modifier.size(44.dp))
                }
            }
            if (blockCentred) Box(Modifier.weight(1f)) else androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val minHeight = maxHeight
                val scroll = androidx.compose.foundation.rememberScrollState()
                // **A form with fields keeps its last line above the buttons** when the keyboard or an error line takes the room: the page
                // moves up by what is missing, but never past its first field (iOS `FormEnd`).
                val firstField = remember { mutableStateOf<Int?>(null) }
                androidx.compose.runtime.LaunchedEffect(scroll, wide) {
                    if (!wide) androidx.compose.runtime.snapshotFlow { formTravel(scroll.maxValue, firstField.value) }
                        .collect { if (it > 0) scroll.scrollTo(it) }
                }
                CompositionLocalProvider(LocalFormFirstField provides { firstField.value = it }) {
                Box(Modifier.fillMaxSize().verticalScroll(scroll, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()),
                    contentAlignment = androidx.compose.ui.Alignment.TopCenter) {
                    if (middleRow && !centredBlock) {
                        // iOS `.frame(minHeight:, alignment: .loginMiddle)` (PageFrames.swift:601): the block is placed so the marked row's
                        // middle meets the page's middle; never above the top edge.
                        androidx.compose.ui.layout.Layout({
                            androidx.compose.foundation.layout.Column(
                                Modifier.padding(horizontal = Theme.edgeSpacing).widthIn(max = Theme.formWidth).fillMaxWidth()
                                    .padding(top = spacing.sm.dp, bottom = spacing.xl.dp),
                                horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                            ) { content() }
                        }, Modifier.fillMaxWidth().heightIn(min = minHeight)) { measurables, constraints ->
                            val block = measurables.first().measure(constraints.copy(minHeight = 0))
                            val mark = block[LoginMiddle].takeIf { it != androidx.compose.ui.layout.AlignmentLine.Unspecified }
                            val top = if (mark == null) 0 else (constraints.minHeight / 2 - mark).coerceAtLeast(0)
                            val height = maxOf(constraints.minHeight, top + block.height)
                            layout(constraints.maxWidth, height) { block.place((constraints.maxWidth - block.width) / 2, top) }
                        }
                    } else androidx.compose.foundation.layout.Column(
                        Modifier.padding(horizontal = Theme.edgeSpacing).widthIn(max = Theme.formWidth).fillMaxWidth().heightIn(min = minHeight)
                            .padding(top = blockTop, bottom = spacing.xl.dp),
                        horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                        verticalArrangement = if (centredBlock) androidx.compose.foundation.layout.Arrangement.Center else androidx.compose.foundation.layout.Arrangement.Top,
                    ) { content(); wideDock() }
                }
                }
            }
            if (!wide) androidx.compose.foundation.layout.Column(
                Modifier.align(androidx.compose.ui.Alignment.CenterHorizontally).padding(horizontal = Theme.edgeSpacing)
                    .widthIn(max = Theme.formWidth).fillMaxWidth().navigationBarsPadding().padding(bottom = spacing.md.dp),
                verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(spacing.xs.dp),
            ) { dock() }
        }
    }
}

/**
 * The block of a form page in the middle of the screen: it lies over the whole page, not only over the room under the header, and
 * keeps the same air above and below (the status bar, the header row and `xl`), so a tall block scrolls instead of touching the header.
 */
@Composable
internal fun ScreenCentredBlock(content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val spacing = de.paulherter.swiftly.design.SwiftlyTokens.Spacing
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val minHeight = maxHeight
        val air = androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + 44.dp + spacing.xl.dp
        Box(Modifier.fillMaxSize().verticalScroll(androidx.compose.foundation.rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()),
            contentAlignment = androidx.compose.ui.Alignment.TopCenter) {
            androidx.compose.foundation.layout.Column(
                Modifier.padding(horizontal = Theme.edgeSpacing).widthIn(max = Theme.formWidth).fillMaxWidth().heightIn(min = minHeight)
                    .padding(vertical = air),
                horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                verticalArrangement = androidx.compose.foundation.layout.Arrangement.Center,
                content = content,
            )
        }
    }
}

/**
 * How far a form page moves up so its end is in sight: by [missing] (what does not fit, in pixels), at most to its [firstField].
 * 0 for a page that marks no field, and while the scroll view has not been measured (`Int.MAX_VALUE`).
 */
internal fun formTravel(missing: Int, firstField: Int?): Int =
    if (firstField == null || missing == Int.MAX_VALUE) 0 else minOf(missing, firstField).coerceAtLeast(0)

private val LocalFormFirstField = androidx.compose.runtime.compositionLocalOf<(Int) -> Unit> { {} }

/** Marks the first field of a form page: the page then keeps its last line above the buttons while the keyboard is up (iOS `formFirstField`). */
@Composable
internal fun Modifier.formFirstField(): Modifier {
    val place = LocalFormFirstField.current
    return onGloballyPositioned { place(it.positionInParent().y.toInt()) }
}

/** The row of a form page that [Subpage] with `middleRow` puts in the vertical middle (iOS `VerticalAlignment.loginMiddle`). */
val LoginMiddle = androidx.compose.ui.layout.HorizontalAlignmentLine { a, _ -> a }

/** Marks this row as the one that stands in the page's middle: the line runs through its vertical centre. */
fun Modifier.loginMiddle(): Modifier = layout { measurable, constraints ->
    val p = measurable.measure(constraints)
    layout(p.width, p.height, mapOf(LoginMiddle to p.height / 2)) { p.place(0, 0) }
}

/** The app's way back: the design part with the app's chevron glyph and spoken label, in the glass circle on every page (iOS `SwiftlyBackButton`). */
@Composable
fun PageBack(back: () -> Unit, surface: SwiftlyHeaderSurface = SwiftlyHeaderSurface.Glass) {
    if (LocalBackHidden.current) return
    SwiftlyBackButton(glyph = { Symbol(Glyph.AngleLeft, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = Strength.Semibold) },
                      label = translated("Zurück"), surface = surface, perform = back)
}

/**
 * **A place of its own** (Profil, Merkliste on the phone): a large sheet from below with its own page stack (iOS `PlaceSheet`,
 * the whole current menu just slides in from below). The system's large sheet on
 * iOS; here a card of the same shape: below the status bar, top corners `radius.sheet`, the `sheet` spring, a scrim, a drag on
 * its top edge or a flick down closes it, back closes it. [onGone] runs once it has left the screen.
 */
@Composable
fun PlaceSheet(opened: Boolean, close: () -> Unit, onGone: () -> Unit, back: () -> Unit = close,
               content: @Composable () -> Unit) {
    val rise = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    val drag = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val motion = de.paulherter.swiftly.design.SwiftlyTokens.Motion.sheet
    // Every opening starts at the top like the iOS system sheet: a new key per opening, so the pages' saved scroll positions
    // (the host keeps them by page) are not taken back (round 6, cell 7: the profile reopened scrolled, the account card hidden).
    // Counted while composing, not in the effect below: that built the pages twice per opening and threw the first ones away, and
    // with them what a page takes only once (the link of a scanned code).
    val turns = androidx.compose.runtime.remember { intArrayOf(0) }
    val opening = androidx.compose.runtime.remember(opened) { if (opened) turns[0]++; turns[0] }
    // `rise` runs 0..1 and the card moves by `rise` times the screen height: the spring's default rest threshold (0.01) would stop it
    // up to a hundredth of the height (about 24 px) short of its place and snap the last stretch in one frame. A quarter pixel instead.
    val screenHeight = androidx.compose.ui.platform.LocalContext.current.resources.displayMetrics.heightPixels
    val rest = 0.25f / screenHeight
    // The finger's speed when a release closes the card (px/s, down): the closing spring starts with it, so the card goes on at
    // the speed the finger let go and does not stop and start again.
    val flung = androidx.compose.runtime.remember { floatArrayOf(0f) }
    androidx.compose.runtime.LaunchedEffect(opened) {
        if (opened) { drag.snapTo(0f); rise.animateTo(1f, motion.spec(visibilityThreshold = rest)) }
        else {
            val v = flung[0]; flung[0] = 0f
            rise.animateTo(0f, motion.spec(exit = true, visibilityThreshold = rest), initialVelocity = -v / screenHeight)
            drag.snapTo(0f); onGone()
        }
    }
    androidx.activity.compose.BackHandler(opened) { back() }
    if (!opened && rise.value == 0f && !rise.isRunning) return
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val height = constraints.maxHeight.toFloat()
        // Scrim: the page behind darkens with the card.
        Box(Modifier.fillMaxSize()
            .graphicsLayer { alpha = rise.value * (1f - (drag.value / height).coerceIn(0f, 1f)) }
            .background(de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfaceOverlay.color)
            .pointerInput(Unit) { detectTapGestures { close() } })
        // The card starts right at the status bar's bottom, as the iOS large sheet (measured on the round-6 sheet 07: the card's top
        // edge at 62 pt on the iPhone 17 Pro = its status bar). With 8 more, the Home avatar's top stood above the card's corner.
        // A wide window's sheet covers the whole window, status bar included (iPad): no strip and no corner above it, and its pages pad for the bar themselves.
        val wideSheet = LocalWide.current
        val top = if (wideSheet) 0.dp else androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
        val shape = if (wideSheet) androidx.compose.ui.graphics.RectangleShape
            else smoothRoundedShape(topStart = Theme.cornerSheet, topEnd = Theme.cornerSheet)
        fun release(v: Float) {
            if (drag.value > height / 5f || v > SheetFlick) { flung[0] = v.coerceAtLeast(0f); close() }
            else scope.launch { drag.animateTo(0f, motion.spec(), initialVelocity = v) }
        }
        val dragState = androidx.compose.foundation.gestures.rememberDraggableState { d ->
            scope.launch { drag.snapTo((drag.value + d).coerceAtLeast(0f)) }
        }
        // **A pull on the content at its top drags the card** (iOS system sheet): what the page's list leaves over when pulled
        // down at its top moves the card; pushing up while the card is pulled takes it back first; the release closes or springs back.
        val pullFromContent = androidx.compose.runtime.remember {
            object : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
                override fun onPreScroll(available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                    if (source != androidx.compose.ui.input.nestedscroll.NestedScrollSource.UserInput || available.y >= 0f || drag.value <= 0f) return androidx.compose.ui.geometry.Offset.Zero
                    val take = maxOf(available.y, -drag.value)
                    scope.launch { drag.snapTo(drag.value + take) }
                    return androidx.compose.ui.geometry.Offset(0f, take)
                }
                override fun onPostScroll(consumed: androidx.compose.ui.geometry.Offset, available: androidx.compose.ui.geometry.Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): androidx.compose.ui.geometry.Offset {
                    if (source != androidx.compose.ui.input.nestedscroll.NestedScrollSource.UserInput || available.y <= 0f) return androidx.compose.ui.geometry.Offset.Zero
                    scope.launch { drag.snapTo(drag.value + available.y) }
                    return androidx.compose.ui.geometry.Offset(0f, available.y)
                }
                override suspend fun onPreFling(available: androidx.compose.ui.unit.Velocity): androidx.compose.ui.unit.Velocity {
                    if (drag.value <= 0f) return androidx.compose.ui.unit.Velocity.Zero
                    release(available.y)
                    return available
                }
            }
        }
        Box(Modifier.fillMaxSize().padding(top = top)
            .graphicsLayer { translationY = (1f - rise.value) * height + drag.value }
            .clip(shape).background(Theme.reason)
            // The card already stands below the status bar: its pages must not pad for it again.
            .then(if (wideSheet) Modifier else Modifier.consumeWindowInsets(androidx.compose.foundation.layout.WindowInsets.statusBars))
            .nestedScroll(pullFromContent)) {
            androidx.compose.runtime.key(opening) { content() }
            // The grab edge: a drag down moves the card with the finger; past a fifth of the screen or a flick it closes.
            Box(Modifier.fillMaxWidth().height(SheetGrabHeight)
                .draggable(dragState, androidx.compose.foundation.gestures.Orientation.Vertical,
                    onDragStopped = { v -> release(v) }))
        }
    }
}

private val SheetGrabHeight = 28.dp

/** px/s: a flick down this fast closes the sheet however far it moved. */
private const val SheetFlick = 1800f

/**
 * Set on the first page of a place sheet (iOS `placeClose` with `PushedTitle.opensPlace`): its header is a tab-like row, the big
 * title left and the X right, and it has no way back. `null` everywhere else.
 */
val LocalPlaceClose = androidx.compose.runtime.compositionLocalOf<(() -> Unit)?> { null }

/** Set on every page after the first one inside a place sheet: the X of its pinned row (iOS `placeClose` on a deeper page). */
/** Set inside a column of the split profile (iOS `padColumnRoot`): the page's header is the big title without a way back. */
val LocalPadColumn = androidx.compose.runtime.compositionLocalOf { false }
/** The right column of the split profile while the X of the place sheet lies over its corner (iOS `closeOverColumn`). */
val LocalCloseOverColumn = androidx.compose.runtime.compositionLocalOf { false }
val LocalPlaceDeepClose = androidx.compose.runtime.compositionLocalOf<(() -> Unit)?> { null }

/** The app's icons by their SF Symbol name, for the design parts that take an icon slot (`SwiftlyPlayerIcon`). */
val AppIcons: de.paulherter.swiftly.design.parts.SwiftlyPlayerIcon = { name, size ->
    Symbol(AppIconNames[name] ?: Glyph.Cross, size.dp, color = LocalContentColor.current, filled = name.endsWith(".fill"))
}
/** SF names the parts ask for, on the `Glyph` entries the app already has (iOS `IconMap.swift` names the same symbols). */
private val AppIconNames = mapOf(
    "xmark" to Glyph.Cross, "chevron.left" to Glyph.AngleLeft, "chevron.down" to Glyph.AngleDown,
    "chevron.right" to Glyph.AngleRight, "chevron.up" to Glyph.AngleUp, "checkmark" to Glyph.Checkmark,
    // Player: transport, pills, skip, rows.
    "play.fill" to Glyph.Play, "pause.fill" to Glyph.Pause, "gobackward" to Glyph.Rewind, "goforward" to Glyph.FastForward,
    "forward.end.fill" to Glyph.Skip, "forward.end" to Glyph.SkipOutline,
    "rectangle.stack.fill" to Glyph.Pile, "rectangle.stack" to Glyph.Pile, "list.bullet" to Glyph.BulletList,
    "captions.bubble.fill" to Glyph.Subtitle, "captions.bubble" to Glyph.Subtitle, "slider.horizontal.3" to Glyph.SliderControl,
    "tv" to Glyph.Tv, "airplayvideo" to Glyph.Airplay, "pip.fill" to Glyph.ImageInImage,
    // Menus: settings list and tracks tools.
    "speedometer" to Glyph.Gauge, "arrow.up.left.and.arrow.down.right" to Glyph.ArrowsOut, "moon" to Glyph.Moon,
    "chart.bar" to Glyph.Bar, "person.2" to Glyph.Cluster, "person.2.fill" to Glyph.ClusterFilled, "person.fill" to Glyph.PersonFilled,
    "lock" to Glyph.Padlock, "lock.fill" to Glyph.Padlock, "exclamationmark.triangle" to Glyph.Warning,
    "magnifyingglass" to Glyph.Magnifier, "clock" to Glyph.Clock, "textformat.size" to Glyph.SizeText,
    "rectangle.portrait.and.arrow.right" to Glyph.SignOut,
    // The tile's press menu (`TileMenu.swift`).
    "info.circle" to Glyph.Info, "checkmark.circle" to Glyph.CheckmarkCircle, "eye.slash" to Glyph.EyeSlash,
    "arrow.down.circle" to Glyph.LoadCircle, "tray.and.arrow.down" to Glyph.TrayArrowDown, "minus.circle" to Glyph.MinusCircle,
    "bookmark" to Glyph.Bookmark, "bookmark.fill" to Glyph.BookmarkFilled, "minus" to Glyph.Minus, "plus" to Glyph.Plus,
    // The downloads' edit button.
    "pencil.fill" to Glyph.Pencil,
    // The channel row's press menu.
    "heart" to Glyph.Heart, "heart.fill" to Glyph.HeartFilled, "heart.slash" to Glyph.HeartSlash,
)

/** The X of a place sheet's first page (iOS `PlaceCloseButton`). */
@Composable
fun PlaceCloseButton(close: () -> Unit) =
    // iOS frames the circle in a control-height box (`PlaceCloseButton`), so it keeps its distance from the card edge.
    Box(Modifier.size(de.paulherter.swiftly.design.SwiftlyTokens.Size.controlHeight.dp), contentAlignment = androidx.compose.ui.Alignment.Center) {
        de.paulherter.swiftly.design.parts.SwiftlyCloseButton(translated("Schließen"), AppIcons, close)
    }


/**
 * **The layer above the tab bar.** iOS lays the floating search field over the bar and its veil (the host draws it after the bar);
 * here the bar is drawn after the page, so a page that floats something over it hands it to this layer, which the main view draws last.
 */
class FloatingLayer {
    val state = androidx.compose.runtime.mutableStateOf<(@Composable androidx.compose.foundation.layout.BoxScope.() -> Unit)?>(null)
    var content: (@Composable androidx.compose.foundation.layout.BoxScope.() -> Unit)?
        get() = state.value
        set(v) { state.value = v }
}
val LocalFloatingLayer = androidx.compose.runtime.compositionLocalOf<FloatingLayer?> { null }

/** Draws [content] in the floating layer above the tab bar (in place when there is no layer). */
@Composable
fun FloatingAboveBar(content: @Composable androidx.compose.foundation.layout.BoxScope.() -> Unit) {
    val layer = LocalFloatingLayer.current
    if (layer == null) { Box(Modifier.fillMaxSize()) { content() }; return }
    androidx.compose.runtime.SideEffect { layer.content = content }
    androidx.compose.runtime.DisposableEffect(layer) { onDispose { layer.content = null } }
}
