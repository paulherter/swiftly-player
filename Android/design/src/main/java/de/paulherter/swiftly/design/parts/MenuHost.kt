// Twin of Parts/MenuHost.swift: the package's own drawing of the hosted menu modes (design: `menu()` and `tileMenu()`). A page calls
// `Modifier.swiftlyPressMenu` / `SwiftlyPressMenu` (long press on a tile), `SwiftlyPopupMenu` (a pick list from a label) or
// `SwiftlyActionListMenu` (a list of actions); this file shows those entries in the family's box instead of any system menu.
//
// Differs from iOS: the host is a composable around the app's root ([SwiftlyMenuHost]) that lays a transparent full-screen layer
// over the page while a menu is open (a SwiftUI full-screen cover cannot be had in Compose, and a `Popup` window would lose the
// page's blur source). The trigger's rectangle is read in window pixels at the moment of the press (no per-scroll work); the
// tile's picture is the graphics layer recorded by `swiftlyPressMenu`; the action list is the family's sheet from below (Sheet.kt),
// carried by the same layer. Back closes the menu. `Reduce Transparency` has no Android signal: without a blur source (or below
// Android 12) the scrim is its tone alone and the glass turns nearly opaque, like on iOS.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.withReducedFadeSeen
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.hazeBlur
import kotlinx.coroutines.delay
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// MARK: What a request is

/** What the host shows: a lifted tile with a box beside it, a pick list that grows out of its label, or the action sheet. */
internal sealed interface SwiftlyMenuRequest {
    val look: SwiftlyMenuLook
    val sheetLook: SwiftlySheetLook
    val haze: HazeState?

    /** Long press on a tile: the tile's picture or the caller's preview, the box beside or under it, over a dimmed blur. */
    class Context(
        val trigger: Rect, val picture: GraphicsLayer?, val preview: (@Composable () -> Unit)?, val shape: SwiftlyPressMenuShape,
        val entries: List<SwiftlyMenuItem>, override val haze: HazeState?, override val look: SwiftlyMenuLook, override val sheetLook: SwiftlySheetLook,
    ) : SwiftlyMenuRequest

    /**
     * A pick list that grows out of its label, no dimming. [covers]: the box lies over its button, its top corner on the button's
     * top corner, as the system menu of a round button opens out of it (the player's "Übergeben an …").
     */
    class Popup(
        val trigger: Rect, val entries: List<SwiftlyMenuItem>, override val haze: HazeState?, override val look: SwiftlyMenuLook,
        override val sheetLook: SwiftlySheetLook, val covers: Boolean = false,
    ) : SwiftlyMenuRequest

    class ActionList(
        val title: String, val message: String?, val entries: List<SwiftlyMenuItem>, val onClosed: () -> Unit,
        override val look: SwiftlyMenuLook, override val sheetLook: SwiftlySheetLook, override val haze: HazeState? = null,
    ) : SwiftlyMenuRequest
}

/** Opens and closes the one menu of a [SwiftlyMenuHost]. A page does not call it directly; the triggers do. */
@Stable
class SwiftlyMenuController internal constructor() {
    internal var request by mutableStateOf<SwiftlyMenuRequest?>(null)
        private set
    private var closeSignal by mutableStateOf(0)
    internal val closeTick: Int get() = closeSignal

    fun showContext(
        trigger: Rect, picture: GraphicsLayer?, preview: (@Composable () -> Unit)?, shape: SwiftlyPressMenuShape,
        entries: List<SwiftlyMenuItem>, haze: HazeState?, look: SwiftlyMenuLook, sheetLook: SwiftlySheetLook,
    ) {
        if (request != null) return
        request = SwiftlyMenuRequest.Context(trigger, picture, preview, shape, entries, haze, look, sheetLook)
    }

    fun showPopup(trigger: Rect, entries: List<SwiftlyMenuItem>, haze: HazeState?, look: SwiftlyMenuLook, sheetLook: SwiftlySheetLook, covers: Boolean = false) {
        if (request != null) return
        request = SwiftlyMenuRequest.Popup(trigger, entries, haze, look, sheetLook, covers)
    }

