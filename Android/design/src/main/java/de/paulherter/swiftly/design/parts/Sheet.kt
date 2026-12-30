// Twin of Parts/Sheet.swift: one sheet family. The card from below with the physics of Apple's sheet (rubber band, momentum into the
// spring, a flick closes), the scrim, the handle, the heading, the rows, the hairline and the cancel row are written once. A mode
// says what the sheet holds (a choice, a list of actions, or free content); the device only changes the carrier: touch draws the card
// from below, the desktop a centred window sheet, the TV a panel in the middle. The rows are `SwiftlyRow`, the same as in settings.
// Differs from iOS: the carrier is a composable you place over the page (`SwiftlySheetCarrier`; a SwiftUI modifier can hang an
// overlay, Compose cannot); `opened` is a value plus `onOpenedChange` instead of a Binding; the card reports "gone" when its exit
// animation ends (no `SheetRise` animatable); the finger's velocity enters the spring in px/s; the home-indicator gap is the
// navigation-bar inset; back (gesture or key) closes it; the focus memory is Compose's own. Icons are slots.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.SwiftlyVisibility
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.max
import androidx.compose.foundation.layout.offset
import kotlin.math.roundToInt
import kotlin.math.sqrt

// MARK: Mode and look

/** What the sheet is for. */
enum class SwiftlySheetMode {
    /** "Which one?": a title, entries with the chosen one checked, cancel. */
    Selection,
    /** "What now?": a title, a list of actions (a warning colour for what cannot be taken back), cancel. */
    Action,
    /** Anything else (a detail, a form, a flow): the card and its physics; the content brings its own heading and rows. */
    Detail,
}

/**
 * Back (key or gesture) while a sheet is open. The design module has no activity dependency, so the app provides the real
 * `BackHandler` here (`androidx.activity.compose`); the default does nothing.
 */
val LocalSwiftlyBackHandler = staticCompositionLocalOf<@Composable (enabled: Boolean, onBack: () -> Unit) -> Unit> { { _, _ -> } }

/** The upright tablet's sheet around the support page: the page says how many dp of it do not fit, the sheet grows by them. `null` elsewhere. */
internal val LocalSwiftlySheetGrow = staticCompositionLocalOf<((Float) -> Unit)?> { null }

/** What follows the app: the typeface, the icons, the warning colour and the words of the fixed labels. The rest is tokens. */
data class SwiftlySheetLook(
    val typeface: SwiftlyTypeface? = null,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    /** The colour of a destructive action; a function because it follows the user's look while the app runs. */
    val warning: () -> Color = { SwiftlyTokens.Colors.stateWarning.color },
    /** An icon by name at a size in points (`null`: the font's). */
    val icon: (String, Float?) -> SwiftlyGlyphSlot = { _, _ -> { } },
    /** The word of the cancel row. */
    val cancel: String = "Abbrechen",
) {
    val rowLook: SwiftlyRowLook
        get() = SwiftlyRowLook(accent = accent, line = SwiftlyTokens.Colors.colorSeparator.color, warning = warning(), typeface = typeface, glyph = { icon(it, null) })
}

val LocalSwiftlySheetLook = compositionLocalOf { SwiftlySheetLook() }

/** Which row size a sheet's rows take on this device. */
@Composable
fun sheetRowSize(): SwiftlyDevice = when (SwiftlyDevice.current) {
    SwiftlyDevice.Tv -> SwiftlyDevice.Tv
    SwiftlyDevice.Desktop -> SwiftlyDevice.Desktop
    else -> SwiftlyDevice.Phone
}

// MARK: Pieces: heading, hairline, cancel, list fade

/** The heading of a sheet: left-aligned, no line below (the spacing does it). */
@Composable
fun SwiftlySheetTitle(text: String, modifier: Modifier = Modifier, lines: Int = 1) {
    BasicText(
        text,
        modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.page.dp)
            .padding(
                top = (if (SwiftlyDevice.current.isTouch) SwiftlyPartsTheme.sheetTitleTop else SwiftlyPartsTheme.sheetTitleTopPanel).dp,
                bottom = SwiftlyPartsTheme.sheetTitleBottom.dp,
            ).semantics { heading() },
        style = partText(SwiftlyTokens.TypeScale.headingSection).copy(color = SwiftlyTokens.Colors.textPrimary.color), maxLines = lines,
        overflow = TextOverflow.Ellipsis,
    )
}

