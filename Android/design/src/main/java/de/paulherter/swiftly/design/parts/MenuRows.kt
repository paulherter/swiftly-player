// Twin of Parts/MenuRows.swift: the rows of the menu family and the level that draws a [SwiftlyMenuLevelSpec]. Phone, pad and
// desktop share the touch and pointer rows (rest, pointer or key cursor, pressed, loading, disabled, selected). Which rows exist,
// their order and their words come from the caller.
//
// Differs from iOS: the TV panel (`SwiftlyMenuPanel`, tvOS only in Swift) is not ported yet, `SwiftlyMenuSize.Tv` and its metrics
// are in Menu.kt. The readout of the step row cross-fades instead of rolling (`contentTransition(.numericText)`); a held earlier /
// later button repeats after half a second like the system's `buttonRepeatBehavior`; the search button's touch target is a real
// 44 dp box (Compose cannot widen a hit area without widening the layout, four points here). The player sheet's own layouts
// (`SwiftlySheetLayoutView`, PlayerSheetContent) come in through [LocalSwiftlySheetLayoutView] when that part is ported.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.motion
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlin.math.max

/** Where the player sheet's own level layouts plug in (PlayerSheetContent twin): the layout, the height it may take, what happens. */
val LocalSwiftlySheetLayoutView =
    compositionLocalOf<(@Composable (SwiftlySheetLayout, Float, (SwiftlyMenuAction) -> Unit) -> Unit)?> { null }

// MARK: Text and glyphs

@Composable
private fun MenuText(
    text: String,
    modifier: Modifier = Modifier,
    token: TypeToken = SwiftlyTokens.TypeScale.labelButton,
    color: Color = SwiftlyTokens.Colors.textOnGlass.color,
    lines: Int = 1,
    minScale: Float = 1f,
) {
    // Names from the file are verbatim; fixed words come translated from the caller.
    CompositionLocalProvider(LocalTextStyle provides partText(token), LocalContentColor provides color) {
        PartLabel(text, modifier, minScale = minScale, maxLines = lines)
    }
}

@Composable
private fun MenuGlyph(name: String, size: Float?, token: TypeToken = SwiftlyTokens.TypeScale.labelButton, tint: Color = LocalContentColor.current) {
    val look = LocalSwiftlyMenuLook.current
    DrawGlyph(look.icon(name, size), (size ?: token.size).dp, tint)
}

/** The words and the glyph of a row that is on or chosen stand in the accent. */
@Composable
private fun menuInk(lit: Boolean): Color = if (lit) LocalSwiftlyMenuLook.current.accent else SwiftlyTokens.Colors.textOnGlass.color

@Composable
private fun MenuSpin(diameter: Float) {
    SwiftlySpinner(color = LocalSwiftlyMenuLook.current.accent, diameter = diameter)
}

@Composable
private fun RowScope.Flex() = Spacer(Modifier.weight(1f))

// MARK: Touch and pointer rows

/**
 * One row that is a button: the highlight of the row under the pointer or the keyboard cursor (one cursor for both; touch screens
 * never set it), the press fill (shows at once, lets go with the press spring) in the box's concentric corner, the dimmed
 * disabled look.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
internal fun MenuButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    id: String? = null,
    enabled: Boolean = true,
    clickable: Boolean = enabled,
    contentDescription: String? = null,
    selected: Boolean? = null,
    /** The selection tick at touch-down (the hosted menu's rows). */
    tickOnPress: Boolean = false,
    content: @Composable () -> Unit,
) {
    val haptics = LocalSwiftlyHaptics.current
    val navigator = LocalSwiftlyMenuNavigator.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val hovered by source.collectIsHoveredAsState()
    val shape = smoothRoundedShape(SwiftlyMenuMetric.rowRadius.dp)
    val press by animateFloatAsState(
        if (pressed) 1f else 0f, if (pressed) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), label = "menuRowPress",
    )
    if (tickOnPress) LaunchedEffect(pressed) { if (pressed) haptics.select() }
    if (id != null && navigator != null) {
        LaunchedEffect(hovered) {
            if (hovered) navigator.cursor = id else if (navigator.cursor == id) navigator.cursor = null
        }
    }
    val lit = id != null && navigator?.cursor == id
    // The list follows the arrow keys; under the pointer it stays where it is.
    val inView = remember { BringIntoViewRequester() }
    LaunchedEffect(lit) { if (lit && !hovered) inView.bringIntoView() }
    Box(
        modifier
            .bringIntoViewRequester(inView)
            .background(if (lit) SwiftlyTokens.Colors.surfaceSelected.color else Color.Transparent, shape)
            .hoverable(source)
            .clip(shape)
            .drawBehind { drawRect(SwiftlyTokens.Colors.surfacePressed.color.copy(alpha = press)) }
            .alpha(if (enabled) 1f else SwiftlyTokens.State.disabledOpacity)
            .semantics(mergeDescendants = true) {
                if (contentDescription != null) this.contentDescription = contentDescription
                if (selected != null) this.selected = selected
            }
            .clickable(interactionSource = source, indication = null, enabled = clickable, role = Role.Button, onClick = onClick),
    ) { content() }
}

