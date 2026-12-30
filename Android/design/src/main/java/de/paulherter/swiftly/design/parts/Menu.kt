// Twin of Parts/Menu.swift: one menu family. The context menu on a tile, the pop-up that grows out of a button (the player's menu
// box), the action list and the TV panel are written once: a mode says which one, a size says phone, pad, desktop or TV, and the
// rows know their states (rest, hover or cursor, pressed, focused, selected, loading, disabled). A page never draws a menu or a
// menu row itself. The data of a level ([SwiftlyMenuLevelSpec]) is plain and comes from the core; this file only draws it.
//
// Rows: MenuRows.kt. Hosted popups over the page (context, pop-up, action list): MenuHost.kt. Long-press trigger: PressMenu.kt.
//
// Differs from iOS: no system menus anywhere. The "native" modes of Swift (`contextMenu`, `Menu`, `confirmationDialog`) are our own
// glass popups ([SwiftlyMenuHost]); an action list is the family's sheet from below (Sheet.kt). `@Entry` environment values are
// composition locals; `@Observable` navigator state is Compose state; the navigator's 300 ms "leaving" timer is the box's own
// effect. The TV panel (`SwiftlyMenuPanel`, tvOS only in Swift) is not ported yet: `SwiftlyMenuSize.Tv` and its metrics are here
// so Android TV can add it. The keyboard/pointer cursor is `SwiftlyMenuNavigator.cursor`, fed by hover and by [swiftlyMenuKeys].
package de.paulherter.swiftly.design.parts

import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.Zero
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.design.FullDuration
import de.paulherter.swiftly.design.animateAlphaAsState
import kotlinx.coroutines.withContext
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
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
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.hideFromAccessibility
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.motion
import kotlinx.coroutines.delay
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// MARK: Modes and sizes

/** Which menu it is. */
enum class SwiftlyMenuMode {
    /** Long press on a tile: the family's box with the tile lifted above it ([SwiftlyPressMenu]). */
    Context,
    /** A pop-up from a label, for a short pick list ([SwiftlyPopupMenu]). */
    Popup,
    /** A list of actions in the family's sheet (for what asks "which one?" or "sure?"). */
    ActionList,
    /** The player's box: levels that slide, grown out of the button that opened it (phone, pad, desktop) or docked (TV). */
    Player,
}

/** How big. The device's own size by default. */
enum class SwiftlyMenuSize {
    Phone, Pad, Desktop, Tv;

    val isTv: Boolean get() = this == Tv

    companion object {
        fun of(device: SwiftlyDevice): SwiftlyMenuSize = when (device) {
            SwiftlyDevice.Phone -> Phone
            SwiftlyDevice.Pad -> Pad
            SwiftlyDevice.Desktop -> Desktop
            SwiftlyDevice.Tv -> Tv
        }

        val platform: SwiftlyMenuSize @Composable get() = of(SwiftlyDevice.current)
    }
}

/** The size the menu rows draw in; `null` is the device's own. */
val LocalSwiftlyMenuSize = compositionLocalOf<SwiftlyMenuSize?> { null }
/** The height of one row: compact when the box is short (a phone in landscape), so more rows show. */
val LocalSwiftlyMenuRowHeight = compositionLocalOf { SwiftlyTokens.Size.menuRow }
/** The most the content of the current level may be tall (box padding already taken off). Menu.swift:54. */
val LocalSwiftlyMenuMaxHeight = compositionLocalOf { 400f }
/** Room the lists leave under their last row inside the box (the player's sheet runs its lists on to the screen's edge). */
val LocalSwiftlyMenuBottomInset = compositionLocalOf { 0f }
/** How far a strip may reach over the box's sides (the player's sheet: its side margin), so a sideways list runs edge to edge. */
val LocalSwiftlyMenuBleed = compositionLocalOf { 0f }
/** The player's full-screen menu draws a pushed level's back arrow and title in its own header: the level leaves its back row out. */
val LocalSwiftlyMenuBackInHeader = compositionLocalOf { false }
/** Set (the player's full-screen sheet): a plain level is at most this wide, left-aligned; `null` (the framed box) fills the box. */
val LocalSwiftlyMenuLevelWidth = compositionLocalOf<Float?> { null }
/** The height of one segment (a capsule row): 32 in the player's sheet. */
val LocalSwiftlyMenuSegmentHeight = compositionLocalOf { SwiftlyMenuMetric.capsuleHeight }
/** Which level of the box a row belongs to ("" is the root); the live level registers its keys. */
val LocalSwiftlyMenuLevelID = compositionLocalOf { "" }
/** Rows (by id) whose words and glyph stand in the accent: what is on or chosen in a menu that says so by colour. */
val LocalSwiftlyMenuLit = compositionLocalOf<Set<String>> { emptySet() }
/** A glyph in front of rows that lead to a level (by id): they have none of their own. */
val LocalSwiftlyMenuSymbols = compositionLocalOf<Map<String, String>> { emptyMap() }
val LocalSwiftlyMenuNavigator = compositionLocalOf<SwiftlyMenuNavigator?> { null }
/** A pick list grows out of its button as a box (the big player). Everywhere else it rises from below as the family's sheet. */
val LocalSwiftlyMenuFloats = compositionLocalOf { false }

