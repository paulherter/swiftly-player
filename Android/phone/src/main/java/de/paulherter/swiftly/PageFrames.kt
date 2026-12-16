package de.paulherter.swiftly

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import kotlinx.coroutines.launch
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.layout.layout
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyHeaderCompact
import de.paulherter.swiftly.design.parts.SwiftlyHeaderMode
import de.paulherter.swiftly.design.parts.SwiftlyHeaderTitle
import de.paulherter.swiftly.design.parts.SwiftlyHeaderTitleStyle
import de.paulherter.swiftly.design.parts.SwiftlyPageHeader
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.SwiftlyBackButton
import de.paulherter.swiftly.design.parts.SwiftlyHeaderSurface
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import androidx.compose.material3.LocalContentColor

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
    // The look's glow behind every root page, going up with the content (iOS `.lookGlow(image:)` in `TabPage`). Ground and glow are
    // part of the blur source, as the iPhone's veil blurs everything behind it (see `HeaderAndContent`).
    Box(Modifier.fillMaxSize()) {
    HeaderAndContent(ground = Theme.reason, behind = {
        if (!app.isTv) de.paulherter.swiftly.support.LookHomeGlow(app, Modifier.align(androidx.compose.ui.Alignment.TopCenter), glowImage) { kotlin.math.min(offset(), 300f) }
    }, header = {
        run {
            SwiftlyPageHeader(
                SwiftlyHeaderMode.Tab, leadingInset = margin, trailingInset = margin,
                scrolled = offset(), compact = compact,
                // Wide: the sidebar holds the areas, so the header's targets are the top row's (field and picture) and only the page's own stand here.
                top = if (wide) PadTopRowGap else 0.dp,
                bottom = if (wide && titleless) PadTitlelessBottom else de.paulherter.swiftly.design.parts.SwiftlyHeaderTheme.bottom.dp,
                showsRow = !(wide && titleless),
                above = if (wide) { { PadTopSearch(app, { chooseArea(Region.Search) }, open, search); androidx.compose.foundation.layout.Spacer(Modifier.height(PadTitleTop)) } } else null,
                trail = { if (wide) trailing() else HeaderTargets(app, open) { trailing() } },
                below = { below?.invoke(offset()) },
            ) {
                // Wide: the title row is PadTitleRowExtra taller than its line (title glyphs on top), so the count mark, the chips and the grid stand where they do on the iPad.
                Box(if (wide && !titleless) Modifier.heightIn(min = de.paulherter.swiftly.design.SwiftlyTokens.TypeScale.titleTab.lineHeight.dp + PadTitleRowExtra) else Modifier) {
                    titleSlot?.invoke() ?: SwiftlyHeaderTitle(title)
                }
            }
        }
    }) { top ->
        content(top)
    }
    }
}

/**
 * What stays free below a list subpage's header: iOS `SubpageHeader.bottom` = 18 (Style.swift:973, used by every list
 * subpage through `fadingUnderSubpageHeader`), not the page header's own 12. The 6 dp missing put the content of every
 * subpage (Verwaltung's tabs, Wiedergabe's first group) that much higher than on the iPhone (runde9 cell 18).
 */