@Composable
private fun MenuValueRow(symbol: String?, label: String, value: String?, enabled: Boolean, loading: Boolean, id: String, action: () -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    MenuButton(action, Modifier.fillMaxWidth(), id, enabled, clickable = enabled && !loading) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp).heightIn(min = row.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            if (symbol != null) Box(Modifier.width(SwiftlyPartsTheme.menuCheckSlot.dp), contentAlignment = Alignment.Center) { MenuGlyph(symbol, 15f) }
            // The label keeps its width; a long value gives way first.
            MenuText(label)
            Flex()
            if (loading) {
                MenuSpin(SwiftlyPartsTheme.spinner - 2)
            } else if (value != null) {
                SwiftlyCrossfade(value, label = "menuValue", role = SwiftlyMotion.Role.Toggle) {
                    MenuText(it, Modifier.widthIn(max = SwiftlyTokens.Size.menuTextMax.dp), SwiftlyTokens.TypeScale.bodyDefault, SwiftlyTokens.Colors.textTertiary.color)
                }
            }
            MenuGlyph("chevron.right", 12f, SwiftlyTokens.TypeScale.captionStrong, SwiftlyTokens.Colors.textTertiary.color)
        }
    }
}

@Composable
private fun MenuCheckRow(label: String, detail: String?, selected: Boolean, loading: Boolean, enabled: Boolean, id: String, lit: Boolean = false, action: () -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    val ink = menuInk(lit)
    val check by animateFloatAsState(if (selected) 1f else 0f, motion(SwiftlyMotion.Role.Toggle), label = "menuCheck")
    MenuButton(action, Modifier.fillMaxWidth(), id, enabled, clickable = enabled && !loading, selected = selected) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = row.dp).padding(horizontal = SwiftlyMenuMetric.pad.dp, vertical = SwiftlyPartsTheme.menuRowPadV.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            // The slot keeps its width, so the label never moves; a ring replaces the check while it switches.
            Box(Modifier.width(SwiftlyPartsTheme.menuCheckSlot.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                if (loading) MenuSpin(SwiftlyPartsTheme.spinnerSmall)
                else Box(Modifier.alpha(check)) { MenuGlyph("checkmark", 14f, SwiftlyTokens.TypeScale.labelActionSmall, ink) }
            }
            // A long name from the file takes a second line before it is cut.
            MenuText(label, Modifier.weight(1f, fill = false), color = ink, lines = 2)
            Flex()
            if (detail != null) MenuText(detail, Modifier, SwiftlyTokens.TypeScale.captionDefault, SwiftlyTokens.Colors.textTertiary.color)
        }
    }
}

@Composable
private fun MenuSwitchRow(label: String, isOn: Boolean, id: String, set: (Boolean) -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    val look = LocalSwiftlyMenuLook.current
    val haptics = LocalSwiftlyHaptics.current
    // The switch is the toggle itself; the row only shows the cursor.
    MenuButton({ }, Modifier.fillMaxWidth(), id, clickable = false) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp).height(row.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            MenuText(label)
            Flex()
            SwiftlySwitch(isOn, set, look.accent, label, tick = haptics::select)
        }
    }
}