// MARK: Look

/**
 * What follows the app: the accent, the typeface, the icons and the one view only the app can draw. Everything else is a token.
 * `putFocus` of the Swift look is TV focus plumbing and has no Android twin (Compose focus restores through the focus requester).
 */
data class SwiftlyMenuLook(
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val typeface: SwiftlyTypeface? = null,
    /** An icon by name at a size in points (`null`: the font's). */
    val icon: (String, Float?) -> SwiftlyGlyphSlot = { _, _ -> { } },
    /** "noch 14 Min." for a sleep deadline (the app owns the clock). */
    val sleepRemaining: (Long) -> (@Composable () -> Unit) = { { } },
    /** The words of the TV's switch row and of the device row while it connects. */
    val on: String = "An",
    val off: String = "Aus",
    val connecting: String = "Verbinde …",
    val backLabel: String = "Zurück",
    val searchLabel: String = "Untertitel suchen …",
)

val LocalSwiftlyMenuLook = compositionLocalOf { SwiftlyMenuLook() }

// MARK: Metrics

/** Every number of the menu, by size. Tokens where the design has one; the rest named here, once. */
object SwiftlyMenuMetric {
    val row: Float get() = SwiftlyTokens.Size.menuRow
    val width: Float get() = SwiftlyTokens.Size.menuWidth
    /** The width of the box by size. */
    fun width(size: SwiftlyMenuSize): Float = if (size == SwiftlyMenuSize.Tv) TV.width else SwiftlyTokens.Size.menuWidth
    val radius: Float get() = SwiftlyCorner.menu
    /**
     * Concentric with the box: the box's corner less the inset the rows sit in, so a pressed row follows the box's curve
     * (a press that is less rounded than the element around it looked wrong).
     */
    val rowRadius: Float get() = SwiftlyCorner.menu - boxPad
    val pad: Float get() = SwiftlyTokens.Spacing.md
    /** Free space from the screen edge. */
    val margin: Float get() = SwiftlyTokens.Spacing.md
    /** The episode box is wider (a still beside each title). */
    const val folgenWidth = 372f
    const val folgenHeight = 309f
    const val compactRow = 36f
    /** A box shorter than this uses compact rows; a safe height shorter than [shortScreen] lets the box use all of it. */
    const val compactBelow = 250f
    const val shortScreen = 480f
    val boxPad: Float get() = if (SwiftlyCorner.tv) 6f else 8f
    /** The two step buttons at the foot of a level. */
    val stepRadius: Float get() = if (SwiftlyCorner.tv) rowRadius + 2 else rowRadius
    /** Gap between the button and the box. */
    const val gap = 6f
    /** A level slides this far when it comes or goes. */
    const val slide = 12f
    /** The share of the safe height a box may take. */
    const val heightShare = 0.72f
    const val capsuleHeight = 34f
    const val footerHeight = 40f
    const val enterOffset = 6f

    /** The TV panel: ten feet, a remote. */
    object TV {
        const val width = 600f
        const val wide = 640f
        const val row = 72f
        const val pad = 24f
        const val boxPad = 12f
        const val radius = 28f
        const val rowRadius = 16f
        const val label = 30f
        const val detail = 24f
        const val glyph = 28f
        const val pill = 64f
        const val top = 60f
        const val side = 80f
        internal const val listMax = 760f
        internal const val listMaxWithBottom = 560f
        const val section = 56f
        internal const val checkSlot = 36f
        internal const val focusRow = 1.03f
        internal const val focusPill = 1.06f
        internal const val enter = 0.96f
        internal const val raisedBlur = 28f
        internal const val raisedDrop = 12f
        internal const val liftBlur = 6f
        // Type of the panel (the phone's, ten feet away): the label, the detail beside it, the big readout.
        val labelToken = TypeToken(size = 30f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 36f)
        val valueToken = TypeToken(size = 30f, weight = TypeWeight.Regular, tracking = 0f, lineHeight = 36f)
        val detailToken = TypeToken(size = 24f, weight = TypeWeight.Regular, tracking = 0f, lineHeight = 30f)
        val detailStrongToken = TypeToken(size = 24f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 30f)
        val glyphToken = TypeToken(size = 28f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 32f)
        val readoutToken = TypeToken(size = 56f, weight = TypeWeight.Bold, tracking = 0f, lineHeight = 64f)
    }
}

