// Twin of Parts/TabBar.swift: one tab bar family. The phone's bottom strip, the pad's rail, the Duo's icon rail and the desktop's
// sidebar list are modes of the same bar; a deep page that hides the bar is the mode `Hidden`.
// Differs from iOS: the strip's "home indicator" area is the navigation-bar inset (gesture or buttons) added under the 49 pt strip;
// the iOS large content viewer has no Android twin (TalkBack reads the tab); the selection glide of the list is one rounded rect
// that springs from row to row (matchedGeometryEffect has no twin); the touch shield is a tap-swallowing box; glyphs come in as slots.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.animateRectAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.isSpecified
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.motion

/**
 * **The bottom strip's tabs during an entrance** (the app's cold start): how far below their place (points) and how visible. Only
 * the tabs: fading the whole bar faded its blur and tone too, and the page showed through brighter for a moment.
 */
data class SwiftlyTabItemsEntry(val rise: Float, val opacity: Float) {
    companion object { val Shown = SwiftlyTabItemsEntry(0f, 1f) }
}

val LocalSwiftlyTabItemsEntry = compositionLocalOf { SwiftlyTabItemsEntry.Shown }

/** Which bar this is. */
enum class SwiftlyTabBarMode {
    /** Phone: the strip along the bottom edge, icon over label, on the edge veil (blur and tone, no line). */
    Bottom,
    /** Pad: the column on the leading edge, the same tabs 64 pt high, an opaque ground with a hairline on its trailing edge. */
    Rail,
    /** Duo: a narrow column of glyphs on the trailing edge; the names stay for TalkBack. */
    RailIcons,
    /**
     * Phone: the strip has stepped aside for the on-screen keyboard. Nothing is drawn, but the strip's band still owns its
     * touches, so a tap where a tab was reaches nothing underneath. `Hidden` is for a bar that has no place at all.
     */
    Aside,
    /** Desktop: the sidebar list, glyph and name in a row with the shortcut at the end, groups with a small heading. */
    List,
    /** Pad (element-18): the sidebar on the leading edge, `Size.sidebar` wide, the chosen row on the selected surface. */
    Sidebar,
    /** A deep page (or a page held sideways): the bar is not there. */
    Hidden,
}

/** The colours that follow the app's look. The defaults are the design tokens; the app passes its own (the accent above all). */
data class SwiftlyTabLook(
    /** The selected tab (the one place where the accent carries selection, as in Apple's own bars). */
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    /** A tab at rest. */
    val idle: Color = SwiftlyTokens.Colors.textTertiary.color,
    /** The ground the bar stands on and the tone of its edge veil; the badge's text sits in it. */
    val ground: Color = SwiftlyTokens.Colors.surfaceBase.color,
    /** The hairline of the rail's inner edge. */
    val line: Color = SwiftlyTokens.Colors.borderHairline.color,
    /** List mode: a row at rest, a row under the pointer, the surface under the pointer or a press, the list's ground, the heading and the shortcut. */
    val listIdle: Color = SwiftlyTokens.Colors.textSecondary.color,
    val listHover: Color = SwiftlyTokens.Colors.textPrimary.color,
    val hoverFill: Color = SwiftlyTokens.Colors.surfaceHover.color,
    val listGround: Color = SwiftlyTokens.Colors.surfaceGroup.color,
    val quiet: Color = SwiftlyTokens.Colors.textTertiary.color,
    /** Sidebar mode: the ground of the column (surface.control) and the surface of the chosen row (surface.selected). */
    val sidebarGround: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val sidebarSelected: Color = SwiftlyTokens.Colors.surfaceSelected.color,
) {
    companion object { val tokens = SwiftlyTabLook() }
}

/** Values the bar needs that no design token names yet. */
object SwiftlyTabTheme {
    /** The home-indicator area inside `size.tab-bar` (83 = 49 strip + 34). On Android the live navigation-bar inset takes its place. */
    const val homeArea: Float = 34f
    /** The strip above the home indicator: what the four tabs share. */
    val stripHeight: Float = SwiftlyTokens.Size.tabBar - homeArea

    /** How far the bar's soft veil reaches up from the screen's bottom edge: its own height less the drop below the edge. */
    val veilReach: Float = SwiftlyTokens.Blur.barBottom.height - SwiftlyTokens.Size.blurBarBottomDrop

