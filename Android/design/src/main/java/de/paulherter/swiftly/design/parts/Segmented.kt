// Twin of Parts/Segmented.swift: segmented control, the light surface glides to the chosen segment. One part for the finger, the
// pointer and the remote. Model-free: items (id and a ready label), the chosen id and a closure.
//
// - Phone and pad: segments are at least 44 pt tall to touch, a selection tick (haptic).
// - Desktop (the Mac's pointer set): 24 pt segments with a fixed width, the pointer lights one, the arrow keys step through.
// - TV: every cell takes focus on its own (white while focused), the chosen one rests on a lighter surface.
//
// iOS -> Android: `matchedGeometryEffect` becomes one thumb whose offset and width are animated with the same select motion.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.rememberGlidingMark

/** Values the segmented control needs that no design token names yet. */
object SwiftlySegmentedTheme {
    /** The pointer's segment: 24 tall inside a 2 pt inset. */
    const val macHeight = 24f
    const val macInset = 2f
    /** TV: padding of the strip around its cells, and the gap between cells. */
    const val tvInset = 6f
    const val tvHeight = SwiftlyChipTheme.tvHeight
}

/**
 * One segment. [name] is what TalkBack says besides the group ("Size, Large"): needed when the label is a glyph.
 * The label slot draws in the segment's type and colour (`LocalTextStyle`, `LocalContentColor`).
 */
class SwiftlySegmentedItem<ID>(val id: ID, val name: String? = null, val label: @Composable () -> Unit)

/** A segment whose label is a plain word. */
fun <ID> SwiftlySegmentedItem(id: ID, text: String): SwiftlySegmentedItem<ID> =
    SwiftlySegmentedItem(id, null) { PartLabel(text) }

object SwiftlySegmentedRules {
    val inset: Float get() = SwiftlyPartsTheme.segmentInset
    /** A segment is never shorter than the smallest touch target minus the padding around it (44 pt in all). */
    fun tapHeight(requested: Float): Float = maxOf(requested, SwiftlyPartsTheme.minTarget - 2 * inset)
}

/**
 * @param group the spoken name of the whole control; each segment says "group, name".
 * @param segmentWidth every segment this wide (glyph labels, the desktop); `null` shares the width.
 * @param onCard the control lies on a card that is itself grey, so it steps one surface up.
 * @param round track and thumb in the chips' capsule shape (phone, pad) instead of the menu-row corner.
 * @param wrap wraps each segment (the TV menu hangs its focus handling on it).
 */