/** Dark ink on a light fill (the focused TV row, a chosen capsule). */
internal val onLightInk: Color get() = SwiftlyTokens.Colors.surfaceBase.color

// MARK: Data

class SwiftlyMenuCapsule(val id: String, val label: String) {
    override fun equals(other: Any?): Boolean = other is SwiftlyMenuCapsule && other.id == id && other.label == label
    override fun hashCode(): Int = id.hashCode() * 31 + label.hashCode()
}

sealed interface SwiftlyMenuRowSpec {
    val id: String

    class Value(override val id: String, val label: String, val value: String?, val enabled: Boolean = true, val loading: Boolean = false) : SwiftlyMenuRowSpec
    class Check(
        override val id: String, val label: String, val detail: String? = null, val selected: Boolean,
        val loading: Boolean = false, val enabled: Boolean = true,
    ) : SwiftlyMenuRowSpec
    class Toggle(override val id: String, val label: String, val isOn: Boolean) : SwiftlyMenuRowSpec
    class Capsules(
        override val id: String, val caption: String, val items: List<SwiftlyMenuCapsule>, val selected: String?, val compact: Boolean = false,
    ) : SwiftlyMenuRowSpec
    class Device(
        override val id: String, val name: String, val kind: String, val loading: Boolean = false, val enabled: Boolean = true,
        val symbol: String = "tv",
    ) : SwiftlyMenuRowSpec
    class Person(val name: String, val status: String) : SwiftlyMenuRowSpec { override val id: String get() = "person:$name" }
    class Action(override val id: String, val label: String, val symbol: String? = null, val destructive: Boolean = false) : SwiftlyMenuRowSpec
    class Section(val text: String) : SwiftlyMenuRowSpec { override val id: String get() = "section:$text" }
    class Hint(val text: String) : SwiftlyMenuRowSpec { override val id: String get() = "hint:$text" }
    /** "noch 14 Min." from the core's sleep deadline; display-only. */
    class SleepRemaining(val deadlineMs: Long) : SwiftlyMenuRowSpec { override val id: String get() = "sleepRemaining" }
    data object Divider : SwiftlyMenuRowSpec { override val id: String get() = "divider" }
}

class SwiftlyMenuSegmentsSpec(val items: List<SwiftlyMenuCapsule>, val selected: String, val search: Boolean = false)

/** "Earlier / later": the readout and two buttons. The step sizes come from the core. */
class SwiftlyMenuStepSpec(
    val value: String, val caption: String, val earlierLabel: String, val laterLabel: String, val earlierMs: Int, val laterMs: Int,
    val resetLabel: String, val canReset: Boolean, val earlierEnabled: Boolean = true, val laterEnabled: Boolean = true,
)

class SwiftlyMenuFooterButton(val id: String, val label: String, val symbol: String, val quiet: Boolean = false)

/**
 * One column of the player sheet's level (Ton | Untertitel): a small caption over a list that scrolls on its own, and rows that
 * stay put under the list (Zeit anpassen, Aussehen), so the list has a visible start and end.
 */
class SwiftlySheetColumn(val id: String, val title: String, val rows: List<SwiftlyMenuRowSpec>, val fixedRows: List<SwiftlyMenuRowSpec> = emptyList())

/** One group of the sheet's settings level: a caption over one segment (every single choice is a segment) and an optional hint. */
class SwiftlySheetGroup(val id: String, val title: String, val items: List<SwiftlyMenuCapsule>, val selected: String?, val hint: String? = null)

/**
 * How the player sheet lays a level out: all columns side by side, or the segment groups in two columns with proper buttons
 * (glass pills, e.g. Gemeinsam schauen) and rows beneath.
 */
sealed interface SwiftlySheetLayout {
    class Columns(val columns: List<SwiftlySheetColumn>) : SwiftlySheetLayout
    class Groups(val groups: List<SwiftlySheetGroup>, val rows: List<SwiftlyMenuRowSpec>, val buttons: List<SwiftlyMenuFooterButton>) : SwiftlySheetLayout
}

class SwiftlyMenuLevelSpec(
    val id: String,
    /** Set: the level opens with a back row of this title. */
    val backTitle: String? = null,
    val segments: SwiftlyMenuSegmentsSpec? = null,
    /** Rows that scroll (when they do not fit). */
    val rows: List<SwiftlyMenuRowSpec> = emptyList(),
    val step: SwiftlyMenuStepSpec? = null,
    /** Rows that stay put below the list. */
    val fixedRows: List<SwiftlyMenuRowSpec> = emptyList(),
    val footer: List<SwiftlyMenuFooterButton> = emptyList(),
    /** Set: the player sheet draws the level in this layout instead of one list. */
    val layout: SwiftlySheetLayout? = null,
    /** The row the level opens on: in the middle of the list, and the arrow keys begin there. */
    val startsAt: String? = null,
)