/** Numbers as capsules (minutes, Mbit/s): nothing has to roll. [compact] is the "Aussehen" variant (design): tighter padding and caption gap. */
@Composable
private fun MenuCapsuleRow(caption: String, items: List<SwiftlyMenuCapsule>, selected: String?, compact: Boolean, pick: (String) -> Unit) {
    val segmentHeight = LocalSwiftlyMenuSegmentHeight.current
    Column(
        Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp)
            .padding(
                top = (if (compact) SwiftlyPartsTheme.segmentInset else SwiftlyTokens.Spacing.xs + 2).dp,
                bottom = (if (compact) SwiftlyTokens.Spacing.xs + 2 else SwiftlyTokens.Spacing.sm + 2).dp,
            ),
        verticalArrangement = Arrangement.spacedBy((if (compact) SwiftlyTokens.Spacing.xs + 1 else SwiftlyTokens.Spacing.sm).dp),
    ) {
        MenuText(caption, Modifier, SwiftlyTokens.TypeScale.captionDefault, SwiftlyTokens.Colors.textTertiary.color)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.menuCapsuleGap.dp)) {
            for (item in items) {
                val on = item.id == selected
                val source = remember { MutableInteractionSource() }
                val fill by animateColorAsState(
                    if (on) SwiftlyTokens.Colors.textPrimary.color else SwiftlyTokens.Colors.surfaceControl.color,
                    motion(SwiftlyMotion.Role.Select), label = "menuCapsuleFill",
                )
                val ink by animateColorAsState(
                    if (on) onLightInk else SwiftlyTokens.Colors.textSecondary.color, motion(SwiftlyMotion.Role.Select), label = "menuCapsuleInk",
                )
                Box(
                    Modifier.weight(1f).heightIn(min = segmentHeight.dp)
                        .swiftlyPressable(source, SwiftlyTokens.State.pressedScale, role = Role.Button) { pick(item.id) }
                        .clip(CircleShape).background(fill)
                        .semantics { this.selected = on },
                    contentAlignment = Alignment.Center,
                ) { MenuText(item.label, color = ink, minScale = 0.8f) }
            }
        }
    }
}

/** A tap that repeats while held (`buttonRepeatBehavior`): a short tap steps once, a hold steps again after half a second, then every 100 ms. */
private fun Modifier.repeatingTap(source: MutableInteractionSource, enabled: Boolean, step: () -> Unit): Modifier =
    this.pointerInput(enabled) {
        if (!enabled) return@pointerInput
        detectTapGestures(onPress = { offset ->
            val press = PressInteraction.Press(offset)
            source.emit(press)
            var repeated = false
            coroutineScope {
                val job = launch {
                    delay(SwiftlyMenuRepeat.firstMillis)
                    repeated = true
                    while (true) { step(); delay(SwiftlyMenuRepeat.everyMillis) }
                }
                val released = tryAwaitRelease()
                job.cancel()
                source.emit(if (released) PressInteraction.Release(press) else PressInteraction.Cancel(press))
                if (released && !repeated) step()
            }
        })
    }.semantics { onClick { step(); true }; role = Role.Button }

/** The system's repeat timing for a held button: a first delay, then a steady beat. */
private object SwiftlyMenuRepeat {
    const val firstMillis = 500L
    const val everyMillis = 100L
}