/** The hairline between rows of a sheet (and of any list on the same card): continuous, one pixel. */
@Composable
fun SwiftlySheetLine(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().height(SwiftlyPartsTheme.rowHairline.dp).background(SwiftlyTokens.Colors.colorSeparator.color))
}

/** The last row of a sheet. [text] is the word when the core gives it (the report sheet); `null` is the look's own. */
@Composable
fun SwiftlySheetCancel(modifier: Modifier = Modifier, text: String? = null, perform: () -> Unit) {
    val look = LocalSwiftlySheetLook.current
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(
        modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.rowPick.dp).rowPressVeil(pressed)
            .clickable(source, indication = null, role = Role.Button, onClick = perform),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(text ?: look.cancel, style = partText(SwiftlyTokens.TypeScale.labelButton).copy(color = SwiftlyTokens.Colors.textPrimary.color))
    }
}

/** A sheet's list fades at the edge where more rows run on; a list that fits keeps clean edges. Every scrolling list in a sheet carries this. */
fun Modifier.swiftlySheetListFade(state: ScrollState): Modifier =
    graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        // Steps of a tenth over the travel: the mask is redrawn only while an edge comes or goes.
        fun step(v: Float): Float = ((v / density / SwiftlyPartsTheme.sheetFadeTravel).coerceIn(0f, 1f) * 10).roundToInt() / 10f
        val above = step(state.value.toFloat())
        val below = step((state.maxValue - state.value).toFloat())
        val depth = SwiftlyPartsTheme.sheetFadeDepth.dp.toPx().coerceAtMost(size.height / 2)
        if (above > 0f) {
            drawRect(Brush.verticalGradient(listOf(SwiftlyTokens.Colors.baseBlack.color.copy(alpha = 1f - above), SwiftlyTokens.Colors.baseBlack.color), startY = 0f, endY = depth), size = Size(size.width, depth), blendMode = BlendMode.DstIn)
        }
        if (below > 0f) {
            drawRect(
                Brush.verticalGradient(listOf(SwiftlyTokens.Colors.baseBlack.color, SwiftlyTokens.Colors.baseBlack.color.copy(alpha = 1f - below)), startY = size.height - depth, endY = size.height),
                topLeft = androidx.compose.ui.geometry.Offset(0f, size.height - depth), size = Size(size.width, depth), blendMode = BlendMode.DstIn,
            )
        }
    }

// MARK: The sheet