sealed interface SwiftlyMenuAction {
    data object Back : SwiftlyMenuAction
    class Select(val id: String) : SwiftlyMenuAction
    class Toggle(val id: String, val isOn: Boolean) : SwiftlyMenuAction
    class Capsule(val id: String, val item: String) : SwiftlyMenuAction
    class Segment(val id: String) : SwiftlyMenuAction
    data object Search : SwiftlyMenuAction
    class Step(val ms: Int) : SwiftlyMenuAction
    data object Reset : SwiftlyMenuAction
    class Footer(val id: String) : SwiftlyMenuAction
}

// MARK: Entries of the hosted modes (context, pop-up, action list)

/** One thing in a hosted menu: an [SwiftlyMenuEntry] or the line between groups. */
sealed interface SwiftlyMenuItem

/** One entry of a hosted menu: a label with an icon and an optional destructive role. The Swift entry is a `Button`; this is its data. */
class SwiftlyMenuEntry(
    val title: String,
    val symbol: String? = null,
    val destructive: Boolean = false,
    val enabled: Boolean = true,
    /** Entries behind this one (iOS: a menu inside the menu): a tap shows them in the same box, under this entry as their head. */
    val children: List<SwiftlyMenuEntry> = emptyList(),
    val action: () -> Unit = {},
) : SwiftlyMenuItem

/** The line between two groups of entries. */
data object SwiftlyMenuLine : SwiftlyMenuItem

/** A quiet line of text at the top of a hosted box or between groups (the system menu's title); it takes no touch. */
class SwiftlyMenuHeader(val text: String) : SwiftlyMenuItem

// MARK: Navigation between levels

/** Which level shows. The root has no id; a pushed level is a string the host knows. */
@Stable
class SwiftlyMenuNavigator {
    private val stack = mutableStateListOf<String>()
    val path: List<String> get() = stack
    /** A popped level stays mounted until its slide is over (the box clears it with [clearLeaving]). */
    var leaving by mutableStateOf<String?>(null)
        private set

    val current: String? get() = stack.lastOrNull()

    // Keyboard and pointer (desktop, tablet with a keyboard): the row the cursor is on, among the rows the live level registered.
    /** The id of the highlighted row; the pointer sets it too, so hover and arrow keys share one highlight. */
    var cursor by mutableStateOf<String?>(null)
    /** Where the arrow keys begin while no row is lit. */
    internal var keyStart: String? = null
    private var keys: List<String> = emptyList()
    private var drill: Set<String> = emptySet()
    private var activate: (String) -> Unit = { }
    private var goBack: (() -> Unit)? = null

    /** The live level says which rows can be reached by key and what activating one does. */
    fun register(keys: List<String>, drill: Set<String>, back: (() -> Unit)?, activate: (String) -> Unit) {
        val c = cursor
        if (this.keys != keys && c != null && c !in keys) cursor = null
        this.keys = keys; this.drill = drill; this.goBack = back; this.activate = activate
    }

    enum class Key { Up, Down, Left, Right, Enter }

    /** One key press. Returns false when the menu has nothing to do with it. */
    fun press(key: Key): Boolean {
        when (key) {
            Key.Down, Key.Up -> {
                if (keys.isEmpty()) return false
                val at = cursor?.let { keys.indexOf(it) }?.takeIf { it >= 0 }
                val start = keyStart
                if (at == null && start != null && start in keys) { cursor = start; return true }
                val next = if (key == Key.Down) (at?.let { min(it + 1, keys.size - 1) } ?: 0) else (at?.let { max(it - 1, 0) } ?: (keys.size - 1))
                cursor = keys[next]
            }
            Key.Enter -> { val c = cursor ?: return false; activate(c) }
            Key.Right -> { val c = cursor ?: return false; if (c !in drill) return false; activate(c) }
            Key.Left -> { val back = goBack ?: return false; back() }
        }
        return true
    }

    fun push(id: String) {
        if (stack.lastOrNull() == id) return
        leaving = null
        cursor = null
        stack.add(id)
    }

    fun pop() {
        val gone = stack.lastOrNull() ?: return
        cursor = null
        leaving = gone
        stack.removeAt(stack.size - 1)
    }

    fun reset() { stack.clear(); leaving = null; cursor = null }

    internal fun clearLeaving(id: String) { if (leaving == id) leaving = null }
}

/** Arrow keys, enter and back for a box: the desktop's keyboard drives the same cursor the pointer does. */
fun Modifier.swiftlyMenuKeys(navigator: SwiftlyMenuNavigator): Modifier = onPreviewKeyEvent { e ->
    if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
    when (e.key) {
        Key.DirectionDown -> navigator.press(SwiftlyMenuNavigator.Key.Down)
        Key.DirectionUp -> navigator.press(SwiftlyMenuNavigator.Key.Up)
        Key.DirectionLeft -> navigator.press(SwiftlyMenuNavigator.Key.Left)
        Key.DirectionRight -> navigator.press(SwiftlyMenuNavigator.Key.Right)
        Key.Enter, Key.NumPadEnter -> navigator.press(SwiftlyMenuNavigator.Key.Enter)
        else -> false
    }
}