    /**
     * The room a page keeps under its last line, from the screen's bottom edge ([navigation]: the system's bar there). The veil is much
     * taller than the strip: with the strip and 12 alone the last row ended inside it, dark and out of reach. [above]: what else stands on
     * the strip (the mini player); the veil reaches past it, so the taller of the two counts. Twin of `SwiftlyTabTheme.scrollRoom`.
     */
    fun scrollRoom(navigation: Float, above: Float = 0f): Float =
        maxOf(stripHeight + navigation + SwiftlyTokens.Spacing.md + above, veilReach)
    /** Width of the pad rail and of the Duo's icon rail. */
    const val railWidth: Float = 88f
    const val railIconsWidth: Float = 96f
    /** Height of a tab in a rail. */
    const val railTab: Float = 64f
    /** The glyph's height in the bottom bar's tab, and its sizes (with labels, glyph only). */
    const val glyphHeight: Float = 26f
    const val glyphSize: Float = 24f
    const val glyphOnlySize: Float = 25f
    /** List mode: the glyph's size, the gap to the name, the row's sides, the gap between rows, the heading's insets. */
    const val listGlyph: Float = 18f
    const val listRowGap: Float = 2f
    const val listSide: Float = 10f
    const val listHeadingSide: Float = 20f
    const val listHeadingTop: Float = 22f
    const val listHeadingBottom: Float = 6f
    /** The surface of a hovered or pressed row (white at this share). */
    const val hoverFill: Float = 0.06f
    /** The surface under the selected row (accent at this share). */
    const val selectedFill: Float = 0.12f
    /** The running-downloads badge: offset outward from the glyph (on the glyph it would cover it). */
    const val badgeOffsetX: Float = 11f
    const val badgeOffsetY: Float = -7f
    /** Sidebar mode (design tokens `--nav-row`, `--nav-icon`, `--nav-font` of the pad context; the sides are space-3). */
    const val sidebarRow: Float = 44f
    const val sidebarGlyph: Float = 22f
    val sidebarSide: Float = SwiftlyTokens.Spacing.md
    val sidebarName = TypeToken(16f, TypeWeight.Medium, 0f, 20f)
    /** The badge's number (TabBar.swift `glyph(size: 10, weight: .semibold)`). */
    internal val badgeText = TypeToken(10f, TypeWeight.Semibold, 0f, 10f)
}

/** One tab. The glyph arrives already in the state it should show (the outline at rest, the filled twin when selected). */
class SwiftlyTabItem<ID>(
    val id: ID,
    val title: String,
    val glyph: SwiftlyGlyphSlot,
    /** The glyph of the icon rail, when it is not the same one. */
    val iconOnlyGlyph: SwiftlyGlyphSlot? = null,
    /** A number on the glyph (running downloads); `0` draws nothing. [badgeLabel] is what TalkBack says. */
    val badge: Int = 0,
    val badgeLabel: String? = null,
    /** List mode: the menu shortcut at the row's end ("Ctrl+2"). */
    val shortcut: String? = null,
    /** The test tag, so a test finds the tab without its translated name. */
    val identifier: String? = null,
)

/** A group of tabs, with an optional small heading (list mode). */
class SwiftlyTabSection<ID>(val id: Int = 0, val heading: String? = null, val items: List<SwiftlyTabItem<ID>>)

/**
 * What a second tap on the tab that is already open does: a tab with pages pushed goes back to its root; a tab already at its
 * root scrolls to the top. The bar reports the tap (it writes the same selection again); the app owns its stacks.
 */
enum class SwiftlyTabRetap {
    PopToRoot, ScrollToTop;

    companion object {
        /** [stackDepth]: how many pages lie on the tab's navigation stack (0 at the root). */
        fun action(stackDepth: Int): SwiftlyTabRetap = if (stackDepth > 0) PopToRoot else ScrollToTop
    }
}

/** The strip's height; pages keep this much room at the bottom (plus the navigation-bar inset). */
val SwiftlyTabBarStripHeight: Dp get() = SwiftlyTabTheme.stripHeight.dp

/**
 * The tab bar. For `Bottom` and `Aside` place it at the bottom of the screen (its box is the strip plus the navigation-bar inset);
 * the rails and lists fill the height of their column.
 *
 * @param selected the tab that carries the selection; `null` while a page outside the tabs (the profile) is open.
 * @param topInset rail and list: the room above the first tab.
 * @param width rail and list: the column's width; the mode's own when `null`.
 * @param rowHeight list: the row's height (the desktop token `size.sidebar-row-height`).
 * @param focusShown list: draw keyboard focus on a row (once keyboard navigation started).
 * @param footer rail and list: what stands at the foot of the column.
 */