    fun showActionList(
        title: String, message: String?, entries: List<SwiftlyMenuItem>, look: SwiftlyMenuLook, sheetLook: SwiftlySheetLook, onClosed: () -> Unit = {},
    ) {
        if (request != null) return
        request = SwiftlyMenuRequest.ActionList(title, message, entries, onClosed, look, sheetLook)
    }

    /** A menu of this host stands open (a screen keeps what it hangs from while it does). */
    val isOpen: Boolean get() = request != null

    /** Closes the open menu with its animation. */
    fun close() { if (request != null) closeSignal += 1 }

    internal fun dismiss(done: SwiftlyMenuRequest) { if (request === done) request = null }
}

/** The nearest host; `null` in previews, where a long press does nothing. */
val LocalSwiftlyMenuHost = staticCompositionLocalOf<SwiftlyMenuController?> { null }

/** Closes the open hosted menu; a row calls it after its action ran. */
internal val LocalSwiftlyMenuHostClose = compositionLocalOf { { } }

// MARK: The host

/**
 * Put it once around the app's root (and around a page that is its own window, like the player): it lays the menu layer over
 * what it holds. Every `swiftlyPressMenu`, `SwiftlyPopupMenu` and `SwiftlyActionListMenu` inside finds it.
 */
@Composable
fun SwiftlyMenuHost(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val controller = remember { SwiftlyMenuController() }
    val hazes = remember { SwiftlyHazeStack() }
    Box(modifier) {
        CompositionLocalProvider(LocalSwiftlyMenuHost provides controller, LocalSwiftlyHazeStack provides hazes) { content() }
        val req = controller.request
        if (req != null) key(req) {
            CompositionLocalProvider(LocalSwiftlyHazeStack provides hazes) { SwiftlyMenuLayer(req, controller) }
        }
    }
}

// MARK: Rows and the box

/** A row of the hosted menu: the icon (if any) in front of the title, the family's row height and press colour. */
@Composable
private fun HostRow(entry: SwiftlyMenuEntry, close: () -> Unit, text: de.paulherter.swiftly.design.TypeToken = SwiftlyTokens.TypeScale.labelButton,
                    metric: HostBoxMetric = HostBoxMetric.Family,
                    /** An entry with [SwiftlyMenuEntry.children]: whether they show, and what a tap on it does instead of its action. */
                    opened: Boolean = false, unfold: (() -> Unit)? = null) {
    val ink = if (entry.destructive) SwiftlyTokens.Colors.stateError.color else SwiftlyTokens.Colors.textOnGlass.color
    val look = LocalSwiftlyMenuLook.current
    MenuButton(
        onClick = { if (unfold != null) unfold() else { entry.action(); close() } }, modifier = Modifier.fillMaxWidth(), enabled = entry.enabled, tickOnPress = true,
        contentDescription = entry.title,
    ) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = metric.rowMin.dp)
                .padding(start = metric.rowStart.dp, end = metric.rowEnd.dp, top = metric.rowVertical.dp, bottom = metric.rowVertical.dp),
            horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(metric.iconGap.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (entry.symbol != null) {
                Box(Modifier.width(HostIconSlot.dp), contentAlignment = Alignment.Center) {
                    DrawGlyph(
                        look.icon(entry.symbol, null), SwiftlyTokens.TypeScale.labelButton.size.dp,
                        // The family's rows keep the icon quiet (MenuHost.swift:27); the long press stands in for the system's menu, which
                        // draws it in the tint. A destructive one is in the error colour in both.
                        if (entry.destructive) SwiftlyTokens.Colors.stateError.color
                        else if (metric === HostBoxMetric.Context) look.accent else SwiftlyTokens.Colors.textSecondary.color,
                    )
                }
            }
            androidx.compose.foundation.text.BasicText(
                entry.title, Modifier.weight(1f),
                // The long press never cuts a label: with larger text "Aus Weiterschauen entfernen" needs a third line, and the box scrolls.
                style = partText(text).copy(color = ink), maxLines = if (metric === HostBoxMetric.Context) Int.MAX_VALUE else 2,
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
            )
            if (unfold != null) DrawGlyph(look.icon(if (opened) "chevron.down" else "chevron.right", HostChevron), HostChevron.dp, SwiftlyTokens.Colors.textSecondary.color)
        }
    }
}