/** The menu's motions, all from the package's springs; Reduce Motion turns each into a short fade. */
object SwiftlyMenuMotion {
    /** The box appears and a level changes height. */
    @Composable fun <T> open(): FiniteAnimationSpec<T> = motion(SwiftlyMotion.Role.Menu)
    /** The box closes back into the button: faster than it opened. */
    @Composable fun <T> close(): FiniteAnimationSpec<T> = motion(SwiftlyMotion.Role.Quick)
    /** One menu turns into the next (from the other button): the box moves and resizes, the content cross-fades. */
    @Composable fun <T> switch(): FiniteAnimationSpec<T> = open()
    /** A level slides. */
    @Composable fun <T> level(): FiniteAnimationSpec<T> = motion(SwiftlyMotion.Role.Leap)
    /** Focus on TV and checks in rows. */
    @Composable fun <T> select(): FiniteAnimationSpec<T> = motion(SwiftlyMotion.Role.Select)
}

// MARK: Sizing of the anchored box

object SwiftlyMenuSizing {
    /**
     * One rule for every device size. Free height = safe-area height below the button; the box takes at most 72 % of the safe
     * height and never less than three rows plus what is fixed.
     */
    fun maxBoxHeight(safeHeight: Float, anchorBottom: Float, safeTop: Float): Float {
        val below = safeHeight - (anchorBottom - safeTop) - SwiftlyMenuMetric.gap - SwiftlyMenuMetric.margin
        // A short screen (a phone in landscape) gives the box all the room below the button.
        val cap = if (safeHeight < SwiftlyMenuMetric.shortScreen) below else min(below, safeHeight * SwiftlyMenuMetric.heightShare)
        return max(SwiftlyMenuMetric.row * 3 + 2 * SwiftlyMenuMetric.boxPad, cap)
    }

    /** Compact rows when the box is short. */
    fun rowHeight(maxHeight: Float): Float = if (maxHeight < SwiftlyMenuMetric.compactBelow) SwiftlyMenuMetric.compactRow else SwiftlyMenuMetric.row

    fun boxWidth(safeWidth: Float, preferred: Float): Float = min(preferred, safeWidth - 2 * SwiftlyMenuMetric.margin)
}

/** The safe area (bars and cutout) in dp. */
internal class SwiftlySafeInsets(val left: Float, val top: Float, val right: Float, val bottom: Float)

@Composable
internal fun rememberSafeInsets(): SwiftlySafeInsets {
    val density = LocalDensity.current
    val dir = LocalLayoutDirection.current
    val insets = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    return with(density) {
        SwiftlySafeInsets(
            insets.getLeft(density, dir).toDp().value, insets.getTop(density).toDp().value,
            insets.getRight(density, dir).toDp().value, insets.getBottom(density).toDp().value,
        )
    }
}

// MARK: The level layout (fixed top, scrolling list, fixed bottom)

private enum class MenuSlot { Top, List, Bottom }

/**
 * One level: `top` and `bottom` stay put, `list` scrolls when it does not fit. Top and bottom keep their natural height; the
 * list gets what is left up to the level's max height, else its own height.
 */
@Composable
fun SwiftlyMenuLevel(
    modifier: Modifier = Modifier,
    scroll: ScrollState = rememberScrollState(),
    top: @Composable () -> Unit = {},
    bottom: @Composable () -> Unit = {},
    list: @Composable () -> Unit,
) {
    val maxHeight = LocalSwiftlyMenuMaxHeight.current
    val bottomInset = LocalSwiftlyMenuBottomInset.current
    Layout(
        content = {
            Column(Modifier.layoutId(MenuSlot.Top)) { top() }
            Column(Modifier.layoutId(MenuSlot.List).verticalScroll(scroll)) {
                list()
                if (bottomInset > 0f) Box(Modifier.height(bottomInset.dp))
            }
            Column(Modifier.layoutId(MenuSlot.Bottom)) { bottom() }
        },
        modifier = modifier,
    ) { measurables, constraints ->
        val width = constraints.maxWidth
        val loose = constraints.copy(minWidth = width, maxWidth = width, minHeight = 0, maxHeight = androidx.compose.ui.unit.Constraints.Infinity)
        val topP = measurables.first { it.layoutId == MenuSlot.Top }.measure(loose)
        val botP = measurables.first { it.layoutId == MenuSlot.Bottom }.measure(loose)
        val room = max(0, maxHeight.dp.roundToPx() - topP.height - botP.height)
        val listP = measurables.first { it.layoutId == MenuSlot.List }.measure(loose.copy(maxHeight = room))
        layout(width, topP.height + listP.height + botP.height) {
            topP.placeRelative(0, 0)
            listP.placeRelative(0, topP.height)
            botP.placeRelative(0, topP.height + listP.height)
        }
    }
}