/** The readout and "earlier / later". The readout cross-fades; "reset" keeps its place and fades. */
@Composable
private fun MenuStepRow(spec: SwiftlyMenuStepSpec, act: (SwiftlyMenuAction) -> Unit) {
    val look = LocalSwiftlyMenuLook.current
    val haptics = LocalSwiftlyHaptics.current
    val resetAlpha by animateFloatAsState(if (spec.canReset) 1f else 0f, motion(SwiftlyMotion.Role.Toggle), label = "menuReset")
    var first = remember { true }
    LaunchedEffect(spec.value) {
        if (first) { first = false; return@LaunchedEffect }
        haptics.select()
    }
    Column(Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp)
                .padding(top = SwiftlyTokens.Spacing.sm.dp, bottom = SwiftlyTokens.Spacing.md.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(verticalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xs / 2).dp)) {
                SwiftlyCrossfade(spec.value, label = "menuReadout", role = SwiftlyMotion.Role.Toggle) {
                    androidx.compose.foundation.text.BasicText(
                        it, style = partText(SwiftlyPartsTheme.menuReadout).copy(color = SwiftlyTokens.Colors.textOnGlass.color, fontFeatureSettings = "tnum"),
                    )
                }
                MenuText(spec.caption, Modifier, SwiftlyTokens.TypeScale.captionDefault, SwiftlyTokens.Colors.textTertiary.color)
            }
            Flex()
            Box(
                Modifier.alpha(resetAlpha)
                    .clickable(enabled = spec.canReset, role = Role.Button) { act(SwiftlyMenuAction.Reset) }
                    .padding(vertical = (SwiftlyTokens.Spacing.sm + 2).dp),
            ) { MenuText(spec.resetLabel, Modifier, SwiftlyTokens.TypeScale.labelGroup, look.accent) }
        }
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyPartsTheme.menuStepInset.dp).padding(bottom = SwiftlyTokens.Spacing.xs.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.menuCapsuleGap.dp),
        ) {
            StepButton(spec.earlierLabel, "minus", spec.earlierEnabled, Modifier.weight(1f)) { act(SwiftlyMenuAction.Step(spec.earlierMs)) }
            StepButton(spec.laterLabel, "plus", spec.laterEnabled, Modifier.weight(1f)) { act(SwiftlyMenuAction.Step(spec.laterMs)) }
        }
    }
}

@Composable
private fun StepButton(label: String, symbol: String, enabled: Boolean, modifier: Modifier, step: () -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale = partPressScale(pressed, SwiftlyTokens.State.pressedScaleWide)
    Row(
        modifier.heightIn(min = (row + SwiftlyTokens.Spacing.xs).dp)
            .graphicsLayerScale(scale)
            .alpha(if (enabled) 1f else SwiftlyTokens.State.disabledOpacity)
            .clip(smoothRoundedShape((SwiftlyMenuMetric.rowRadius + 2).dp))
            .background(SwiftlyTokens.Colors.surfaceControl.color)
            .repeatingTap(source, enabled, step),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        MenuGlyph(symbol, 15f)
        MenuText(label)
    }
}

private fun Modifier.graphicsLayerScale(s: Float): Modifier = this.then(Modifier.graphicsLayer { scaleX = s; scaleY = s })

@Composable
private fun MenuFooterRow(buttons: List<SwiftlyMenuFooterButton>, act: (SwiftlyMenuAction) -> Unit) {
    Row(Modifier.fillMaxWidth().height(SwiftlyMenuMetric.row.dp), verticalAlignment = Alignment.CenterVertically) {
        buttons.forEachIndexed { index, button ->
            if (index > 0) Spacer(Modifier.weight(1f).widthIn(min = SwiftlyTokens.Spacing.sm.dp))
            val ink = if (button.quiet) SwiftlyTokens.Colors.textSecondary.color else SwiftlyTokens.Colors.textOnGlass.color
            MenuButton({ act(SwiftlyMenuAction.Footer(button.id)) }, id = button.id) {
                CompositionLocalProvider(LocalContentColor provides ink) {
                    Row(
                        Modifier.padding(horizontal = SwiftlyMenuMetric.pad.dp).height(SwiftlyMenuMetric.footerHeight.dp),
                        horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.menuFooterGap.dp), verticalAlignment = Alignment.CenterVertically,
                    ) {
                        MenuGlyph(button.symbol, 15f)
                        MenuText(button.label, Modifier, SwiftlyTokens.TypeScale.labelGroup, ink)
                    }
                }
            }
        }
    }
}