/** The chevron of an entry with entries behind it. */
private const val HostChevron = 13f

/** MenuHost.swift:24: the icon column of a hosted row, 20 pt. */
private const val HostIconSlot = 20f

/** Box and row measures of a hosted box: the family's menus, or the long-press box that stands in for the system context menu. */
internal class HostBoxMetric(
    val radius: Float, val pad: Float, val rowMin: Float, val rowVertical: Float, val rowStart: Float, val rowEnd: Float, val iconGap: Float,
) {
    companion object {
        val Family = HostBoxMetric(
            SwiftlyMenuMetric.radius, SwiftlyMenuMetric.boxPad, SwiftlyMenuMetric.row, 0f,
            SwiftlyTokens.Spacing.md, SwiftlyTokens.Spacing.md, SwiftlyTokens.Spacing.md,
        )
        /**
         * The iPhone's system context menu (Parts/PressMenu.swift:63 `contextMenu`, so no numbers in our code), measured on the
         * checker's runde8 sheet 16 (Küstenwache in Serien): corner about 26 pt (`radius.area`), 9 pt inside the box, a one-line row
         * 43 pt and a two-line row 62 pt (the text plus about 11.5 above and below), icon centre 39 pt and text 63 pt from the box's
         * left edge. Android had the family's 44 pt rows with no air, so a wrapped label touched its neighbours.
         */
        val Context = HostBoxMetric(
            SwiftlyTokens.Radius.area, 9f, 43f, 11.5f, 20f, 16f, 14f,
        )
    }
}

@Composable
private fun HostLine() {
    Box(
        Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp, vertical = (SwiftlyTokens.Spacing.xs + 2).dp)
            .height(SwiftlyTokens.Size.edgeLine.dp).background(SwiftlyTokens.Colors.colorSeparator.color),
    )
}

/** The entries in the family's box: the one glass, hairline edge, the menu radius and shadow. */
@Composable
private fun HostBox(
    width: Float, maxHeight: Float, entries: List<SwiftlyMenuItem>, modifier: Modifier = Modifier, onSize: (Float, Float) -> Unit = { _, _ -> },
    text: de.paulherter.swiftly.design.TypeToken = SwiftlyTokens.TypeScale.labelButton, metric: HostBoxMetric = HostBoxMetric.Family,
) {
    val pad = metric.pad
    val close = LocalSwiftlyMenuHostClose.current
    val density = LocalDensity.current
    val shape = smoothRoundedShape(metric.radius.dp)
    // Over the player's picture (a surface no blur can read) the box draws the picture's live copy under it, blurred and lit like
    // the iPhone's system menu there (see [SwiftlyHostPictureLook]); elsewhere the menu glass. The player marks such a box by
    // handing over its still copy ([LocalSwiftlyPlayerBackdrop]) when it opens it.
    // Both copies change many times a second; the box asks only whether they are there.
    val live = LocalSwiftlyPlayerPicture.current
    val still = LocalSwiftlyPlayerBackdrop.current
    val pictured by remember(live, still) { androidx.compose.runtime.derivedStateOf { live?.value != null && still?.value != null } }
    val picture = live?.takeIf { pictured && SwiftlyGlass.blurAvailable }
    Box(
        modifier.width(width.dp)
            .then(if (picture != null) Modifier.clip(shape) else Modifier)
            .onSizeChanged { with(density) { onSize(it.width.toDp().value, it.height.toDp().value) } },
    ) {
        if (picture != null) {
            Box(
                Modifier.matchParentSize()
                    .swiftlyPictureUnder(picture, SwiftlyHostPictureLook.sigma.dp)
                    .background(SwiftlyHostPictureLook.material, shape)
                    .border(SwiftlyTokens.Backdrop.glassRimWidth.dp, SwiftlyGlass.rim(true), shape),
            )
        } else Box(Modifier.matchParentSize().swiftlyGlass(SwiftlyGlass.Level.Menue, shape))
        Column(Modifier.fillMaxWidth().padding(pad.dp).heightIn(max = (maxHeight - 2 * pad).dp).verticalScroll(rememberScrollState())) {
            // An entry with entries behind it takes the box over: it stays as the head, its rows follow; a tap on the head goes back.
            var unfolded by remember(entries) { mutableStateOf<SwiftlyMenuEntry?>(null) }
            val reduce = LocalReduceMotion.current
            val fade = SwiftlyMenuMotion.level<Float>()
            val grow = SwiftlyMenuMotion.open<androidx.compose.ui.unit.IntSize>()
            androidx.compose.animation.AnimatedContent(
                unfolded, label = "menuUnfold",
                transitionSpec = {
                    (androidx.compose.animation.fadeIn(fade) togetherWith androidx.compose.animation.fadeOut(fade))
                        .using(androidx.compose.animation.SizeTransform(clip = true) { _, _ -> if (reduce) androidx.compose.animation.core.snap() else grow })
                },
            ) { head ->
                Column(Modifier.fillMaxWidth()) {
                    if (head != null) {
                        HostRow(head, close, text, metric, opened = true) { unfolded = null }
                        head.children.forEach { HostRow(it, close, text, metric) }
                    } else for (item in entries) when (item) {
                        is SwiftlyMenuEntry -> HostRow(item, close, text, metric, unfold = if (item.children.isEmpty()) null else ({ unfolded = item }))
                        SwiftlyMenuLine -> HostLine()
                        is SwiftlyMenuHeader -> HostHeader(item.text, metric)
                    }
                }
            }
        }
    }
}