/** `Detail`: the card and its physics around content of the caller's. [dimmed] `false`: no scrim and no tap-to-close; [light] a glow at the top of the card. */
@Composable
fun SwiftlySheet(
    opened: Boolean,
    onOpenedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    dimmed: Boolean = true,
    light: (@Composable () -> Unit)? = null,
    onGone: (() -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) = SwiftlySheetCarrier(opened, onOpenedChange, modifier, dimmed, light, onGone, sheetContent = content)

/** `Selection`: a title and the entries; the chosen one carries the check. Names from the server stay verbatim. */
@Composable
fun <Record> SwiftlySheet(
    opened: Boolean,
    onOpenedChange: (Boolean) -> Unit,
    title: String,
    entries: List<Record>,
    label: (Record) -> String,
    isSelected: (Record) -> Boolean,
    select: (Record) -> Unit,
    modifier: Modifier = Modifier,
    category: (Record) -> String? = { null },
    under: (Record) -> String? = { null },
    onGone: (() -> Unit)? = null,
) = SwiftlySheetCarrier(opened, onOpenedChange, modifier, onGone = onGone) {
    SwiftlySelectionList({ onOpenedChange(false) }, title, entries, label, isSelected, select, category, under)
}

/** `Action`: a title, an optional note and the actions; the sheet closes before an action runs. */
@Composable
fun SwiftlySheet(
    opened: Boolean,
    onOpenedChange: (Boolean) -> Unit,
    title: String,
    actions: List<SwiftlySheetAction>,
    modifier: Modifier = Modifier,
    note: String? = null,
    onGone: (() -> Unit)? = null,
) = SwiftlySheetCarrier(opened, onOpenedChange, modifier, onGone = onGone) {
    SwiftlyActionList({ onOpenedChange(false) }, title, actions, note)
}

/** One action of an `Action` sheet. [cautionary]: a warning colour for whatever deletes or discards. */
class SwiftlySheetAction(val symbol: String, val title: String, val cautionary: Boolean = false, val perform: () -> Unit)

/** The content of a `Selection` sheet. [category] is a heading before an entry; [under] a second line under it. */
@Composable
fun <Record> SwiftlySelectionList(
    close: () -> Unit,
    title: String,
    entries: List<Record>,
    label: (Record) -> String,
    isSelected: (Record) -> Boolean,
    select: (Record) -> Unit,
    category: (Record) -> String? = { null },
    under: (Record) -> String? = { null },
) {
    val look = LocalSwiftlySheetLook.current
    val scroll = rememberScrollState()
    SwiftlySheetTitle(title)
    // As tall as the entries, at most `sheetListMax`: a bare max height would leave dead space below the last row.
    Column(Modifier.heightIn(max = SwiftlyPartsTheme.sheetListMax.dp).swiftlySheetListFade(scroll).verticalScroll(scroll)) {
        entries.forEach { record ->
            category(record)?.let { over ->
                Column(Modifier.fillMaxWidth()) {
                    SwiftlySheetLine()
                    BasicText(
                        over, // Normal case like iOS Sheet.swift:310 (`Text(over)`, no textCase)
                        Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.page.dp)
                            .padding(top = SwiftlyPartsTheme.sheetGroupTop.dp, bottom = SwiftlyPartsTheme.sheetGroupBottom.dp).semantics { heading() },
                        style = partText(SwiftlyPartsTheme.sheetGroup).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                    )
                }
            }
            SwiftlyRow(
                SwiftlyRowMode.ListEntry, label(record), under = under(record), selected = isSelected(record), size = sheetRowSize(),
                look = look.rowLook, action = { select(record); close() },
            )
        }
    }
    SwiftlySheetLine()
    SwiftlySheetCancel(perform = close)
}

/** The content of an `Action` sheet. */
@Composable
fun SwiftlyActionList(close: () -> Unit, title: String, actions: List<SwiftlySheetAction>, note: String? = null) {
    val look = LocalSwiftlySheetLook.current
    SwiftlySheetTitle(title)
    if (note != null) {
        BasicText(
            note,
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.page.dp).padding(bottom = SwiftlyPartsTheme.sheetTitleBottom.dp),
            style = partText(SwiftlyPartsTheme.sheetNote).copy(color = SwiftlyTokens.Colors.textSecondary.color),
        )
    }
    // By position, not by identity: a page that rebuilds its list on every redraw must not insert new rows in the middle of the slide-up.
    actions.forEachIndexed { index, action ->
        if (index > 0) SwiftlySheetLine()
        SwiftlyRow(
            if (action.cautionary) SwiftlyRowMode.Destructive else SwiftlyRowMode.Action, action.title,
            icon = look.icon(action.symbol, SwiftlyPartsTheme.rowIconSize), size = sheetRowSize(), look = look.rowLook,
            action = { close(); action.perform() },
        )
    }
    SwiftlySheetLine()
    SwiftlySheetCancel(perform = close)
}

// MARK: The physics, once

/** How much room a sheet card keeps under its last row. */
internal object SwiftlySheetFoot {
    /** [home]: the height of the navigation bar or keyboard. A floating card keeps at least its own margin where there is none. */
    fun room(home: Float, floating: Boolean): Float = if (floating) max(home, SwiftlyTokens.Spacing.md) else home
}

/**
 * The sheet family's physics: the rubber band and the spring that takes the finger's speed. The card from below and the player's
 * menu sheet both call this, so a release feels the same everywhere (no second copy of the numbers). Lengths in px.
 */
object SwiftlySheetPhysics {
    /** What a pull beyond the edge gives (the formula of `UIScrollView`): [distance] of finger travel against a sheet of [height]. */
    fun rubber(distance: Float, height: Float): Float {
        val d = max(height, 1f)
        return (1f - (1f / (distance * SwiftlyPartsTheme.sheetRubber / d + 1f))) * d
    }

    /** The spring's damping ratio: [critical] damps it exactly (no overshoot, no bounce at the end). */
    fun spec(critical: Boolean = false): SpringSpec<Float> {
        val stiffness = SwiftlyPartsTheme.sheetSpringStiffness
        val damping = if (critical) 2f * sqrt(stiffness) else SwiftlyPartsTheme.sheetSpringDamping
        return spring(dampingRatio = damping / (2f * sqrt(stiffness)), stiffness = stiffness)
    }