@Composable
fun <ID> SwiftlyTabBar(
    mode: SwiftlyTabBarMode,
    sections: List<SwiftlyTabSection<ID>>,
    selected: ID?,
    modifier: Modifier = Modifier,
    look: SwiftlyTabLook = SwiftlyTabLook.tokens,
    typeface: SwiftlyTypeface? = null,
    topInset: Dp = Dp.Zero,
    width: Dp? = null,
    rowHeight: Dp = SwiftlyTokens.Size.tabRowHeight.dp,
    focusShown: Boolean = false,
    below: (@Composable () -> Unit)? = null,
    select: (ID) -> Unit,
    footer: @Composable () -> Unit = {},
) {
    if (mode == SwiftlyTabBarMode.Hidden) return
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    val body: @Composable () -> Unit = {
        SwiftlyFixedHeightType {
            val items = sections.flatMap { it.items }
            when (mode) {
                SwiftlyTabBarMode.Hidden -> Unit
                // The strip and the rail tabs have a fixed height: their titles stay put.
                SwiftlyTabBarMode.Bottom -> SwiftlyTextScales(false) { BottomBar(items, selected, look, modifier, select) }
                SwiftlyTabBarMode.Aside -> AsideShield(modifier)
                SwiftlyTabBarMode.Rail, SwiftlyTabBarMode.RailIcons ->
                    SwiftlyTextScales(false) { Rail(mode, items, selected, look, topInset, width, modifier, select, footer) }
                SwiftlyTabBarMode.List, SwiftlyTabBarMode.Sidebar ->
                    ListBar(mode, sections, selected, look, topInset, width, rowHeight, focusShown, below, modifier, select, footer)
            }
        }
    }
    if (typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides typeface, content = body) else body()
}

/** A single group, no heading: the phone's four or five tabs. */
@JvmName("SwiftlyTabBarOfItems")
@Composable
fun <ID> SwiftlyTabBar(
    mode: SwiftlyTabBarMode,
    items: List<SwiftlyTabItem<ID>>,
    selected: ID?,
    modifier: Modifier = Modifier,
    look: SwiftlyTabLook = SwiftlyTabLook.tokens,
    typeface: SwiftlyTypeface? = null,
    select: (ID) -> Unit,
) = SwiftlyTabBar(mode, listOf(SwiftlyTabSection(items = items)), selected, modifier, look, typeface, select = select)

// MARK: Bottom

@Composable
private fun navigationInset(): Dp = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()

@Composable
private fun <ID> BottomBar(items: List<SwiftlyTabItem<ID>>, selected: ID?, look: SwiftlyTabLook, modifier: Modifier, select: (ID) -> Unit) {
    val entry = LocalSwiftlyTabItemsEntry.current
    Box(modifier.fillMaxWidth().height(SwiftlyTabTheme.stripHeight.dp + navigationInset())) {
        // The ground must run to the bottom edge; the fade hangs out above the bar. The band is a solid surface for the finger
        // too: a tap beside the tabs or in the gesture area must not open the poster that shows blurred underneath.
        Box(Modifier.matchParentSize().wrapContentHeight(Alignment.Bottom, unbounded = true)) { SwiftlyBottomVeil(tone = look.ground) }
        Box(Modifier.matchParentSize().pointerInput(Unit) { detectTapGestures { } })
        // The cold start's entrance moves only the tabs: the ground stands from the first frame (`LocalSwiftlyTabItemsEntry`).
        Row(
            Modifier.fillMaxWidth()
                // Measured against the system bar of iOS 26 (393 pt phone): pitch 82.7 pt, the glyph starts 10 pt below the bar's top.
                .padding(horizontal = SwiftlyTokens.Spacing.tabBarSide.dp).padding(top = SwiftlyTokens.Spacing.tabBarTop.dp)
                .height(SwiftlyTabTheme.stripHeight.dp)
                .graphicsLayer { translationY = entry.rise * density; alpha = entry.opacity },
        ) {
            items.forEach { item -> TabButton(item, SwiftlyTabBarMode.Bottom, item.id == selected, look, Modifier.weight(1f)) { select(item.id) } }
        }
    }
}

/**
 * The band of the strip without the bar: same frame as the bottom bar, down to the bottom edge, and a shield that swallows every
 * touch (the bar leaves while the keyboard rises; a tap where a tab was must not reach the page).
 */