/** The quiet title of a hosted box. */
@Composable
private fun HostHeader(text: String, metric: HostBoxMetric) {
    androidx.compose.foundation.text.BasicText(
        text, Modifier.fillMaxWidth().padding(start = metric.rowStart.dp, end = metric.rowEnd.dp, top = metric.rowVertical.dp + SwiftlyTokens.Size.menuPadS.dp, bottom = metric.rowVertical.dp + SwiftlyTokens.Size.menuPadS.dp),
        style = partText(SwiftlyTokens.TypeScale.labelButton).copy(color = SwiftlyTokens.Colors.textSecondary.color), maxLines = 2,
        overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
    )
}

/**
 * The hand-over box over the picture. On the iPhone it is the system menu; measured there on the same still frame (a row inside
 * the box against the picture beside it, fitted as `gain * gauss(picture, sigma) + lift`): sigma 17 pt, gain 0.73, lift 30. A
 * grey layer of 111 at 0.27 over the blurred copy gives that gain and lift; no menu tint on top.
 */
internal object SwiftlyHostPictureLook {
    const val sigma = 17f
    val material = Color(red = 111, green = 111, blue = 111, alpha = (0.27f * 255).toInt())
}

/** The box's size before it is measured, from its entry count (so nothing waits for a measure pass). */
private fun estimateBox(width: Float, maxHeight: Float, rows: Int, metric: HostBoxMetric = HostBoxMetric.Family): Pair<Float, Float> {
    val pad = metric.pad
    return width to (min(rows * metric.rowMin, maxHeight - 2 * pad) + 2 * pad)
}

private fun entryCount(entries: List<SwiftlyMenuItem>): Int = entries.count { it is SwiftlyMenuEntry }

// MARK: The layer