// MARK: The box

/** The box's own inset and glass; the player's sheet brings its own. */
private fun Modifier.menuFrame(framed: Boolean): Modifier =
    if (framed) {
        // The app's one glass (menus get the same dark blur as the player's buttons).
        this.swiftlyGlass(SwiftlyGlass.Level.Menue, smoothRoundedShape(SwiftlyMenuMetric.radius.dp)).padding(SwiftlyMenuMetric.boxPad.dp)
    } else this

/**
 * The box: a glass surface with the levels inside. [root] is the first level; [pushed] makes a pushed one by its id.
 *
 * - [contentKey]: a new key swaps the root content with a fade (another menu from another button).
 * - [framed]: `false` inside the player's sheet: no glass and no inset of its own (the sheet has both), a fixed row height of 44.
 */
@Composable
fun SwiftlyMenuBox(
    navigator: SwiftlyMenuNavigator,
    width: Float,
    maxHeight: Float,
    modifier: Modifier = Modifier,
    contentKey: String = "",
    framed: Boolean = true,
    root: @Composable () -> Unit,
    pushed: @Composable (String) -> Unit,
) {
    val look = LocalSwiftlyMenuLook.current
    val bleed = LocalSwiftlyMenuBleed.current
    val reduce = LocalReduceMotion.current
    val density = LocalDensity.current
    val pad = if (framed) SwiftlyMenuMetric.boxPad else 0f
    val inner = width - 2 * pad
    val shown = listOf("") + navigator.path + listOfNotNull(navigator.leaving)
    val depth = navigator.path.size
    val heights = remember { mutableStateMapOf<String, Int>() }
    val currentHeight = heights[navigator.current ?: ""]
    // The box takes its first measured height at once and only animates a change after that (a pushed level). Animated from 0,
    // the box's clip uncovered its rows from the top down while the menu faded in, instead of the whole menu fading in.
    val boxHeight = remember { Animatable(0f) }
    var heightSettled by remember { mutableStateOf(false) }
    val heightSpec: FiniteAnimationSpec<Float> = SwiftlyMenuMotion.open()
    LaunchedEffect(currentHeight) {
        val h = currentHeight?.toFloat() ?: return@LaunchedEffect
        if (heightSettled) boxHeight.animateTo(h, heightSpec) else { boxHeight.snapTo(h); heightSettled = true }
    }
    val animatedHeight = with(density) { (if (heightSettled) boxHeight.value else (currentHeight ?: 0).toFloat()).toDp() }
    val leaving = navigator.leaving
    LaunchedEffect(leaving) {
        if (leaving == null) return@LaunchedEffect
        delay(300)
        navigator.clearLeaving(leaving)
    }
    val levelSpec = if (framed) SwiftlyMenuSizing.rowHeight(maxHeight) else SwiftlyTokens.Size.menuRow
    val typeface = look.typeface ?: SwiftlyTypeface.onest
    CompositionLocalProvider(
        LocalSwiftlyMenuNavigator provides navigator,
        LocalSwiftlyMenuMaxHeight provides max(0f, maxHeight - 2 * pad),
        LocalSwiftlyMenuRowHeight provides levelSpec,
        LocalSwiftlyMenuSegmentHeight provides (if (framed) SwiftlyMenuMetric.capsuleHeight else SwiftlyPending.playerSegmentHeight),
        LocalSwiftlyMenuLevelWidth provides (if (framed) null else SwiftlyPending.playerMenuColumnWidth),
        LocalSwiftlyTypeface provides typeface,
        LocalContentColor provides SwiftlyTokens.Colors.textOnGlass.color,
    ) {
        Box(
            modifier
                .menuFrame(framed)
                .width(inner.dp)
                .then(if (currentHeight != null) Modifier.height(animatedHeight) else Modifier)
                .drawWithContent {
                    // Clips the box to its bounds; with a bleed the sides reach further (top and bottom stay), so a strip can run to the edge.
                    val b = bleed.dp.toPx()
                    clipRect(left = -b, right = size.width + b) { this@drawWithContent.drawContent() }
                }
                .semantics { },
        ) {
            for (id in shown) key(id) {
                val level = if (id.isEmpty()) 0 else (navigator.path.indexOf(id).let { if (it >= 0) it + 1 else depth + 1 })
                val live = level == depth
                val targetX = if (live) 0f else if (level < depth) -SwiftlyMenuMetric.slide else SwiftlyMenuMetric.slide
                val x by animateDpAsState(if (reduce) Dp.Zero else targetX.dp, SwiftlyMenuMotion.level(), label = "menuLevelX")
                val a by animateAlphaAsState(if (live) 1f else 0f, SwiftlyMenuMotion.level<Float>(), reduce, "menuLevelAlpha")
                Box(
                    Modifier.width(inner.dp).wrapContentHeight(Alignment.Top, unbounded = true)
                        .onSizeChanged { heights[id] = it.height }
                        .offset { IntOffset(x.roundToPx(), 0) }
                        .alpha(a)
                        .then(if (live) Modifier else Modifier.blockTouches().semantics { hideFromAccessibility() }),
                ) {
                    CompositionLocalProvider(LocalSwiftlyMenuLevelID provides id) {
                        if (id.isEmpty()) {
                            // Reduce Motion: the sheet around it fades in as a whole, so the first content starts visible; a swap fades
                            // (at full duration scale, as the system's zero would cut it).
                            val firstKey = remember { contentKey }
                            val fade = remember(contentKey) { Animatable(if (reduce && contentKey == firstKey) 1f else 0f) }
                            val fadeSpec: FiniteAnimationSpec<Float> = SwiftlyMenuMotion.close()
                            LaunchedEffect(contentKey) { if (reduce) withContext(FullDuration) { fade.animateTo(1f, fadeSpec) } else fade.animateTo(1f, fadeSpec) }
                            Box(Modifier.alpha(fade.value)) { key(contentKey) { root() } }
                        } else {
                            pushed(id)
                        }
                    }
                }
            }
        }
    }
}