@Composable
fun <ID> SwiftlySegmented(
    items: List<SwiftlySegmentedItem<ID>>,
    selection: ID,
    onSelect: (ID) -> Unit,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    segmentHeight: Float = SwiftlyTokens.Size.segment - 2 * SwiftlyPartsTheme.segmentInset,
    group: String? = null,
    segmentWidth: Float? = null,
    onCard: Boolean = false,
    /** Every segment as wide as its label (and the control as wide as its segments) instead of an equal share (`fit` of Segmented.swift). */
    fit: Boolean = false,
    round: Boolean = false,
    wrap: @Composable (ID, @Composable () -> Unit) -> Unit = { _, cell -> cell() },
) {
    val density = LocalDensity.current
    val tv = device == SwiftlyDevice.Tv
    val rowInset = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlySegmentedRules.inset
        SwiftlyDevice.Desktop -> SwiftlySegmentedTheme.macInset
        SwiftlyDevice.Tv -> SwiftlySegmentedTheme.tvInset
    }
    val cellHeight = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlySegmentedRules.tapHeight(segmentHeight)
        SwiftlyDevice.Desktop -> SwiftlySegmentedTheme.macHeight
        SwiftlyDevice.Tv -> SwiftlySegmentedTheme.tvHeight
    }
    val capsule = round && device.isTouch
    val trackRadius = if (tv) SwiftlyTokens.Radius.tileWide else SwiftlyTokens.Radius.menuRow
    val thumbRadius = if (tv) SwiftlyTokens.Radius.menu else SwiftlyTokens.Radius.segmentInner
    val trackShape: Shape = if (capsule) CircleShape else smoothRoundedShape(trackRadius.dp)
    val thumbShape: Shape = if (capsule) CircleShape else smoothRoundedShape(thumbRadius.dp)
    val trackFill = if (tv) SwiftlyTokens.Colors.surfaceTranslucent.color
        else (if (onCard) SwiftlyTokens.Colors.surfaceRaised else SwiftlyTokens.Colors.surfaceControl).color
    val thumbFill = if (tv) SwiftlyTokens.Colors.surfaceFocus.color
        else (if (onCard) SwiftlyTokens.Colors.surfacePressed else SwiftlyTokens.Colors.surfaceRaised).color
    val token: TypeToken = if (tv) SwiftlyChipTheme.tvLabel else SwiftlyTokens.TypeScale.labelGroup
    val haptics = LocalSwiftlyHaptics.current

    val keyboardSource = remember { MutableInteractionSource() }
    val keyboardFocus by keyboardSource.collectIsFocusedAsState()
    val hovered = remember { mutableStateMapOf<ID, Boolean>() }
    // Where each cell stands in the row (px), so the one thumb can glide between them.
    val bounds = remember { mutableStateMapOf<ID, Pair<Float, Float>>() }
    val selectedBounds = bounds[selection]
    val thumb = rememberGlidingMark(selection, selectedBounds, if (tv) SwiftlyMotion.Role.Focus else SwiftlyMotion.Role.Select)

    fun step(by: Int) {
        val i = items.indexOfFirst { it.id == selection }
        if (i >= 0 && i + by in items.indices) onSelect(items[i + by].id)
    }

    SwiftlyFixedHeightType {
        val glass = device.isTouch && !onCard
        Box(
            modifier
                .then(if (segmentWidth == null && !fit) Modifier.fillMaxWidth() else Modifier)
                .then(if (glass) Modifier.swiftlyGlass(SwiftlyGlass.Level.Chip, trackShape) else Modifier.clip(trackShape).background(trackFill))
                .then(
                    if (device == SwiftlyDevice.Desktop) Modifier
                        .background(if (keyboardFocus) SwiftlyTokens.Colors.surfaceFocus.color else Color.Transparent, trackShape)
                        .focusable(interactionSource = keyboardSource)
                        // Left and right arrows step through the segments while the control has the keyboard's focus.
                        .onKeyEvent {
                            if (it.type != KeyEventType.KeyDown) false
                            else when (it.key) { Key.DirectionLeft -> { step(-1); true }; Key.DirectionRight -> { step(1); true }; else -> false }
                        }
                    else Modifier,
                )
                .padding(rowInset.dp),
        ) {
            // The chosen thumb behind the cells (not while a TV cell is focused: the white fill is the cell's own).
            if (selectedBounds != null) {
                val (thumbX, thumbW) = thumb.now(selectedBounds)
                Box(
                    Modifier.offset { androidx.compose.ui.unit.IntOffset(thumbX.toInt(), 0) }
                        .width(with(density) { thumbW.toDp() }).height(cellHeight.dp)
                        .clip(thumbShape).background(thumbFill),
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(if (device.isTouch) Dp.Zero else SwiftlySegmentedTheme.macInset.dp)) {
                items.forEach { item ->
                    wrap(item.id) {
                        val source = remember { MutableInteractionSource() }
                        val on = item.id == selection
                        SwiftlySegmentCell(
                            item, on, hovered[item.id] == true, device, token, segmentWidth, cellHeight, thumbShape,
                            source, group,
                            onHover = { inside -> if (inside) hovered[item.id] = true else hovered.remove(item.id) },
                            onBounds = { x, w -> bounds[item.id] = x to w },
                            modifier = if (segmentWidth == null && !fit) Modifier.weight(1f) else Modifier,
                            fit = fit,
                            onGlass = glass,
                        ) {
                            if (!on) {
                                if (device.isTouch) haptics.select()
                                onSelect(item.id)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** One segment's face: the label, the pointer's light, the remote's white; the chosen thumb sits behind the row. */
@Composable
private fun <ID> SwiftlySegmentCell(
    item: SwiftlySegmentedItem<ID>,
    on: Boolean,
    hovered: Boolean,
    device: SwiftlyDevice,
    token: TypeToken,
    width: Float?,
    height: Float,
    shape: Shape,
    source: MutableInteractionSource,
    group: String?,
    onHover: (Boolean) -> Unit,
    onBounds: (Float, Float) -> Unit,
    modifier: Modifier,
    fit: Boolean = false,
    /** The track is glass: every word on it is pure white (`text.on-glass`); the thumb alone shows the choice. */
    onGlass: Boolean = false,
    onClick: () -> Unit,
) {
    val tv = device == SwiftlyDevice.Tv
    val focusedRaw by source.collectIsFocusedAsState()
    val focused = tv && focusedRaw
    val pointerHover by source.collectIsHoveredAsState()
    val pressed by source.collectIsPressedAsState()
    androidx.compose.runtime.LaunchedEffect(pointerHover) { onHover(pointerHover) }
    val color = if (focused) SwiftlyTokens.Colors.surfaceBase.color
        else if (onGlass) SwiftlyTokens.Colors.textOnGlass.color
        else (if (on) SwiftlyTokens.Colors.textPrimary else SwiftlyTokens.Colors.textSecondary).color
    // Touch and pointer press like the other quiet parts (mini); the TV's cells draw their own focus and add nothing.
    val scale = if (tv) 1f else partPressScale(pressed, SwiftlyTokens.State.pressedMini)
    val spoken = item.name?.let { n -> group?.let { "$it, $n" } ?: n }
    Box(
        modifier
            .onGloballyPositioned { onBounds(it.positionInParent().x, it.size.width.toFloat()) }
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .clip(shape)
            .then(
                when {
                    focused -> Modifier.background(SwiftlyTokens.Colors.stateFocusFill.color)
                    hovered && !on -> Modifier.background(SwiftlyTokens.Colors.surfaceHover.color)
                    else -> Modifier
                },
            )
            .semantics(mergeDescendants = true) {
                if (spoken != null) contentDescription = spoken
                this.selected = on
            }
            .clickable(interactionSource = source, indication = null, role = Role.Tab, onClick = onClick)
            .then(if (width != null) Modifier.width(width.dp) else Modifier)
            .height(height.dp)
            .padding(horizontal = if (device.isTouch) (if (fit) SwiftlyTokens.Size.segmentPadFit.dp else SwiftlyTokens.Size.segmentPad.dp) else Dp.Zero),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides color, LocalTextStyle provides partText(token)) { item.label() }
    }
}