@Composable
private fun SwiftlyMenuLayer(req: SwiftlyMenuRequest, controller: SwiftlyMenuController) {
    val reduce = LocalReduceMotion.current
    val open: FiniteAnimationSpec<Float> = SwiftlyMenuMotion.open()
    // The way back ends where the eye no longer sees it: the preview is on its tile again when the layer goes.
    val shut: FiniteAnimationSpec<Float> = SwiftlyMotion.spec(SwiftlyMotion.Role.Quick, reduceMotion = reduce, visibilityThreshold = SwiftlyMotion.ScaleThreshold)
    val progress = remember { Animatable(0f) }
    var shown by remember { mutableStateOf(false) }
    var closing by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { shown = true }
    LaunchedEffect(shown) {
        // Reduce Motion: the one crossfade that stays must be seen, also with the system's animations removed.
        if (shown) withReducedFadeSeen(reduce) { progress.animateTo(1f, open) } else if (closing) {
            withReducedFadeSeen(reduce) { progress.animateTo(0f, shut) }
            controller.dismiss(req)
        }
    }
    val close = {
        if (shown) { closing = true; shown = false }
    }
    val tick = controller.closeTick
    LaunchedEffect(tick) { if (tick > 0) close() }
    LocalSwiftlyBackHandler.current(shown) { close() }

    CompositionLocalProvider(
        LocalSwiftlyMenuLook provides req.look, LocalSwiftlySheetLook provides req.sheetLook,
        LocalSwiftlyHaze provides (req.haze ?: LocalSwiftlyHazeStack.current?.top), LocalSwiftlyMenuHostClose provides close,
        LocalSwiftlyTypeface provides (req.look.typeface ?: LocalSwiftlyTypeface.current),
        LocalContentColor provides SwiftlyTokens.Colors.textOnGlass.color,
    ) {
        when (req) {
            is SwiftlyMenuRequest.ActionList -> ActionListLayer(req, controller)
            is SwiftlyMenuRequest.Popup -> HostSurface(req.haze, scrimmed = false, progress.value, close) { size, safe, origin ->
                PopupPlacement(req, size, safe, origin, shown, progress.value, reduce)
            }
            is SwiftlyMenuRequest.Context -> HostSurface(req.haze, scrimmed = true, progress.value, close) { size, safe, origin ->
                ContextPlacement(req, size, safe, origin, shown, progress.value, shut, reduce)
            }
        }
    }
}

/** The full-screen layer: the scrim (a tap on it closes), and the placement over it. [content] gets the size, the safe area and the layer's window origin. */
@Composable
private fun HostSurface(
    haze: HazeState?, scrimmed: Boolean, progress: Float, close: () -> Unit,
    content: @Composable (size: Pair<Float, Float>, safe: SwiftlySafeInsets, origin: Offset) -> Unit,
) {
    val safe = rememberSafeInsets()
    val closeLabel = LocalSwiftlyPartLabels.current.close
    var origin by remember { mutableStateOf(Offset.Zero) }
    BoxWithConstraints(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() }) {
        val size = maxWidth.value to maxHeight.value
        Box(
            Modifier.fillMaxSize()
                .then(if (scrimmed) Modifier.scrim(haze, progress) else Modifier)
                .pointerInput(Unit) { detectTapGestures { close() } }
                .semantics { contentDescription = closeLabel; role = Role.Button; onClick { close(); true } },
        )
        content(size, safe, origin)
    }
}

/**
 * The veil behind a hold menu, not a glass surface: the page's blur and the menu scrim's tone, in with the box.
 * Without a blur source (or below Android 12) the tone alone.
 */
private fun Modifier.scrim(haze: HazeState?, progress: Float): Modifier {
    var m = this.graphicsLayer { alpha = progress.coerceIn(0f, 1f) }
    if (haze != null && SwiftlyGlass.blurAvailable) {
        m = m.hazeBlur(
            input = HazeInput.Sources(haze),
            style = HazeBlurStyle { blurRadius(SwiftlyTokens.Blur.scrimMenu.radius.dp); colorEffects(emptyList()) },
        )
    }
    return m.background(SwiftlyTokens.Colors.scrimMenu.color)
}

// MARK: Pop-up