/** Eats every touch before the children see it (a level that is leaving or waiting). */
private fun Modifier.blockTouches(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
    }
}

// MARK: Anchoring to the button

/** Appear from the button: scale from the token's, opacity, a small rise; the anchor is the button's centre on the box's top edge. */
internal fun Modifier.menuAppear(progress: Float, anchor: TransformOrigin, reduceMotion: Boolean): Modifier =
    if (reduceMotion) this.graphicsLayer { alpha = progress.coerceIn(0f, 1f) }
    else this.graphicsLayer {
        val from = SwiftlyTokens.Motion.menu.scale ?: 1f
        val s = from + (1f - from) * progress
        scaleX = s; scaleY = s
        transformOrigin = anchor
        translationY = -SwiftlyMenuMetric.enterOffset.dp.toPx() * (1f - progress)
        alpha = progress.coerceIn(0f, 1f)
    }

/**
 * **Mode `Player`, sizes phone, pad, desktop.** Fills the screen it is laid over; draws the box under [anchor] (a frame in window
 * pixels, `boundsInWindow`) and closes on a tap beside it.
 *
 * Differs from iOS: a tap inside one of the [passThrough] frames (the other buttons of the bar) cannot fall through to the view
 * beneath in Compose; it closes this menu and calls [onPassThrough] with the frame's index, so the page opens that button's menu.
 */
@Composable
fun SwiftlyMenuPresenter(
    isOpen: Boolean,
    anchor: Rect,
    navigator: SwiftlyMenuNavigator,
    close: () -> Unit,
    modifier: Modifier = Modifier,
    passThrough: List<Rect> = emptyList(),
    onPassThrough: (Int) -> Unit = {},
    /** Changes when the box's content is swapped for another menu: the old and the new content cross-fade while the box moves. */
    contentKey: String = "",
    /** The box's width; it animates when one menu turns into another of another width. */
    preferredWidth: Float = SwiftlyMenuMetric.width,
    root: @Composable () -> Unit,
    pushed: @Composable (String) -> Unit,
) {
    val density = LocalDensity.current
    val reduce = LocalReduceMotion.current
    // The box appears one frame AFTER it is mounted, so opening animates like closing does.
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(isOpen) { shown = isOpen }
    val progress by animateAlphaAsState(
        if (shown) 1f else 0f, if (shown) SwiftlyMenuMotion.open() else SwiftlyMenuMotion.close(), reduce, label = "menuPresenter",
    )
    var origin by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    val safe = rememberSafeInsets()
    Box(
        modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() },
    ) {
        if (!isOpen && progress < 0.01f) return@Box
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
            val w = maxWidth.value
            val h = maxHeight.value
            val local = with(density) {
                Rect(
                    (anchor.left - origin.x).toDp().value, (anchor.top - origin.y).toDp().value,
                    (anchor.right - origin.x).toDp().value, (anchor.bottom - origin.y).toDp().value,
                )
            }
            val boxW = SwiftlyMenuSizing.boxWidth(w - safe.left - safe.right, preferredWidth)
            val maxH = SwiftlyMenuSizing.maxBoxHeight(h - safe.top - safe.bottom, local.bottom, safe.top)
            // Right edge on the button's right edge, kept inside the safe area.
            val left = min(max(local.right - boxW, safe.left + SwiftlyMenuMetric.margin), w - safe.right - SwiftlyMenuMetric.margin - boxW)
            val unit = TransformOrigin(((local.center.x - left) / boxW).coerceIn(0f, 1f), 0f)
            val leftA by animateDpAsState(left.dp, SwiftlyMenuMotion.open(), label = "menuLeft")
            val topA by animateDpAsState((local.bottom + SwiftlyMenuMetric.gap).dp, SwiftlyMenuMotion.open(), label = "menuTop")
            val widthA by animateDpAsState(boxW.dp, SwiftlyMenuMotion.open(), label = "menuWidth")
            // Closes on a tap beside the box; a tap on a pass-through frame also tells the page which one.
            if (isOpen) {
                Box(
                    Modifier.fillMaxSize().semantics { hideFromAccessibility() }.pointerInput(passThrough, origin) {
                        detectTapGestures { p ->
                            val hit = passThrough.indexOfFirst { it.contains(androidx.compose.ui.geometry.Offset(p.x + origin.x, p.y + origin.y)) }
                            close()
                            if (hit >= 0) onPassThrough(hit)
                        }
                    },
                )
            }
            SwiftlyMenuBox(
                navigator, widthA.value, maxH,
                Modifier.offset(leftA, topA).menuAppear(progress, unit, reduce),
                contentKey = contentKey, root = root, pushed = pushed,
            )
        }
    }
}