@Composable
private fun AsideShield(modifier: Modifier) {
    Box(
        modifier.fillMaxWidth().height(SwiftlyTabTheme.stripHeight.dp + navigationInset())
            .pointerInput(Unit) { detectTapGestures { } }.clearAndSetSemantics {},
    )
}

// MARK: Rail

@Composable
private fun <ID> Rail(
    mode: SwiftlyTabBarMode, items: List<SwiftlyTabItem<ID>>, selected: ID?, look: SwiftlyTabLook, topInset: Dp, width: Dp?,
    modifier: Modifier, select: (ID) -> Unit, footer: @Composable () -> Unit,
) {
    val onRight = mode == SwiftlyTabBarMode.RailIcons
    val columnWidth = width ?: (if (onRight) SwiftlyTabTheme.railIconsWidth else SwiftlyTabTheme.railWidth).dp
    Box(modifier.width(columnWidth).fillMaxHeight().background(look.ground)) {
        Column(Modifier.fillMaxHeight().width(columnWidth)) {
            Spacer(Modifier.height(topInset))
            items.forEach { item -> TabButton(item, mode, item.id == selected, look, Modifier.fillMaxWidth()) { select(item.id) } }
            Spacer(Modifier.weight(1f))
            footer()
        }
        Box(
            Modifier.align(if (onRight) Alignment.CenterStart else Alignment.CenterEnd).fillMaxHeight()
                .width(SwiftlyPartsTheme.tabHairline.dp).background(look.line),
        )
    }
}

// MARK: The tab in the bottom bar and the rails

@Composable
private fun <ID> TabButton(
    item: SwiftlyTabItem<ID>, mode: SwiftlyTabBarMode, active: Boolean, look: SwiftlyTabLook, modifier: Modifier, select: () -> Unit,
) {
    val iconOnly = mode == SwiftlyTabBarMode.RailIcons
    val size = (if (iconOnly) SwiftlyTabTheme.glyphOnlySize else SwiftlyTabTheme.glyphSize).dp
    // **The one exception: here the accent carries the selection.** "Selected means white and weight" applies to everything
    // except the tab bar: Apple's own apps colour the selected tab in the accent, and it is where a person first sees an app's colour.
    val tint = if (active) look.accent else look.idle
    val rail = mode == SwiftlyTabBarMode.Rail || iconOnly
    // Press 0.97 under the finger (token state.pressed-glyph), the same spring in and out. Tap area of at least 44 pt.
    Column(
        modifier
            .then(if (rail) Modifier.height(SwiftlyTabTheme.railTab.dp) else Modifier.heightIn(min = SwiftlyPartsTheme.minTarget.dp))
            .pressTap(PressKind.Glyph, label = item.title, role = Role.Tab, onClick = select)
            .semantics { this.selected = active }
            .then(item.identifier?.let { Modifier.testTag(it) } ?: Modifier),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        // No pop after a tab change: tabs switch tens of times a day and the press already answered the finger.
        Box(if (iconOnly) Modifier else Modifier.height(SwiftlyTabTheme.glyphHeight.dp), contentAlignment = Alignment.Center) {
            DrawGlyph(if (iconOnly) item.iconOnlyGlyph ?: item.glyph else item.glyph, size, tint)
            if (item.badge > 0) TabBadge(item.badge, item.badgeLabel, look, Modifier.align(Alignment.TopEnd))
        }
        if (!iconOnly) {
            Spacer(Modifier.height(SwiftlyTokens.Size.tabLabelGap.dp))
            // Same weight in every state, as in Apple's bar: no width jump on a tab change. A longer translated name shrinks a
            // little (to `tabTitleMinScale`) before it wraps into a second line that the fixed strip would clip.
            TabTitle(item.title, partText(SwiftlyTokens.TypeScale.labelTab).copy(color = tint))
        } else {
            Spacer(Modifier.height(SwiftlyTokens.Spacing.xs.dp))
        }
    }
}

/**
 * The tab's name at the token size, shrunk only when it is wider than the tab (SwiftUI `minimumScaleFactor`, TabBar.swift:449):
 * scale = room / width, never below `tabTitleMinScale`. Compose's `TextAutoSize.StepBased` here settled on the minimum for
 * every name, even "Start", so the labels stood about 16 % smaller than on iPhone (runde8 cell 1: "Serien" 25 dp against 30 pt).
 */