    /** The finger's speed (px/s, positive down), limited to `sheetMomentumLimit` legs per second like the SwiftUI `initialVelocity`. */
    fun velocity(from: Float, to: Float, momentum: Float): Float {
        val leg = max(abs(to - from), 1f)
        val limit = SwiftlyPartsTheme.sheetMomentumLimit
        return (momentum / leg).coerceIn(-limit, limit) * leg
    }

    /** Until the card rises it is not to be seen: on its first frame its height is not known yet, so a tall one stands inside the screen. */
    fun alpha(risen: Boolean, reduce: Boolean, fade: Float): Float = if (risen || reduce) fade else 0f

}

// MARK: The carrier

/**
 * Hangs a sheet over the page it is placed in (fill the page's box): the card from below with Apple's physics on touch, a window
 * sheet on the desktop, a panel on the TV. `opened` is the only state; the slide-up and the scrim belong here, never at the call
 * site. [onGone] is called once the closing card has left the screen (the end of its own animation). Only the phone's card reports it.
 * [large]: the card always takes the full height below the status bar, on the page's ground instead of glass, and the content fills
 * it; [window]: where the page has room for that size and a margin, the large card is a window of that size in the middle instead
 * (iOS `presentationSizing(.fitted)`). [scrollsContent] `false`: the content pins rows below a scroll area of its own; it gets the free height as its limit.
 */
@Composable
fun SwiftlySheetCarrier(
    opened: Boolean,
    onOpenedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    dimmed: Boolean = true,
    light: (@Composable () -> Unit)? = null,
    onGone: (() -> Unit)? = null,
    large: Boolean = false,
    scrollsContent: Boolean = true,
    window: Size? = null,
    sheetContent: @Composable ColumnScope.() -> Unit,
) {
    val look = LocalSwiftlySheetLook.current
    val body: @Composable () -> Unit = {
        when (SwiftlyDevice.current) {
            SwiftlyDevice.Desktop -> PanelSheet(opened, onOpenedChange, modifier, SwiftlyPartsTheme.sheetWidthMac, false, sheetContent)
            SwiftlyDevice.Tv -> PanelSheet(opened, onOpenedChange, modifier, SwiftlyPartsTheme.sheetWidthTV, true, sheetContent)
            else -> CardFromBelow(opened, onOpenedChange, modifier, dimmed, light, onGone, large, scrollsContent, window, sheetContent)
        }
    }
    if (look.typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides look.typeface, content = body) else body()
}

/** The desktop's window sheet and the TV's panel: a card in the middle over the scrim; Escape / Back closes it (the cancel row answers it). */
@Composable
private fun PanelSheet(
    opened: Boolean, onOpenedChange: (Boolean) -> Unit, modifier: Modifier, width: Float, padded: Boolean, content: @Composable ColumnScope.() -> Unit,
) {
    LocalSwiftlyBackHandler.current(opened) { onOpenedChange(false) }
    Box(modifier.fillMaxSize()) {
        SwiftlyVisibility(opened, enter = fadeIn(motion(SwiftlyMotion.Role.Select)), exit = fadeOut(motion(SwiftlyMotion.Role.Select))) {
            Box(
                Modifier.fillMaxSize().background(SwiftlyTokens.Colors.surfaceOverlay.color)
                    .pointerInput(Unit) { detectTapGestures { onOpenedChange(false) } },
            )
        }
        SwiftlyVisibility(
            opened, Modifier.align(Alignment.Center),
            enter = fadeIn(motion(SwiftlyMotion.Role.Menu)) + scaleIn(motion(SwiftlyMotion.Role.Menu), initialScale = SwiftlyTokens.Motion.menu.scale ?: 1f),
            exit = fadeOut(motion(SwiftlyMotion.Role.Menu)) + scaleOut(motion(SwiftlyMotion.Role.Menu), targetScale = SwiftlyTokens.Motion.menu.scale ?: 1f),
        ) {
            val shape = smoothRoundedShape(SwiftlyCorner.card.dp)
            Column(
                Modifier.width(width.dp).clip(shape).background(SwiftlyTokens.Colors.surfaceControl.color, shape)
                    .then(if (padded) Modifier.padding(SwiftlyPartsTheme.sheetPanelPad.dp) else Modifier)
                    .pointerInput(Unit) { detectTapGestures { } },
                content = content,
            )
        }
    }
}