private val SUBPAGE_HEADER_BOTTOM = 18.dp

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
    content: @Composable (top: Dp) -> Unit,
) {
    JankScreen(pushed.title)
    // The first page of a place sheet is a tab-like row (big title left, X right, no way back), as iOS `PageFrames.swift` builds it.
    val placeClose = if (pushed.opensPlace) LocalPlaceClose.current else null
    // A page deeper inside a place sheet: one pinned row, the way back left, the small title in the middle, the X right (iOS `placeDeep`).
    val padColumn = LocalPadColumn.current
    val placeDeep = if (placeClose == null && !padColumn) LocalPlaceDeepClose.current else null
    HeaderAndContent(header = {
        run {
            if (placeDeep != null) {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    scrolled = offset(), pinned = true, compact = SwiftlyHeaderCompact(pushed.title),
                    top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp + if (LocalWide.current) PadTopRowGap else 0.dp, // iOS Theme.placeSheetTop
                    bottom = SUBPAGE_HEADER_BOTTOM,
                    underStatusBar = LocalWide.current, // the phone's sheet card already stands below the status bar
                    lead = { PageBack(pushed.back) },
                    trail = { right(); PlaceCloseButton(placeDeep) },
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title, SwiftlyHeaderTitleStyle.Subpage) }
            } else if (placeClose != null || padColumn) {
                // The first page of a place sheet, and every page in a column of the split profile: the big title left, no way back.
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Tab, leadingInset = Theme.edgeSpacing, trailingInset = Theme.backInset,
                    scrolled = offset(), compact = SwiftlyHeaderCompact(pushed.title),
                    top = if (LocalWide.current) PadTopRowGap + Theme.headerTop else de.paulherter.swiftly.design.SwiftlyTokens.Spacing.lg.dp, // iOS Theme.placeHeaderTop / placeSheetTop
                    underStatusBar = LocalWide.current, // the phone's sheet card already stands below the status bar
                    trail = { if (placeClose != null) PlaceCloseButton(placeClose) },
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title) }
            } else {
                SwiftlyPageHeader(
                    SwiftlyHeaderMode.Pushed, leadingInset = Theme.backInset, trailingInset = Theme.backInset,
                    scrolled = offset(), stacked = pushed.stacked, compact = SwiftlyHeaderCompact(pushed.title),
                    bottom = SUBPAGE_HEADER_BOTTOM,
                    lead = { PageBack(pushed.back) },
                    trail = right,
                    below = { below?.invoke(offset()) },
                ) { SwiftlyHeaderTitle(pushed.title, SwiftlyHeaderTitleStyle.Subpage) }
            }
        }
    }) { top ->
        CompositionLocalProvider(LocalTabRoom provides 0.dp) {
            content(top)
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
 * scroll view around [content] (at most `formWidth` wide, side margin, `sm` above, `xl` below; [centered] puts a short page in the
 * middle), the buttons in [dock] sit at the bottom of the screen above the keyboard. [form] is the page's title; `null` is the first
 * start, where the page is the whole screen and only the arrow stands on top (none without [back]).
 */
@Composable
fun Subpage(
    app: SwiftlyApplication,
    form: String?,
    back: (() -> Unit)? = null,
    glow: LookGlow = LookGlow.Soft,
    centered: Boolean = false,
    /** The row marked with [loginMiddle] stands in the vertical middle of the page (iOS `Subpage(form:middleRow:)`, the Quick Connect code). */
    middleRow: Boolean = false,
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
            androidx.compose.foundation.layout.BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val minHeight = maxHeight
                Box(Modifier.fillMaxSize().verticalScroll(androidx.compose.foundation.rememberScrollState()),
                    contentAlignment = androidx.compose.ui.Alignment.TopCenter) {
                    if (middleRow && !centredBlock) {
                        // iOS `.frame(minHeight:, alignment: .loginMiddle)` (PageFrames.swift:601): the block is placed so the marked row's
                        // middle meets the page's middle; never above the top edge.
                        androidx.compose.ui.layout.Layout({
                            androidx.compose.foundation.layout.Column(
                                Modifier.widthIn(max = Theme.formWidth).fillMaxWidth()
                                    .padding(horizontal = Theme.edgeSpacing).padding(top = spacing.sm.dp, bottom = spacing.xl.dp),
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
                        Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().heightIn(min = minHeight)
                            .padding(horizontal = Theme.edgeSpacing).padding(top = blockTop, bottom = spacing.xl.dp),
                        horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
                        verticalArrangement = if (centered || centredBlock) androidx.compose.foundation.layout.Arrangement.Center else androidx.compose.foundation.layout.Arrangement.Top,
                    ) { content(); wideDock() }
                }
            }
            if (!wide) androidx.compose.foundation.layout.Column(
                Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().align(androidx.compose.ui.Alignment.CenterHorizontally)
                    .padding(horizontal = Theme.edgeSpacing).navigationBarsPadding().padding(bottom = spacing.md.dp),
                verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(spacing.xs.dp),
            ) { dock() }
        }
    }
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
 * [edgeToEdge]: the card covers the whole screen (a player from below): its top corners are the screen's own, so at rest it
 * fills the display and while it moves it is the same rounded element; a vertical drag anywhere on it moves it.
 */
@Composable
fun PlaceSheet(opened: Boolean, close: () -> Unit, onGone: () -> Unit, back: () -> Unit = close, edgeToEdge: Boolean = false,
               content: @Composable () -> Unit) {
    val rise = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    val drag = androidx.compose.runtime.remember { androidx.compose.animation.core.Animatable(0f) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val motion = de.paulherter.swiftly.design.SwiftlyTokens.Motion.sheet
    // Every opening starts at the top like the iOS system sheet: a new key per opening, so the pages' saved scroll positions
    // (the host keeps them by page) are not taken back (round 6, cell 7: the profile reopened scrolled, the account card hidden).
    val openings = androidx.compose.runtime.remember { androidx.compose.runtime.mutableIntStateOf(0) }
    // `rise` runs 0..1 and the card moves by `rise` times the screen height: the spring's default rest threshold (0.01) would stop it
    // up to a hundredth of the height (about 24 px) short of its place and snap the last stretch in one frame. A quarter pixel instead.
    val screenHeight = androidx.compose.ui.platform.LocalContext.current.resources.displayMetrics.heightPixels
    val rest = 0.25f / screenHeight
    // The finger's speed when a release closes the card (px/s, down): the closing spring starts with it, so the card goes on at
    // the speed the finger let go and does not stop and start again.
    val flung = androidx.compose.runtime.remember { floatArrayOf(0f) }
    androidx.compose.runtime.LaunchedEffect(opened) {
        if (opened) { openings.intValue++; drag.snapTo(0f); rise.animateTo(1f, motion.spec(visibilityThreshold = rest)) }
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
        val top = if (wideSheet || edgeToEdge) 0.dp else androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
        val corner = if (edgeToEdge) screenCorner() ?: Theme.cornerSheet else Theme.cornerSheet
        // Edge to edge stays the same rounded element in a wide window too (the iPad's cover is a card with the screen's corners).
        val shape = if (wideSheet && !edgeToEdge) androidx.compose.ui.graphics.RectangleShape
            else smoothRoundedShape(topStart = corner, topEnd = corner)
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
            .then(if (wideSheet || edgeToEdge) Modifier else Modifier.consumeWindowInsets(androidx.compose.foundation.layout.WindowInsets.statusBars))
            // Edge to edge: a vertical drag anywhere that the content leaves over moves the card (its timeline takes the horizontal ones).
            .then(if (edgeToEdge) Modifier.draggable(dragState, androidx.compose.foundation.gestures.Orientation.Vertical,
                onDragStopped = { v -> release(v) }) else Modifier)
            .nestedScroll(pullFromContent)) {
            androidx.compose.runtime.key(openings.intValue) { content() }
            // The grab edge: a drag down moves the card with the finger; past a fifth of the screen or a flick it closes.
            if (!edgeToEdge) Box(Modifier.fillMaxWidth().height(SheetGrabHeight)
                .draggable(dragState, androidx.compose.foundation.gestures.Orientation.Vertical,
                    onDragStopped = { v -> release(v) }))
        }
    }
}

private val SheetGrabHeight = 28.dp

/** The radius of the screen's own top corners (Android 12 and later report it), `null` where the device does not say. */
@Composable
private fun screenCorner(): Dp? {
    if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) return null
    val view = androidx.compose.ui.platform.LocalView.current
    val px = view.rootWindowInsets?.getRoundedCorner(android.view.RoundedCorner.POSITION_TOP_LEFT)?.radius ?: return null
    if (px <= 0) return null
    return with(androidx.compose.ui.platform.LocalDensity.current) { px.toDp() }
}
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