// MARK: The hosted modes a page calls

/**
 * **Mode `Context`**: the family's own box on a tile (long press), with the tile's picture or a given preview. A page that owns the
 * tap too gives it as [onClick] (see PressMenu.kt for why).
 */
@Composable
fun Modifier.swiftlyContextMenu(
    shape: SwiftlyPressMenuShape = SwiftlyPressMenuShape.Tile,
    preview: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
    entries: () -> List<SwiftlyMenuItem>,
): Modifier = swiftlyPressMenu(remember(shape, preview) { SwiftlyPressMenu(shape, preview, entries) }, onClick)

/**
 * **Mode `Popup`**: a short pick list that opens from its label; the label is the caller's. [primaryAction]: a plain tap runs it, a
 * long press opens the list (the Play button with several versions). The list grows out of the label as a box when
 * [LocalSwiftlyMenuFloats] is set (the big player); everywhere else it rises from below as the
 * family's sheet, without a heading.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun SwiftlyPopupMenu(
    entries: () -> List<SwiftlyMenuItem>,
    modifier: Modifier = Modifier,
    primaryAction: (() -> Unit)? = null,
    label: @Composable () -> Unit,
) {
    val host = LocalSwiftlyMenuHost.current
    val floats = LocalSwiftlyMenuFloats.current
    val haze = LocalSwiftlyHaze.current
    val look = LocalSwiftlyMenuLook.current
    val sheetLook = LocalSwiftlySheetLook.current
    val haptics = LocalSwiftlyHaptics.current
    val actionsLabel = LocalSwiftlyPartLabels.current.actions
    var coords by remember { mutableStateOf<androidx.compose.ui.layout.LayoutCoordinates?>(null) }
    val present = {
        val c = coords
        if (host != null && c != null && c.isAttached) {
            haptics.tap(de.paulherter.swiftly.design.SwiftlyHaptics.Weight.Light)
            if (floats) host.showPopup(c.boundsInWindow(), entries(), haze, look, sheetLook)
            else host.showActionList("", null, entries(), look, sheetLook)
        }
    }
    Box(
        modifier.onGloballyPositioned { coords = it }
            .semantics { customActions = listOf(CustomAccessibilityAction(actionsLabel) { present(); true }) }
            .then(
                if (primaryAction != null) Modifier.combinedClickable(role = Role.Button, onClick = primaryAction, onLongClick = present)
                else Modifier.clickable(role = Role.Button, onClick = present),
            ),
    ) { label() }
}

/**
 * **Mode `ActionList`**: the family's sheet with a list of actions (a choice, or "sure?"), cancel included. Set [isPresented] to
 * open it; [onDismiss] is called when it has closed (by an action, cancel or back).
 */
@Composable
fun SwiftlyActionListMenu(
    isPresented: Boolean,
    onDismiss: () -> Unit,
    title: String,
    entries: List<SwiftlyMenuItem>,
    message: String? = null,
) {
    val host = LocalSwiftlyMenuHost.current
    val look = LocalSwiftlyMenuLook.current
    val sheetLook = LocalSwiftlySheetLook.current
    val dismiss by rememberUpdatedState(onDismiss)
    LaunchedEffect(isPresented) {
        if (isPresented) host?.showActionList(title, message, entries, look, sheetLook) { dismiss() }
    }
}