@Composable
private fun TabTitle(title: String, style: androidx.compose.ui.text.TextStyle) {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    androidx.compose.foundation.layout.BoxWithConstraints(contentAlignment = Alignment.Center) {
        val room = constraints.maxWidth
        val wide = remember(title, style) { measurer.measure(title, style, maxLines = 1, softWrap = false).size.width }
        val scale = SwiftlyTabTitleRules.scale(wide, room)
        val shown = if (scale >= 1f) style else style.copy(fontSize = style.fontSize * scale, letterSpacing = if (style.letterSpacing.isSpecified) style.letterSpacing * scale else style.letterSpacing)
        BasicText(title, style = shown, maxLines = 1, softWrap = false, overflow = TextOverflow.Clip)
    }
}

object SwiftlyTabTitleRules {
    /** How much a name [wide] px wide shrinks in a tab [room] px wide: 1 when it fits, else room / wide, floored at the minimum. */
    fun scale(wide: Int, room: Int): Float =
        if (wide <= room || room == androidx.compose.ui.unit.Constraints.Infinity || wide <= 0) 1f
        else kotlin.math.max(SwiftlyTokens.State.tabTitleMinScale, room.toFloat() / wide)
}

/** The running-downloads badge: on the accent, offset outward (on the glyph it would cover it). */
@Composable
private fun TabBadge(count: Int, label: String?, look: SwiftlyTabLook, modifier: Modifier) {
    // Capped so a huge count never widens the badge (and with it the tab).
    val shown = if (count > 999) "999+" else count.toString()
    BasicText(
        shown,
        modifier.offset(SwiftlyTabTheme.badgeOffsetX.dp, SwiftlyTabTheme.badgeOffsetY.dp)
            .background(look.accent, CircleShape)
            .padding(horizontal = SwiftlyTokens.Spacing.xs.dp, vertical = SwiftlyTokens.Size.tabBadgePadV.dp)
            .semantics { contentDescription = label ?: shown },
        style = partFont(SwiftlyTabTheme.badgeText).copy(color = look.ground, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"),
        maxLines = 1, softWrap = false,
    )
}

// MARK: List

@Composable
private fun <ID> ListBar(
    mode: SwiftlyTabBarMode, sections: List<SwiftlyTabSection<ID>>, selected: ID?, look: SwiftlyTabLook, topInset: Dp, width: Dp?,
    rowHeight: Dp, focusShown: Boolean, below: (@Composable () -> Unit)?, modifier: Modifier, select: (ID) -> Unit,
    footer: @Composable () -> Unit,
) {
    val sidebar = mode == SwiftlyTabBarMode.Sidebar
    val bounds = remember { mutableStateMapOf<ID, Rect>() }
    var origin by remember { mutableStateOf(Offset.Zero) }
    val columnWidth = if (sidebar) width ?: SwiftlyTokens.Size.sidebarIpad.dp else width
    Box(
        modifier.then(if (columnWidth != null) Modifier.width(columnWidth) else Modifier).fillMaxHeight()
            .background(if (sidebar) look.sidebarGround else look.listGround)
            .onGloballyPositioned { origin = it.positionInRoot() },
    ) {
        // The chosen row's fill moves to the new row (select token) instead of jumping; Reduce Motion: a short fade. The tablet's
        // sidebar does not glide: the choice just stands there, like the phone's tab bar.
        val target = selected?.let { bounds[it] }
        if (target != null) {
            val fill = if (sidebar) look.sidebarSelected else look.accent.copy(alpha = SwiftlyTabTheme.selectedFill)
            val gliding by animateRectAsState(target, motion(SwiftlyMotion.Role.Select), label = "tabSelection")
            val radius = SwiftlyCorner.sideRow
            Box(Modifier.matchParentSize().drawBehind {
                val r = (if (sidebar) target else gliding).translate(-origin)
                drawRoundRect(fill, r.topLeft, r.size, CornerRadius(radius.dp.toPx()))
            })
        }
        Column(Modifier.fillMaxHeight().then(if (columnWidth != null) Modifier.width(columnWidth) else Modifier.fillMaxWidth())) {
            Spacer(Modifier.height(topInset))
            sections.forEach { section ->
                section.heading?.let { SwiftlyTabHeading(it, look = look, modifier = Modifier
                    .padding(horizontal = SwiftlyTabTheme.listHeadingSide.dp)
                    .padding(top = SwiftlyTabTheme.listHeadingTop.dp, bottom = SwiftlyTabTheme.listHeadingBottom.dp)) }
                Column(
                    Modifier.padding(horizontal = (if (sidebar) SwiftlyTabTheme.sidebarSide else SwiftlyTabTheme.listSide).dp),
                    verticalArrangement = Arrangement.spacedBy(SwiftlyTabTheme.listRowGap.dp),
                ) {
                    section.items.forEach { item ->
                        TabRow(
                            item, item.id == selected, look, sidebar, if (sidebar) SwiftlyTabTheme.sidebarRow.dp else rowHeight, focusShown,
                            onBounds = { bounds[item.id] = it },
                        ) { select(item.id) }
                    }
                }
            }
            below?.invoke()
            Spacer(Modifier.weight(1f))
            footer()
        }
    }
}

@Composable
private fun <ID> TabRow(
    item: SwiftlyTabItem<ID>, active: Boolean, look: SwiftlyTabLook, sidebar: Boolean, height: Dp, focusShown: Boolean,
    onBounds: (Rect) -> Unit, select: () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val focused by source.collectIsFocusedAsState()
    val hovers by source.collectIsHoveredAsState()
    val lit = pressed || (focused && focusShown)
    // Down at once, back with the press spring (asymmetric, like every press in the package); hover with `quick`.
    val litAlpha by animateFloatAsState(if (lit) 1f else 0f, if (pressed) motion<Float>(SwiftlyMotion.Role.Instant) else motion<Float>(SwiftlyMotion.Role.Press), label = "rowLit")
    val hoverAlpha by animateFloatAsState(if (hovers && !active) 1f else 0f, motion<Float>(SwiftlyMotion.Role.Quick), label = "rowHover")
    // Sidebar: the chosen row's name is white, only its glyph carries the accent.
    val foreground = if (active) (if (sidebar) look.listHover else look.accent) else if (hovers) look.listHover else look.listIdle
    val glyphSize = (if (sidebar) SwiftlyTabTheme.sidebarGlyph else SwiftlyTabTheme.listGlyph).dp
    val shape = smoothRoundedShape(SwiftlyCorner.sideRow.dp)
    Row(
        Modifier.fillMaxWidth().height(height).clip(shape)
            .onGloballyPositioned { onBounds(it.boundsInRoot()) }
            .hoverable(source)
            .drawBehind {
                drawRect(look.hoverFill.copy(alpha = look.hoverFill.alpha * maxOf(litAlpha, hoverAlpha)))
            }
            .clickable(source, indication = null, role = Role.Tab, onClick = select)
            .padding(horizontal = (if (sidebar) SwiftlyTabTheme.sidebarSide else SwiftlyTabTheme.listSide).dp)
            .semantics { selected = active; contentDescription = item.title }
            .then(item.identifier?.let { Modifier.testTag(it) } ?: Modifier),
        horizontalArrangement = Arrangement.spacedBy(if (sidebar) SwiftlyTokens.Spacing.md.dp else (SwiftlyTokens.Spacing.sm + 2).dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // The glyph swaps in place: no motion on a tab change.
        Box(Modifier.width(glyphSize), contentAlignment = Alignment.Center) { DrawGlyph(item.glyph, glyphSize, if (sidebar && active) look.accent else foreground) }
        // The design sets the active row semibold; the row is wide enough that nothing shifts.
        val token = if (sidebar) SwiftlyTabTheme.sidebarName
            else if (active) SwiftlyTokens.TypeScale.labelActionSmall else SwiftlyTokens.TypeScale.labelChip
        BasicText(item.title, Modifier.weight(1f), style = partText(token).copy(color = foreground), maxLines = 1, overflow = TextOverflow.Ellipsis)
        item.shortcut?.let {
            BasicText(it, style = partText(SwiftlyTokens.TypeScale.labelMeta).copy(color = look.quiet))
        }
    }
}

/** The small heading above a group of rows (list mode). */
@Composable
fun SwiftlyTabHeading(text: String, modifier: Modifier = Modifier, look: SwiftlyTabLook = SwiftlyTabLook.tokens) {
    // **Sentence case, not all caps.** Letter-spacing is only needed for capitals, and capitals read worse in a screen reader.
    BasicText(
        text, modifier.fillMaxWidth().padding(horizontal = (SwiftlyTokens.Spacing.sm + 2).dp),
        style = partText(SwiftlyTokens.TypeScale.captionStrong).copy(color = look.quiet),
    )
}