@Composable
private fun MenuDeviceRow(name: String, kind: String, symbol: String, loading: Boolean, enabled: Boolean, id: String, lit: Boolean = false, action: () -> Unit) {
    val ink = menuInk(lit)
    val row = LocalSwiftlyMenuRowHeight.current
    val look = LocalSwiftlyMenuLook.current
    MenuButton(action, Modifier.fillMaxWidth(), id, enabled, clickable = enabled && !loading) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp).heightIn(min = row.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.width(SwiftlyPartsTheme.menuDeviceSlot.dp), contentAlignment = Alignment.Center) {
                if (loading) MenuSpin(SwiftlyPartsTheme.spinner - 2) else MenuGlyph(symbol, 17f, SwiftlyTokens.TypeScale.labelField, ink)
            }
            MenuText(name, color = ink)
            Flex()
            MenuText(if (loading) look.connecting else kind, Modifier, SwiftlyTokens.TypeScale.captionDefault, SwiftlyTokens.Colors.textTertiary.color)
        }
    }
}

@Composable
private fun MenuBackRow(title: String, action: () -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    val look = LocalSwiftlyMenuLook.current
    MenuButton(action, Modifier.fillMaxWidth(), "back", contentDescription = look.backLabel) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = (SwiftlyMenuMetric.pad - SwiftlyTokens.Spacing.xs).dp).heightIn(min = row.dp),
            horizontalArrangement = Arrangement.spacedBy((SwiftlyPartsTheme.menuFooterGap - 1).dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            MenuGlyph("chevron.left", 15f)
            MenuText(title)
            Flex()
        }
    }
}

@Composable
private fun MenuDivider() {
    Box(
        Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp, vertical = (SwiftlyTokens.Spacing.xs + 2).dp)
            .height(SwiftlyTokens.Size.edgeLine.dp).background(SwiftlyTokens.Colors.colorSeparator.color),
    )
}