/**
 * The card from below, recalculated with Apple's physics. It runs to the bottom edge (rounded at the top; the pad card floats),
 * is ours because there is no API for it, and brings what makes motion smooth:
 * - a rubber band upward (the formula of `UIScrollView`): nothing to see up there, but the finger must feel something;
 * - the momentum goes into the spring (initial velocity): the difference between "snaps back" and "glides back";
 * - a fast swipe closes even if short, and the threshold is a share of the card's height, not a fixed number.
 */
@Composable
private fun CardFromBelow(
    opened: Boolean, onOpenedChange: (Boolean) -> Unit, modifier: Modifier, dimmed: Boolean, light: (@Composable () -> Unit)?,
    onGone: (() -> Unit)?, large: Boolean, scrollsContent: Boolean, window: Size?,
    content: @Composable ColumnScope.() -> Unit,
) {
    val density = LocalDensity.current
    val reduce = LocalReduceMotion.current
    val haptics = LocalSwiftlyHaptics.current
    val scope = rememberCoroutineScope()
    val bleedPx = with(density) { SwiftlyPartsTheme.sheetBleed.dp.toPx() }
    val flickPx = with(density) { SwiftlyPartsTheme.sheetFlick.dp.toPx() }

    /** The card has risen and its leaving has not been reported yet. */
    var owesGone by remember { mutableStateOf(false) }
    var cardH by remember { mutableFloatStateOf(0f) }
    var carrierH by remember { mutableFloatStateOf(0f) }
    var pull by remember { mutableFloatStateOf(0f) }
    var risen by remember { mutableStateOf(false) }
    /** Put in place one beat after `opened`, so the card is measured below the screen before it rises. */
    var settled by remember { mutableStateOf(false) }
    /** The card's content is built from its first opening on and kept afterwards (so it can slide out). */
    var built by remember { mutableStateOf(false) }
    val rest = remember { Animatable(0f) }
    val scroll = rememberScrollState()
    val present = opened && settled
    val screen = LocalConfiguration.current
    val framed = if (window == null || !large) null else SwiftlySupportPageMetric.framed(screen.screenWidthDp.toFloat(), screen.screenHeightDp.toFloat())
    val upright = framed == SwiftlySupportPageMetric.sheet
    /** The upright sheet's height once its page asked for more. It never shrinks again, so nothing jumps between offer and thanks. */
    var grown by remember { mutableFloatStateOf(0f) }
    val framedH = if (upright) SwiftlySupportPageMetric.sheetHeight(grown, 0f, screen.screenHeightDp.toFloat()) else framed?.height ?: 0f
    val grow: (Float) -> Unit = { missing -> grown = SwiftlySupportPageMetric.sheetHeight(grown, missing, screen.screenHeightDp.toFloat()) }
    // A window in the middle has half the free room more to go until it is below the screen.
    val hiddenY = cardH + bleedPx + if (framed != null) max(carrierH - cardH, 0f) / 2 else 0f

    fun reportGone() {
        if (!owesGone || opened) return
        owesGone = false
        onGone?.invoke()
    }

    LaunchedEffect(opened) {
        if (opened) {
            built = true
            owesGone = true
            // The next content starts at its top, not where the last one was left.
            scroll.scrollTo(0)
            delay(SwiftlyPartsTheme.sheetSettleMillis)
            settled = true
        } else {
            // A card that never rose has nothing to wait for.
            if (!settled) reportGone()
            settled = false
        }
    }

    val riseSpec = motion<Float>(SwiftlyMotion.Role.Sheet)
    val exitSpec = motion<Float>(SwiftlyMotion.Role.Sheet, exit = true)
    LaunchedEffect(present) {
        if (present) {
            if (reduce) { rest.snapTo(0f); risen = true; return@LaunchedEffect }
            // Opened again while it was still leaving: it turns round where it is, the rest of the finger's pull included.
            rest.snapTo(if (risen) rest.value + pull else hiddenY)
            pull = 0f
            risen = true
            rest.animateTo(0f, riseSpec)
        } else if (risen) {
            // The pull runs out with the card: the sum goes from where the finger left it to below the screen, without a jump.
            if (reduce) delay((SwiftlyTokens.Motion.reduced.response * 1000).toLong())
            else {
                val from = pull
                launch { if (from != 0f) animate(from, 0f, animationSpec = exitSpec) { v, _ -> pull = v } }
                rest.animateTo(hiddenY, exitSpec)
            }
            pull = 0f
            risen = false
            reportGone()
        }
    }

    // Back (key, gesture) closes it while it is open.
    LocalSwiftlyBackHandler.current(opened) { onOpenedChange(false) }

    if (!(opened || owesGone)) return

    val scrimBase by animateAlphaAsState(
        if (present && dimmed) 1f else 0f, motion<Float>(SwiftlyMotion.Role.Sheet, exit = !present), reduce, label = "scrim",
    )
    val fade by animateAlphaAsState(if (reduce && !present) 0f else 1f, motion<Float>(SwiftlyMotion.Role.Instant), reduce, label = "sheetFade")
    val wide = LocalConfiguration.current.screenWidthDp >= 600 || SwiftlyDevice.current == SwiftlyDevice.Pad
    // The keyboard lifts the card instead of covering its foot; what does not fit above it scrolls.
    val home = WindowInsets.navigationBars.union(WindowInsets.ime).asPaddingValues().calculateBottomPadding()
    val foot = if (framed != null) 0.dp else SwiftlySheetFoot.room(home.value, floating = wide).dp
    val handleSpace = SwiftlyPartsTheme.sheetHandleTop + SwiftlyPartsTheme.sheetHandle.height
    val contentMax = max(with(density) { carrierH.toDp().value } - handleSpace - foot.value - 2 * SwiftlyTokens.Spacing.page, 120f)
    // The content is taller than the card may be: it scrolls inside.
    val scrolls = !large && scrollsContent && scroll.maxValue > 0
    val radius = (if (framed != null) SwiftlyCorner.area else SwiftlyTokens.Radius.sheet).dp
    // A card narrower than the screen floats: rounded on all four corners with a margin below (iOS `floating`).
    val surface = if (wide) smoothRoundedShape(topStart = radius, topEnd = radius, bottomStart = radius, bottomEnd = radius) else smoothRoundedShape(topStart = radius, topEnd = radius)

    var dragTotal by remember { mutableFloatStateOf(0f) }
    var springJob by remember { mutableStateOf<Job?>(null) }
    fun springBack(velocity: Float, scope: CoroutineScope) {
        springJob = scope.launch {
            animate(pull, 0f, SwiftlySheetPhysics.velocity(pull, 0f, velocity), SwiftlySheetPhysics.spec()) { v, _ -> pull = v }
        }
    }
    val dragState = rememberDraggableState { delta ->
        dragTotal += delta
        // Downward one to one, upward with resistance.
        pull = if (dragTotal >= 0) dragTotal else -SwiftlySheetPhysics.rubber(-dragTotal, cardH)
    }
    val dragModifier = Modifier.draggable(
        dragState, Orientation.Vertical,
        onDragStarted = { springJob?.cancel(); dragTotal = max(pull, 0f) },
        onDragStopped = { velocity ->
            if (dragTotal > cardH * SwiftlyPartsTheme.sheetCloseShare || velocity > flickPx) {
                onOpenedChange(false)
            } else {
                if (pull > 0) haptics.select()
                springBack(velocity, scope)
            }
        },
    )

    Box(modifier.fillMaxSize().onSizeChanged { carrierH = it.height.toFloat() }) {
        if (dimmed) {
            // The scrim opens with the pull: pulling the card down already brightens the page behind it. It follows the finger one to one.
            val overlay = SwiftlyTokens.Colors.surfaceOverlay
            Box(
                Modifier.fillMaxSize()
                    .drawBehind { drawRect(overlay.color.copy(alpha = overlay.alpha * scrimBase * (1f - (max(pull, 0f) / max(cardH, 1f)).coerceAtMost(1f)))) }
                    .then(if (opened) Modifier.pointerInput(Unit) { detectTapGestures { onOpenedChange(false) } } else Modifier),
            )
        }
        // **A closed card is not in the tree**: it exists from `opened` until its leaving has been reported (`owesGone`).
        Box(
            (if (framed != null) Modifier.align(Alignment.Center).size(framed.width.dp, framedH.dp)
             else Modifier.align(Alignment.BottomCenter).then(if (wide) Modifier.widthIn(max = SwiftlyPartsTheme.sheetWidthRegular.dp) else Modifier).fillMaxWidth())
                .then(if (large && framed == null) Modifier.statusBarsPadding().padding(top = SwiftlyPartsTheme.sheetLargeTop.dp).fillMaxHeight() else Modifier)
                // Reduce Motion: no travel, the card only fades in and out (the finger's pull still moves it).
                // The travel is a placement offset, not a layer translation: the blur behind the glass finds the card's real place
                // on every frame (a translated layer keeps the place it was laid out at, below the screen, and blurs nothing).
                .offset { androidx.compose.ui.unit.IntOffset(0, ((if (risen && !reduce) rest.value else if (reduce) 0f else hiddenY) + pull).roundToInt()) }
                .graphicsLayer { alpha = SwiftlySheetPhysics.alpha(risen, reduce, fade) }
                .onSizeChanged { cardH = it.height.toFloat() }
                // The whole card pulls while the content fits. Once it scrolls, the scroll owns the finger over the content and
                // the handle strip above it pulls the card.
                .then(if (!scrolls) dragModifier else Modifier)
                .semantics { dismiss { onOpenedChange(false); true } },
        ) {
            // The surface reaches further down than the card ever travels: the spring overshoots on opening, and the phone's card
            // runs beyond the bottom edge.
            // At the app's root the card has no page of its own: it blurs the page that is on top (see `SwiftlyHazeStack`).
            val glassHaze = LocalSwiftlyHaze.current ?: LocalSwiftlyHazeStack.current?.top
            val ground = Modifier.matchParentSize().then(if (wide) Modifier.padding(bottom = foot) else Modifier.withBleed(bleedPx))
            if (large) Box(ground.background(SwiftlyTokens.Colors.surfaceBase.color, surface))
            else CompositionLocalProvider(LocalSwiftlyHaze provides glassHaze) { Box(ground.swiftlyGlass(SwiftlyGlass.Level.Blatt, surface)) }
            if (light != null) Box(Modifier.matchParentSize().then(if (wide) Modifier.padding(bottom = foot) else Modifier).clip(surface)) { light() }
            Column(Modifier.fillMaxWidth().then(if (large) Modifier.fillMaxHeight() else Modifier).padding(bottom = foot)) {
                // A window has no handle.
                // White, not dark: something darker than the card reads as a hole. Hidden from TalkBack; the whole card drags.
                if (framed == null) Box(
                    Modifier.fillMaxWidth().then(dragModifier).height((SwiftlyPartsTheme.sheetHandle.height + SwiftlyPartsTheme.sheetHandleTop).dp),
                    contentAlignment = Alignment.TopCenter,
                ) {
                    Box(
                        Modifier.padding(top = SwiftlyPartsTheme.sheetHandleTop.dp).size(SwiftlyPartsTheme.sheetHandle.width.dp, SwiftlyPartsTheme.sheetHandle.height.dp)
                            .background(SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyPartsTheme.sheetHandleOpacity), CircleShape),
                    )
                }
                // The upright tablet's sheet shows none either, but the phone's page in it counts on that room.
                else if (upright) Spacer(Modifier.height((SwiftlyPartsTheme.sheetHandle.height + SwiftlyPartsTheme.sheetHandleTop).dp))
                Column(
                    when {
                        large -> Modifier.fillMaxWidth().weight(1f)
                        scrollsContent -> Modifier.heightIn(max = contentMax.dp).verticalScroll(scroll, enabled = scrolls)
                        else -> Modifier.heightIn(max = contentMax.dp)
                    },
                ) {
                    if (built || opened) CompositionLocalProvider(LocalSwiftlySheetGrow provides if (upright) grow else null) { content() }
                }
            }
        }
    }
}

/** After `matchParentSize`: measures the child [extra] px taller than the parent (the surface that runs beyond the card's bottom). */
private fun Modifier.withBleed(extra: Float): Modifier = layout { measurable, c ->
    val p = measurable.measure(Constraints.fixed(c.maxWidth, c.maxHeight + extra.roundToInt()))
    layout(c.maxWidth, c.maxHeight) { p.place(0, 0) }
}