/** A pick list under (or over) its label, edge flush with the label's nearer side. */
@Composable
private fun PopupPlacement(req: SwiftlyMenuRequest.Popup, size: Pair<Float, Float>, safe: SwiftlySafeInsets, origin: Offset, shown: Boolean, progress: Float, reduce: Boolean) {
    val density = LocalDensity.current
    val local = with(density) {
        Rect(
            (req.trigger.left - origin.x).toDp().value, (req.trigger.top - origin.y).toDp().value,
            (req.trigger.right - origin.x).toDp().value, (req.trigger.bottom - origin.y).toDp().value,
        )
    }
    val (w, h) = size
    val width = min(SwiftlyMenuMetric.width, w - safe.left - safe.right - 2 * SwiftlyMenuMetric.margin)
    val below = h - safe.bottom - local.bottom
    val above = local.top - safe.top
    val goesBelow = below >= min(above, 260f) || below >= above
    val room = max(120f, (if (goesBelow) below else above) - SwiftlyMenuMetric.margin - SwiftlyMenuMetric.gap)
    val right = local.center.x > w / 2
    val left = min(max(if (right) local.right - width else local.left, safe.left + SwiftlyMenuMetric.margin), w - safe.right - SwiftlyMenuMetric.margin - width)
    val unit = TransformOrigin(((local.center.x - left) / width).coerceIn(0f, 1f), if (goesBelow) 0f else 1f)
    var measured by remember { mutableStateOf<Pair<Float, Float>?>(null) }
    // Before the first measure the stack's height comes from the entry count, so a box above its label stands at its place from the first frame.
    val stack = measured ?: estimateBox(width, room, entryCount(req.entries))
    val top = if (req.covers) max(safe.top, local.top)
        else if (goesBelow) local.bottom + SwiftlyMenuMetric.gap
        else max(safe.top + SwiftlyMenuMetric.margin, local.top - SwiftlyMenuMetric.gap - stack.second)
    HostBox(
        width, room, req.entries,
        Modifier.offset { IntOffset(left.dp.roundToPx(), top.dp.roundToPx()) }.menuAppear(progress, unit, reduce),
        onSize = { bw, bh -> measured = bw to bh },
    )
}

// MARK: Context menu

/** The pair's corners: the preview where the tile was (kept on screen), the box on the side with room. */
internal fun placeContextPair(
    previewW: Float, previewH: Float, boxW: Float, boxH: Float, local: Rect, wide: Boolean, gap: Float, bounds: Rect,
): Pair<Offset, Offset> {
    val left = bounds.left; val right = bounds.right; val top = bounds.top; val bottom = bounds.bottom
    // The system's context menu lifts a preview over the middle of the pressed tile (a card wider than the tile stands centred on it).
    val px = min(max(local.center.x - previewW / 2, left), max(left, right - previewW))
    var py = min(max(local.center.y - previewH / 2, top), max(top, bottom - previewH))
    if (wide) {
        val beside = px + previewW + gap
        val bx = if (beside + boxW <= right) beside else max(left, px - gap - boxW)
        return Offset(px, py) to Offset(bx, min(max(py, top), max(top, bottom - boxH)))
    }
    val bx = min(max(px, left), max(left, right - boxW))
    val under = py + previewH + gap
    val over = py - gap - boxH
    if (under + boxH <= bottom) return Offset(px, py) to Offset(bx, under)
    // The iPhone's context menu keeps the box under the preview and lifts the pair until the box ends at the bottom margin
    // (a test: a tile in the lower half, preview moved up, menu under it); only when that would push the preview
    // past the top does the box go above it.
    val lift = under + boxH - bottom
    if (py - lift >= top) { py -= lift; return Offset(px, py) to Offset(bx, py + previewH + gap) }
    if (over >= top) return Offset(px, py) to Offset(bx, over)
    // No side has room: move the pair up together until the box ends at the bottom margin.
    py -= min(under + boxH - bottom, py - top)
    return Offset(px, py) to Offset(bx, py + previewH + gap)
}

/**
 * The tile (or its preview) lifted, a gap, then the box. The preview stays where the tile was; the box takes the side that has
 * room (under it, else above it; beside it on a wide screen, else on its other side) and lines up with the preview's edge. Only
 * when neither side has room is the whole pair moved, and that happens before the first visible frame (both parts are measured
 * first), so nothing jumps. The preview lifts off its tile with the pop spring and grows to its place, the tile's own picture
 * turning into it on the way, and closing takes it back into the tile; the rows follow as a group.
 */