/** "Subtitles | Audio": the light surface glides to the other segment; the magnifier sits beside it. */
@Composable
private fun MenuSegments(spec: SwiftlyMenuSegmentsSpec, act: (SwiftlyMenuAction) -> Unit) {
    val row = LocalSwiftlyMenuRowHeight.current
    val look = LocalSwiftlyMenuLook.current
    // The segments keep a 44 pt touch target even in a compact box, so this row is as tall as a normal one.
    val height = max(row, SwiftlyMenuMetric.row)
    Row(
        Modifier.fillMaxWidth().padding(horizontal = SwiftlyPartsTheme.menuStepInset.dp).heightIn(min = height.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.menuCapsuleGap.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        SwiftlySegmented(
            items = spec.items.map { SwiftlySegmentedItem(it.id, it.label) }, selection = spec.selected,
            onSelect = { act(SwiftlyMenuAction.Segment(it)) }, modifier = Modifier.weight(1f),
            segmentHeight = height - 2 * SwiftlyPartsTheme.segmentInset - SwiftlyTokens.Spacing.sm,
        )
        if (spec.search) {
            val source = remember { MutableInteractionSource() }
            val side = (height - SwiftlyTokens.Spacing.xs)
            Box(
                Modifier.sizeIn(minWidth = SwiftlyPartsTheme.minTarget.dp, minHeight = SwiftlyPartsTheme.minTarget.dp).size(side.dp)
                    .swiftlyPressable(source, SwiftlyTokens.State.pressedScale, role = Role.Button) { act(SwiftlyMenuAction.Search) }
                    .semantics { contentDescription = look.searchLabel },
                contentAlignment = Alignment.Center,
            ) { MenuGlyph("magnifyingglass", 17f, SwiftlyTokens.TypeScale.labelField) }
        }
    }
}

// MARK: One level from its data (phone, pad, desktop)

@Composable
private fun MenuRowsView(rows: List<SwiftlyMenuRowSpec>, act: (SwiftlyMenuAction) -> Unit, startsAt: String? = null, placed: (Float, Int) -> Unit = { _, _ -> }) {
    val unit = LocalSwiftlyMenuRowHeight.current
    val look = LocalSwiftlyMenuLook.current
    val lit = LocalSwiftlyMenuLit.current
    val symbols = LocalSwiftlyMenuSymbols.current
    for (row in rows) androidx.compose.runtime.key(row.id) {
        when (row) {
            is SwiftlyMenuRowSpec.Value -> MenuValueRow(symbols[row.id], row.label, row.value, row.enabled, row.loading, row.id) { act(SwiftlyMenuAction.Select(row.id)) }
            is SwiftlyMenuRowSpec.Check -> Box(if (row.id == startsAt) Modifier.onPlaced { placed(it.positionInParent().y, it.size.height) } else Modifier) {
                MenuCheckRow(row.label, row.detail, row.selected, row.loading, row.enabled, row.id, row.id in lit) { act(SwiftlyMenuAction.Select(row.id)) }
            }
            is SwiftlyMenuRowSpec.Toggle -> MenuSwitchRow(row.label, row.isOn, row.id) { act(SwiftlyMenuAction.Toggle(row.id, it)) }
            is SwiftlyMenuRowSpec.Capsules -> MenuCapsuleRow(row.caption, row.items, row.selected, row.compact) { act(SwiftlyMenuAction.Capsule(row.id, it)) }
            is SwiftlyMenuRowSpec.Device -> MenuDeviceRow(row.name, row.kind, row.symbol, row.loading, row.enabled, row.id, row.id in lit) { act(SwiftlyMenuAction.Select(row.id)) }
            is SwiftlyMenuRowSpec.Person -> Row(
                Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp).height(unit.dp).semantics(mergeDescendants = true) { },
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                MenuText(row.name)
                Flex()
                MenuText(row.status, Modifier, SwiftlyTokens.TypeScale.captionDefault, SwiftlyTokens.Colors.textTertiary.color)
            }
            is SwiftlyMenuRowSpec.Action -> MenuButton({ act(SwiftlyMenuAction.Select(row.id)) }, Modifier.fillMaxWidth(), row.id) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp).height(unit.dp),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (row.symbol != null) Box(Modifier.width(SwiftlyPartsTheme.menuCheckSlot.dp), contentAlignment = Alignment.Center) { MenuGlyph(row.symbol, 15f, tint = if (row.id in lit) look.accent else LocalContentColor.current) }
                    MenuText(row.label, color = if (row.destructive) SwiftlyTokens.Colors.stateWarning.color else menuInk(row.id in lit))
                    Flex()
                }
            }
            is SwiftlyMenuRowSpec.Section -> Box(
                Modifier.fillMaxWidth().height((unit - SwiftlyTokens.Spacing.md).dp).padding(horizontal = SwiftlyMenuMetric.pad.dp),
                contentAlignment = Alignment.CenterStart,
            ) { MenuText(row.text, Modifier, SwiftlyTokens.TypeScale.labelGroup, SwiftlyTokens.Colors.textTertiary.color) }
            is SwiftlyMenuRowSpec.Hint -> androidx.compose.foundation.text.BasicText(
                row.text,
                Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp)
                    .padding(top = SwiftlyTokens.Spacing.xs.dp, bottom = SwiftlyTokens.Spacing.sm.dp),
                style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color),
            )
            is SwiftlyMenuRowSpec.SleepRemaining -> Box(
                Modifier.fillMaxWidth().padding(horizontal = SwiftlyMenuMetric.pad.dp)
                    .padding(top = SwiftlyTokens.Spacing.xs.dp, bottom = SwiftlyTokens.Spacing.sm.dp),
            ) { look.sleepRemaining(row.deadlineMs)() }
            SwiftlyMenuRowSpec.Divider -> MenuDivider()
        }
    }
}

/**
 * **A level of the box, from its data.** Phone, pad and desktop draw touch and pointer rows (keys: up, down, left, right, enter
 * through the navigator, see [swiftlyMenuKeys]); the TV panel is not ported yet and never goes through here.
 */