@Composable
private fun ContextPlacement(req: SwiftlyMenuRequest.Context, size: Pair<Float, Float>, safe: SwiftlySafeInsets, origin: Offset, shown: Boolean, progress: Float, shut: FiniteAnimationSpec<Float>, reduce: Boolean) {
    val density = LocalDensity.current
    val local = with(density) {
        Rect(
            (req.trigger.left - origin.x).toDp().value, (req.trigger.top - origin.y).toDp().value,
            (req.trigger.right - origin.x).toDp().value, (req.trigger.bottom - origin.y).toDp().value,
        )
    }
    val (w, h) = size
    val margin = SwiftlyMenuMetric.margin
    val left = safe.left + margin; val right = w - safe.right - margin
    val top = safe.top + margin; val bottom = h - safe.bottom - margin
    val usableW = right - left; val usableH = bottom - top
    val wide = w >= WideScreen
    val boxW = min(ContextMenuWidth, usableW)
    val gap = SwiftlyPressMenuMetric.gap
    val previewMaxW = if (wide) usableW - boxW - gap else usableW
    val previewMaxH = usableH * (if (wide) 1f else PreviewShare)
    // Seeded so nothing waits for a measure pass: the tile's picture is the trigger's size, the box is its entry count times the
    // row height. Only a caller's own preview (size unknown) is measured before it shows.
    var previewSize by remember { mutableStateOf<Pair<Float, Float>?>(null) }
    var boxSize by remember { mutableStateOf<Pair<Float, Float>?>(null) }
    val seedPreview = min(local.width, previewMaxW) to min(local.height, previewMaxH)
    val shownPreview = previewSize ?: seedPreview
    val boxMax = if (wide) usableH else max(160f, usableH - shownPreview.second - gap)
    val shownBox = boxSize ?: estimateBox(boxW, boxMax, entryCount(req.entries), HostBoxMetric.Context)
    val measured = req.preview == null || previewSize != null
    val lifted = shown && measured
    val (previewAt, boxAt) = placeContextPair(
        shownPreview.first, shownPreview.second, shownBox.first, shownBox.second, local, wide, gap, Rect(left, top, left + usableW, top + usableH),
    )
    /** 0: on its tile, 1: at its place. */
    val travel by animateFloatAsState(
        if (lifted) 1f else 0f,
        if (lifted) SwiftlyMotion.spec(SwiftlyMotion.Role.PressPop, reduceMotion = reduce, visibilityThreshold = SwiftlyMotion.ScaleThreshold) else shut,
        label = "menuLift",
    )
    val rowsDelay = (SwiftlyTokens.Motion.pressRowsDelay.response * 1000).toLong()
    var rowsIn by remember { mutableStateOf(false) }
    LaunchedEffect(shown && measured) {
        if (shown && measured) { if (!reduce) delay(rowsDelay); rowsIn = true } else rowsIn = false
    }
    val rows by animateAlphaAsState(
        if (rowsIn) 1f else 0f, if (rowsIn) SwiftlyMenuMotion.open() else SwiftlyMenuMotion.close(), reduce, label = "menuRows",
    )
    val anchor = if (wide) TransformOrigin(if (boxAt.x >= previewAt.x) 0f else 1f, 0.5f) else TransformOrigin(0.5f, if (boxAt.y >= previewAt.y) 0f else 1f)
    val outline: Shape = req.shape.outline

    val own = req.preview
    val picture = req.picture
    val tileScale = if (own != null && shownPreview.first > 0f) local.width / shownPreview.first else 1f
    // The preview: out of the tile to its place (Reduce Motion: it only fades there); never takes a touch.
    Box(
        Modifier
            .offset { IntOffset(previewAt.x.dp.roundToPx(), previewAt.y.dp.roundToPx()) }
            .graphicsLayer {
                transformOrigin = TransformOrigin(0f, 0f)
                if (!reduce) {
                    val s = tileScale + (1f - tileScale) * travel
                    scaleX = s; scaleY = s
                    translationX = (local.left - previewAt.x).dp.toPx() * (1f - travel)
                    translationY = (local.top - previewAt.y).dp.toPx() * (1f - travel)
                }
                alpha = if (!measured) 0f else if (reduce) progress.coerceIn(0f, 1f) else 1f
            }
            .clip(outline)
            .clearAndSetSemantics { },
    ) {
        if (own != null) {
            if (picture != null && !reduce) {
                Box(
                    Modifier.matchParentSize().graphicsLayer { alpha = (1f - travel).coerceIn(0f, 1f) }.drawBehind {
                        if (picture.size.width > 0) scale(this.size.width / picture.size.width, Offset.Zero) { drawLayer(picture) }
                    },
                )
            }
            Box(
                Modifier.widthIn(max = previewMaxW.dp).heightIn(max = previewMaxH.dp)
                    .graphicsLayer { alpha = if (picture != null && !reduce) travel.coerceIn(0f, 1f) else 1f }
                    .onSizeChanged { with(density) { previewSize = it.width.toDp().value to it.height.toDp().value } },
            ) { own() }
        } else if (picture != null) {
            Box(Modifier.size(local.width.dp, local.height.dp).drawBehind { drawLayer(picture) })
        }
    }
    HostBox(
        boxW, boxMax, req.entries,
        Modifier
            .offset { IntOffset(boxAt.x.dp.roundToPx(), boxAt.y.dp.roundToPx()) }
            .graphicsLayer { alpha = if (measured) 1f else 0f }
            .menuAppear(rows, anchor, reduce),
        onSize = { bw, bh -> boxSize = bw to bh },
        text = ContextRowText, metric = HostBoxMetric.Context,
    )
}