@Composable
fun SwiftlyMenuLevelView(spec: SwiftlyMenuLevelSpec, act: (SwiftlyMenuAction) -> Unit, modifier: Modifier = Modifier) {
    val navigator = LocalSwiftlyMenuNavigator.current
    val levelID = LocalSwiftlyMenuLevelID.current
    val maxHeight = LocalSwiftlyMenuMaxHeight.current
    val levelWidth = LocalSwiftlyMenuLevelWidth.current
    val backInHeader = LocalSwiftlyMenuBackInHeader.current
    val sheetLayout = LocalSwiftlySheetLayoutView.current
    val currentAct by rememberUpdatedState(act)
    val live = (navigator?.current ?: "") == levelID
    val keyed = menuKeyedRows(spec, backInHeader)
    val keyIds = keyed.map { it.first }
    LaunchedEffect(live, keyIds, spec.backTitle) {
        if (!live || navigator == null) return@LaunchedEffect
        val drill = keyed.filter { it.second is SwiftlyMenuRowSpec.Value }.map { it.first }.toSet()
        val rows = keyed.mapNotNull { (id, row) -> row?.let { id to it } }.toMap()
        val footer = spec.footer.map { it.id }.toSet()
        navigator.keyStart = spec.startsAt
        navigator.register(keyIds, drill, if (spec.backTitle == null) null else ({ currentAct(SwiftlyMenuAction.Back) })) { id ->
            val row = rows[id]
            when {
                id == "back" -> currentAct(SwiftlyMenuAction.Back)
                id in footer -> currentAct(SwiftlyMenuAction.Footer(id))
                row is SwiftlyMenuRowSpec.Toggle -> currentAct(SwiftlyMenuAction.Toggle(id, !row.isOn))
                else -> currentAct(SwiftlyMenuAction.Select(id))
            }
        }
    }
    val layout = spec.layout
    if (layout != null) {
        // The player sheet's own level: columns or segment groups (v2), as tall as the sheet leaves.
        sheetLayout?.invoke(layout, maxHeight, act)
    } else {
        val scroll = rememberScrollState()
        // The row the level opens on: its top and height in the list, reported once it is laid out.
        var startRow by remember { mutableStateOf<Pair<Float, Int>?>(null) }
        LaunchedEffect(spec.startsAt != null) {
            if (spec.startsAt == null) return@LaunchedEffect
            val (top, height) = snapshotFlow { startRow.takeIf { scroll.viewportSize > 0 } }.filterNotNull().first()
            scroll.scrollTo((top + height / 2f - scroll.viewportSize / 2f).toInt().coerceAtLeast(0))
        }
        SwiftlyMenuLevel(
            scroll = scroll,
            modifier = modifier.then(if (levelWidth != null) Modifier.widthIn(max = levelWidth.dp) else Modifier).fillMaxWidth(),
            top = {
                if (spec.backTitle != null && !backInHeader) MenuBackRow(spec.backTitle) { act(SwiftlyMenuAction.Back) }
                if (spec.segments != null) MenuSegments(spec.segments, act)
            },
            bottom = {
                if (spec.step != null) MenuStepRow(spec.step, act)
                if (spec.fixedRows.isNotEmpty()) { MenuDivider(); MenuRowsView(spec.fixedRows, act) }
                if (spec.footer.isNotEmpty()) MenuFooterRow(spec.footer, act)
            },
        ) { MenuRowsView(spec.rows, act, spec.startsAt) { top, height -> if (startRow == null) startRow = top to height } }
    }
}

/** The rows the keyboard can reach, in the order they are drawn: back, list, fixed rows, footer. */
private fun menuKeyedRows(spec: SwiftlyMenuLevelSpec, backInHeader: Boolean): List<Pair<String, SwiftlyMenuRowSpec?>> {
    val out = mutableListOf<Pair<String, SwiftlyMenuRowSpec?>>()
    if (spec.backTitle != null && !backInHeader) out.add("back" to null)
    var all = spec.rows + spec.fixedRows
    when (val layout = spec.layout) {
        is SwiftlySheetLayout.Columns -> all = all + layout.columns.flatMap { it.rows }
        is SwiftlySheetLayout.Groups -> all = all + layout.rows
        null -> Unit
    }
    for (row in all) {
        when (row) {
            is SwiftlyMenuRowSpec.Value, is SwiftlyMenuRowSpec.Check, is SwiftlyMenuRowSpec.Toggle, is SwiftlyMenuRowSpec.Device,
            is SwiftlyMenuRowSpec.Action -> out.add(row.id to row)
            else -> Unit
        }
    }
    for (button in spec.footer) out.add(button.id to null)
    return out
}