/**
 * The long-press box as the iPhone's system context menu draws it (Parts/PressMenu.swift uses `contextMenu`): 250 pt wide, rows in
 * the 17 pt regular body type (measured in a test: 252 pt, 17 pt). The family's other menus keep `menu.width` and labelButton.
 */
private const val ContextMenuWidth = 250f
private val ContextRowText get() = SwiftlyTokens.TypeScale.labelRow

/** MenuHost.swift:325, 329: from this screen width the box sits beside the preview; on a narrow screen the preview takes at most this share of the height. */
private const val WideScreen = 600f
private const val PreviewShare = 0.55f

// MARK: Action list

/** A list of actions: not a box of its own but the family's sheet (flush to the bottom, one surface, one hairline, the cancel row). */
@Composable
private fun ActionListLayer(req: SwiftlyMenuRequest.ActionList, controller: SwiftlyMenuController) {
    var opened by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { opened = true }
    val rows = remember(req) { req.entries.filterIsInstance<SwiftlyMenuEntry>() }
    val finish = { controller.dismiss(req); req.onClosed() }
    // The phone's card reports when it has left; the desktop's and TV's panels have no such report, so the layer goes with the close.
    val reports = SwiftlyDevice.current.isTouch
    LaunchedEffect(opened) {
        if (!opened && !reports && req === controller.request) {
            delay(SheetPanelCloseMillis)
            finish()
        }
    }
    Box(Modifier.fillMaxSize()) {
        SwiftlySheetCarrier(
            opened = opened, onOpenedChange = { opened = it },
            onGone = if (reports) ({ finish() }) else null,
        ) {
            val close = { opened = false }
            if (req.title.isNotEmpty()) SwiftlySheetTitle(req.title, lines = 4)
            if (req.message != null) {
                androidx.compose.foundation.text.BasicText(
                    req.message,
                    Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.page.dp).padding(bottom = SwiftlyPartsTheme.sheetTitleBottom.dp),
                    style = partText(SwiftlyPartsTheme.sheetNote).copy(color = SwiftlyTokens.Colors.textSecondary.color),
                )
            }
            // The same rows as in the floating box, with the sheet's line between them.
            rows.forEachIndexed { index, entry ->
                if (index > 0) SwiftlySheetLine()
                HostRow(entry, close)
            }
            SwiftlySheetLine()
            SwiftlySheetCancel(perform = close)
        }
    }
}

/** How long the desktop's and the TV's panel needs to fade out before the layer goes (Sheet.kt `Role.Select` fade, rounded up). */
private const val SheetPanelCloseMillis = 250L
