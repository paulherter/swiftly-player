// Twin of Parts/Chip.swift: one chip family, the pressable capsule (`SwiftlyChip`: filter, sort, value, season, choice) and the
// static one (`SwiftlyBadge`: tinted label, quiet fact, counter, glass label, brand plate). One edit here changes all chips.
//
// iOS -> Android: icons are composable slots tinted through `LocalContentColor`; `Mac` is [SwiftlyDevice.Desktop]. The 14 pt
// touch reach above and below the 32 pt chip comes from Compose's own minimum touch target (48 dp hit area without changing the
// layout), so `chipTouchExtra` is not drawn. iOS "Reduce Transparency" for the glass badge has no Android switch: it keeps the
// translucent scrim. The TV styles (capsule, badge button, top tab) are composables here, drawn from focus state.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.animateToneAsState
import de.paulherter.swiftly.design.justReleased
import de.paulherter.swiftly.design.motion

/** Values the chip family needs that no design token names yet. */
object SwiftlyChipTheme {
    /** Gap between a chip's icon and its word, and between the word and its caret. */
    const val iconGap = 6f
    /** The pointer's chip is 30 tall (a pointer needs less reach than a finger). */
    const val macHeight = 30f
    const val macPadding = 13f
    const val macPaddingCaret = 12f
    /** TV: the chip as the library rail has it (h56, pad 24, 26 semibold). */
    const val tvHeight = 56f
    const val tvPadding = 24f
    const val tvGap = 12f
    val tvLabel = TypeToken(26f, TypeWeight.Semibold, 0f, 32f)
    /** A choice in a row on the TV (sleep minutes, speed steps): the capsule is taller than a chip. */
    const val tvChoiceHeight = 64f

    /** Badges: padding of the tinted label, of the quiet fact, the counter's padding and its smallest width. */
    const val badgePadH = 10f
    const val badgePadV = 4f
    const val badgeCompactHeight = 26f
    const val badgeCompactPadH = 9f
    const val quietPadH = 10f
    const val counterPadH = 4f
    const val counterPadV = 2f
    const val counterMinWidth = 16f
    const val counterTvMin = 34f
    /** The tinted label's fill is the tint at this strength. */
    const val tintFill = 0.15f
    /** A badge that opens a menu keeps a touch target this tall while it looks as small as before. */
    val badgeTouch = SwiftlyTokens.Size.controlHeight
    /** Glass label over the picture ("2x" while a hold runs the film faster): padding. */
    const val glassPadH = 12f
    const val glassPadV = 6f
    const val glassTvPadH = 28f
    const val glassTvPadV = 14f
    /** The brand plate: height, padding, and the padding next to a round mark inside it. */
    const val plateHeight = 36f
    const val platePadH = 14f
    const val plateMarkPad = 3f
    const val tvPlateHeight = 72f
    const val tvPlatePadH = 28f
    const val tvPlateMarkHeight = 56f
    const val tvPlateMarkPad = 4f
    const val tvBadgeHeight = 36f
    const val tvBadgePadH = 12f
    val tvBadgeLabel = TypeToken(20f, TypeWeight.Semibold, 2f, 24f)

    // TV: a capsule that opens something, a device badge, a top tab.
    const val tvTabHeight = 68f
    const val tvTabPadding = 28f
    const val tvTabLine = 4f
    const val tvTabLineInset = 2f
    /** The wide step for rows and badges 500 pt wide and more. */
    const val tvFocusWide = 1.03f
    val tvTabLabel = TypeToken(30f, TypeWeight.Semibold, 0f, 36f)
    val tvIconLabel = TypeToken(22f, TypeWeight.Semibold, 0f, 26f)
    const val tvSecondaryIcon = 0.6f
    const val tvOtherTint = 0.18f
}

/** The page below lies on a colour taken from its picture: chips there are translucent instead of a flat surface. */
val LocalSwiftlyOnImage = compositionLocalOf { false }

/** How the chip is shaped. */
enum class SwiftlyChipShape {
    /** The capsule: filters, sort, values. */
    Capsule,
    /** A rounded rectangle (radius.small): the season button of the series page. */
    Rounded,
}

/** Pure state rules of the chip, apart from the drawing so a test can read them. */
object SwiftlyChipStyle {
    /** The selected fill on touch: the quiet teal, one step lighter under the finger. */
    fun selectedFill(pressed: Boolean): ColorToken =
        if (pressed) SwiftlyTokens.Colors.accentSelectionQuietPressed else SwiftlyTokens.Colors.accentSelectionQuiet
    /** Extra veil on the resting (glass) chip while pressed: the surface steps up one level (white 12 %). */
    fun restingVeil(pressed: Boolean): ColorToken? = if (pressed) SwiftlyTokens.Colors.surfaceFocus else null
    /** Height of the touch target: the chip plus the reach above and below it. */
    val hitHeight: Float get() = SwiftlyTokens.Size.chipHeight + 2 * SwiftlyPartsTheme.chipTouchExtra
    fun scale(pressed: Boolean): Float = if (pressed) SwiftlyTokens.State.pressedScale else 1f

    fun gap(device: SwiftlyDevice): Float = if (device == SwiftlyDevice.Tv) SwiftlyChipTheme.tvGap else SwiftlyChipTheme.iconGap
    fun label(device: SwiftlyDevice, caret: Boolean = false): TypeToken = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.TypeScale.labelChip
        SwiftlyDevice.Desktop -> if (caret) SwiftlyTokens.TypeScale.labelGroup else SwiftlyTokens.TypeScale.labelTile
        SwiftlyDevice.Tv -> SwiftlyChipTheme.tvLabel
    }
    fun minHeight(device: SwiftlyDevice): Float = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.Size.chipHeight
        SwiftlyDevice.Desktop -> SwiftlyChipTheme.macHeight
        SwiftlyDevice.Tv -> SwiftlyChipTheme.tvHeight
    }
    fun padding(device: SwiftlyDevice, caret: Boolean): Float = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.Spacing.md
        SwiftlyDevice.Desktop -> if (caret) SwiftlyChipTheme.macPaddingCaret else SwiftlyChipTheme.macPadding
        SwiftlyDevice.Tv -> SwiftlyChipTheme.tvPadding
    }
    /** Touch devices pick the selection by a coloured fill; the pointer and the remote by a step up the surface ladder. */
    fun selectsByFill(device: SwiftlyDevice): Boolean = device.isTouch
}

private fun chipShape(shape: SwiftlyChipShape): Shape =
    if (shape == SwiftlyChipShape.Rounded) smoothRoundedShape(SwiftlyTokens.Radius.small.dp) else CircleShape

/** A text-style provider for the label of a token: font, tracking and the tabular digits some labels want. */
@Composable
internal fun ProvidePartText(token: TypeToken, digits: Boolean = false, content: @Composable () -> Unit) {
    val style = partText(token).let { if (digits) it.copy(fontFeatureSettings = "tnum") else it }
    CompositionLocalProvider(LocalTextStyle provides style, content = content)
}

// MARK: The pressable chip

/**
 * Selection chip, value pill and choice capsule in one: one possibility out of a few, or one action with a word. Model-free:
 * text, optional icon and caret slots (the app draws its icons) and the selected state go in; the action comes out. Selected on
 * touch is the quiet teal everywhere (surface accent.selection-quiet, word and symbol accent.selection).
 *
 * @param trailing a caret after the word (a chip that opens a list).
 * @param onImage the chip lies on a picture-coloured page: translucent instead of a flat surface.
 * @param height/stretches a choice in a menu row is taller and as wide as its row.
 */
@Composable
fun SwiftlyChip(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    selected: Boolean = false,
    device: SwiftlyDevice = SwiftlyDevice.current,
    shape: SwiftlyChipShape = SwiftlyChipShape.Capsule,
    height: Float? = null,
    stretches: Boolean = false,
    onImage: Boolean = false,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
) {
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        val caret = trailing != null
        val labelToken = SwiftlyChipStyle.label(device, caret)
        SwiftlyChipFace(
            selected, device, shape, height, stretches, onImage, caret, onClick, modifier, text, interactionSource,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyChipStyle.gap(device).dp), verticalAlignment = Alignment.CenterVertically) {
                if (icon != null) ProvidePartText(labelToken) { icon() }
                // One weight in both states: a heavier selected word would push its right-hand neighbours.
                ProvidePartText(labelToken) {
                    // One line, always: a long label makes the chip wider, never taller; it stops at the cap and ends in an ellipsis.
                    BasicText(
                        text, if (stretches) Modifier.weight(1f, fill = false) else Modifier.widthIn(max = SwiftlyTokens.Size.chipMaxWidth.dp),
                        LocalTextStyle.current.copy(color = LocalContentColor.current), maxLines = 1, overflow = TextOverflow.Ellipsis,
                    )
                }
                if (trailing != null) ProvidePartText(SwiftlyTokens.TypeScale.labelIndex) { trailing() }
            }
        }
    }
}

/** The chip's body around any label (the SwiftUI `SwiftlyChipStyle` body): fill by device, press scale, focus, hover. */
@Composable
fun SwiftlyChipFace(
    selected: Boolean,
    device: SwiftlyDevice,
    shape: SwiftlyChipShape,
    height: Float?,
    stretches: Boolean,
    onImage: Boolean,
    caret: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    description: String? = null,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    label: @Composable () -> Unit,
) {
    val reduce = LocalReduceMotion.current
    val onPicture = LocalSwiftlyOnImage.current
    val pressed by interactionSource.collectIsPressedAsState()
    val hovering by interactionSource.collectIsHoveredAsState()
    val focusedRaw by interactionSource.collectIsFocusedAsState()
    val focused = device == SwiftlyDevice.Tv && focusedRaw
    val surface = chipShape(shape)

    val labelColor = when {
        focused -> SwiftlyTokens.Colors.surfaceBase.color
        device == SwiftlyDevice.Tv -> SwiftlyTokens.Colors.textPrimary.color
        // Resting is quiet: the secondary word, so a row of pills never outshouts the content under it.
        device == SwiftlyDevice.Desktop -> if (selected) SwiftlyTokens.Colors.textPrimary.color else SwiftlyTokens.Colors.textSecondary.color
        // On glass (touch at rest) the word is pure white (`text.on-glass`); the chosen chip keeps the accent.
        else -> if (selected) SwiftlyTokens.Colors.accentSelection.color else SwiftlyTokens.Colors.textOnGlass.color
    }
    val scaleTarget = if (device == SwiftlyDevice.Tv) (if (focused) SwiftlyPartsTheme.focusScale else 1f)
        else if (pressed && !reduce) SwiftlyChipStyle.scale(true) else 1f
    val scale by animateFloatAsState(
        scaleTarget, if (device == SwiftlyDevice.Tv) motion(SwiftlyMotion.Role.Focus)
        else SwiftlyMotion.spec(if (pressed) SwiftlyMotion.Role.Instant else SwiftlyMotion.Role.Press, reduceMotion = reduce, visibilityThreshold = SwiftlyMotion.ScaleThreshold),
        label = "chipScale",
    )
    // One order for the chip's colours (Chip.swift): a press is there at once and runs out with the press role, choosing takes `toggle`.
    val released = justReleased(pressed)
    val toneSpec: FiniteAnimationSpec<Color> = when {
        device == SwiftlyDevice.Tv -> motion(SwiftlyMotion.Role.Focus)
        pressed -> SwiftlyMotion.spec(SwiftlyMotion.Role.Instant)
        released -> motion(SwiftlyMotion.Role.Press)
        else -> motion(SwiftlyMotion.Role.Toggle)
    }
    val wordColor by animateToneAsState(labelColor, toneSpec, label = "chipWord")

    val fillColor: Color? = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> if (selected) SwiftlyChipStyle.selectedFill(pressed).color else null
        SwiftlyDevice.Desktop ->
            // Translucent over a picture colour: selected does not change the fill there, the text carries the state.
            if (onImage || onPicture) SwiftlyTokens.Colors.surfaceTranslucent.color
            else (if (selected) SwiftlyTokens.Colors.surfaceRaised else SwiftlyTokens.Colors.surfaceControl).color
        SwiftlyDevice.Tv ->
            if (focused) SwiftlyTokens.Colors.stateFocusFill.color
            else (if (selected) SwiftlyTokens.Colors.surfacePressed else SwiftlyTokens.Colors.surfaceTranslucent).color
    }
    val fill by animateToneAsState(fillColor ?: SwiftlyChipStyle.selectedFill(pressed).color.copy(alpha = 0f), toneSpec, label = "chipFill")
    val hoverVeil by animateToneAsState(
        if (device == SwiftlyDevice.Desktop && (hovering || pressed)) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent,
        motion(SwiftlyMotion.Role.Quick), label = "chipHover",
    )
    // The app's chip glass (one glass for every chip and segment) on touch devices, resting only. It stays under the chosen fill
    // until that has arrived, so choosing crossfades from glass to fill and back.
    val chosenFill = fillColor
    val glass = device.isTouch && (!selected || (chosenFill != null && fill.alpha < chosenFill.alpha))
    val veil by animateToneAsState(
        (if (device.isTouch && !selected) SwiftlyChipStyle.restingVeil(pressed)?.color else null)
            ?: SwiftlyTokens.Colors.surfaceFocus.color.copy(alpha = 0f),
        toneSpec, label = "chipVeil",
    )

    val min = height ?: SwiftlyChipStyle.minHeight(device)
    Box(
        modifier
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .then(if (glass) Modifier.swiftlyGlass(SwiftlyGlass.Level.Chip, surface) else Modifier.clip(surface))
            .drawBehind { drawRect(fill); drawRect(hoverVeil); drawRect(veil) }
            .semantics(mergeDescendants = true) {
                if (description != null) contentDescription = description
                this.selected = selected
            }
            .clickable(interactionSource = interactionSource, indication = null, role = Role.Button, onClick = onClick)
            .then(if (stretches) Modifier.fillMaxWidth() else Modifier)
            .heightIn(min = min.dp)
            .padding(horizontal = SwiftlyChipStyle.padding(device, caret).dp),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides wordColor) { label() }
    }
}

// MARK: The count beside the chips

/**
 * The number after a chip row ("1 204" titles): 14 medium, tertiary text, tabular digits. The caller passes `null` while the list
 * loads or failed, so nothing stands there instead of a false zero.
 */
@Composable
fun SwiftlyChipCount(count: Int?, modifier: Modifier = Modifier, label: String? = null) {
    if (count == null) return
    val text = java.text.NumberFormat.getIntegerInstance().format(count)
    BasicText(
        text,
        modifier.semantics { contentDescription = label ?: text },
        partText(SwiftlyTokens.TypeScale.labelChip).copy(color = SwiftlyTokens.Colors.textTertiary.color, fontFeatureSettings = "tnum"),
    )
}

// MARK: The static chip

/** What the badge says about itself. */
enum class SwiftlyBadgeKind {
    /** A small label in a tint (age, quality, status): the tint at 15 % behind the word in the tint. */
    Tinted,
    /** A quiet fact on the card's surface (encrypted, in the Wi-Fi), a capsule. */
    Quiet,
    /** A number on the accent: running downloads, how many devices play elsewhere. */
    Counter,
    /** A capsule of glass over the picture ("2x" while a hold runs the film faster). */
    Glass,
    /** A plate for a brand mark and a name (the server's kind); the content comes in as a composable. */
    Plate,
}

fun swiftlyTintedFill(tint: Color): Color = tint.times(SwiftlyChipTheme.tintFill)

/** Static chip: tinted label, quiet fact, counter, glass label, brand plate. Model-free. */
@Composable
fun SwiftlyBadge(
    kind: SwiftlyBadgeKind,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    tint: Color = SwiftlyTokens.Colors.textSecondary.color,
    fill: Color? = null,
    compact: Boolean = false,
    touchHeight: Float? = null,
    markLeading: Boolean = false,
    content: @Composable () -> Unit,
) {
    val tv = device == SwiftlyDevice.Tv
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        val m = modifier
        // Custom content must never wrap into two lines or push its neighbours out: one line.
        when (kind) {
            SwiftlyBadgeKind.Tinted -> Box(
                Modifier.then(if (touchHeight != null) Modifier.heightIn(min = touchHeight.dp) else Modifier).then(m),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier
                        .heightIn(min = (if (compact) SwiftlyChipTheme.badgeCompactHeight else if (tv) SwiftlyChipTheme.tvBadgeHeight else 0f).dp)
                        .clip(smoothRoundedShape(SwiftlyTokens.Radius.small.dp))
                        .background(fill ?: swiftlyTintedFill(tint))
                        .padding(
                            horizontal = (if (compact) SwiftlyChipTheme.badgeCompactPadH else if (tv) SwiftlyChipTheme.tvBadgePadH else SwiftlyChipTheme.badgePadH).dp,
                            vertical = (if (compact || tv) 0f else SwiftlyChipTheme.badgePadV).dp,
                        ),
                    contentAlignment = Alignment.Center,
                ) { CompositionLocalProvider(LocalContentColor provides tint, content = content) }
            }
            SwiftlyBadgeKind.Quiet -> Box(
                m.heightIn(min = SwiftlyChipTheme.badgeCompactHeight.dp).clip(CircleShape)
                    .background(fill ?: SwiftlyTokens.Colors.surfaceControl.color).padding(horizontal = SwiftlyChipTheme.quietPadH.dp),
                contentAlignment = Alignment.Center,
            ) { CompositionLocalProvider(LocalContentColor provides tint, content = content) }
            SwiftlyBadgeKind.Counter -> {
                val min = if (compact) 0f else if (tv) SwiftlyChipTheme.counterTvMin else SwiftlyChipTheme.counterMinWidth
                Box(
                    m.sizeIn(minWidth = min.dp, minHeight = min.dp).clip(CircleShape)
                        .background(fill ?: SwiftlyTokens.Colors.accentSelection.color)
                        .padding(horizontal = SwiftlyChipTheme.counterPadH.dp, vertical = SwiftlyChipTheme.counterPadV.dp),
                    contentAlignment = Alignment.Center,
                ) { CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textOnAccent.color, content = content) }
            }
            SwiftlyBadgeKind.Glass -> Box(
                m.clip(CircleShape).background(SwiftlyTokens.Colors.scrimMenu.color)
                    .padding(
                        horizontal = (if (tv) SwiftlyChipTheme.glassTvPadH else SwiftlyChipTheme.glassPadH).dp,
                        vertical = (if (tv) SwiftlyChipTheme.glassTvPadV else SwiftlyChipTheme.glassPadV).dp,
                    ),
                contentAlignment = Alignment.Center,
            ) { CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color, content = content) }
            SwiftlyBadgeKind.Plate -> {
                val markPad = if (tv) SwiftlyChipTheme.tvPlateMarkPad else SwiftlyChipTheme.plateMarkPad
                val sidePad = if (tv) SwiftlyChipTheme.tvPlatePadH else SwiftlyChipTheme.platePadH
                Box(
                    m.heightIn(min = (if (markLeading) (if (tv) SwiftlyChipTheme.tvPlateMarkHeight else SwiftlyChipTheme.plateHeight)
                        else (if (tv) SwiftlyChipTheme.tvPlateHeight else SwiftlyChipTheme.plateHeight)).dp)
                        .clip(CircleShape)
                        .background(fill ?: (if (tv) SwiftlyTokens.Colors.surfaceControl else SwiftlyTokens.Colors.surfaceGroup).color)
                        .padding(start = (if (markLeading) markPad else sidePad).dp, end = sidePad.dp, top = (if (markLeading) markPad else 0f).dp, bottom = (if (markLeading) markPad else 0f).dp),
                    contentAlignment = Alignment.CenterStart,
                ) { content() }
            }
        }
    }
}

/** A badge that says one thing: an optional icon, the word, an optional trailing icon (a menu's chevron). */
@Composable
fun SwiftlyBadge(
    kind: SwiftlyBadgeKind,
    text: String,
    modifier: Modifier = Modifier,
    icon: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    device: SwiftlyDevice = SwiftlyDevice.current,
    tint: Color = SwiftlyTokens.Colors.textSecondary.color,
    fill: Color? = null,
    compact: Boolean = false,
    uppercase: Boolean = false,
    touchHeight: Float? = null,
) {
    SwiftlyBadge(kind, modifier, device, tint, fill, compact, touchHeight) {
        SwiftlyBadgeLabel(kind, text, icon, trailing, device, compact, uppercase)
    }
}

object SwiftlyBadgeRules {
    fun token(kind: SwiftlyBadgeKind, device: SwiftlyDevice, compact: Boolean, uppercase: Boolean): TypeToken = when (kind) {
        SwiftlyBadgeKind.Tinted ->
            if (device == SwiftlyDevice.Tv) (if (uppercase) SwiftlyChipTheme.tvBadgeLabel else SwiftlyChipTheme.tvLabel)
            else if (compact) SwiftlyTokens.TypeScale.captionStrong else SwiftlyTokens.TypeScale.labelTile
        SwiftlyBadgeKind.Quiet -> SwiftlyTokens.TypeScale.captionMedium
        SwiftlyBadgeKind.Counter ->
            if (compact) SwiftlyTokens.TypeScale.labelMicroTitle
            else if (device == SwiftlyDevice.Tv) SwiftlyChipTheme.tvLabel else SwiftlyTokens.TypeScale.labelIndex
        SwiftlyBadgeKind.Glass -> if (device == SwiftlyDevice.Tv) SwiftlyChipTheme.tvLabel else SwiftlyTokens.TypeScale.labelTile
        SwiftlyBadgeKind.Plate -> SwiftlyTokens.TypeScale.labelGroup
    }
}

/** The word (and icons) inside a badge: the type follows the kind and the device; counts and times keep digits of one width. */
@Composable
fun SwiftlyBadgeLabel(
    kind: SwiftlyBadgeKind,
    text: String,
    icon: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    device: SwiftlyDevice = SwiftlyDevice.current,
    compact: Boolean = false,
    uppercase: Boolean = false,
) {
    val token = SwiftlyBadgeRules.token(kind, device, compact, uppercase)
    Row(
        horizontalArrangement = Arrangement.spacedBy((if (device == SwiftlyDevice.Tv) SwiftlyChipTheme.tvGap else SwiftlyChipTheme.iconGap).dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ProvidePartText(token, digits = kind == SwiftlyBadgeKind.Counter || kind == SwiftlyBadgeKind.Glass) {
            if (icon != null) icon()
            BasicText(
                if (uppercase) text.uppercase() else text, Modifier,
                LocalTextStyle.current.copy(color = LocalContentColor.current), maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        if (trailing != null) ProvidePartText(SwiftlyTokens.TypeScale.labelIndex) { trailing() }
    }
}

// MARK: TV: a capsule that opens something, a device badge, a top tab

/**
 * A chip that opens a panel or leads to a page: the label plus a quiet leading symbol or trailing arrow. While its panel is open
 * ([active]) it stays painted like focus. Focus is the calm lift (scale) and the focus fill, no ring.
 */
@Composable
fun SwiftlyCapsuleTV(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    active: Boolean = false,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
) {
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val reduce = LocalReduceMotion.current
    val on = focused || active
    val scale by animateFloatAsState(
        if (pressed && !reduce) SwiftlyPartsTheme.tvPressedScale else if (on) SwiftlyPartsTheme.focusScale else 1f,
        motion(SwiftlyMotion.Role.Focus), label = "capsuleTv",
    )
    val color = if (on) SwiftlyTokens.Colors.surfaceBase.color else SwiftlyTokens.Colors.textOnGlass.color
    Row(
        modifier.graphicsLayer { scaleX = scale; scaleY = scale }
            // The iPhone's own filter glass at rest (`.chip`), white only on focus.
            .then(if (on) Modifier.clip(CircleShape).background(SwiftlyTokens.Colors.stateFocusFill.color) else Modifier.swiftlyGlass(SwiftlyGlass.Level.Chip, CircleShape))
            .clickable(interactionSource = interactionSource, indication = null, role = Role.Button, onClick = onClick)
            .height(SwiftlyChipTheme.tvHeight.dp).padding(horizontal = SwiftlyChipTheme.tvPadding.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyChipTheme.tvGap.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides color) {
            if (leading != null) ProvidePartText(SwiftlyChipTheme.tvIconLabel) { Box(Modifier.alpha(SwiftlyChipTheme.tvSecondaryIcon)) { leading() } }
            ProvidePartText(SwiftlyChipTheme.tvLabel) {
                BasicText(text, Modifier, LocalTextStyle.current.copy(color = color), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (leading == null && trailing != null) ProvidePartText(SwiftlyChipTheme.tvIconLabel) { Box(Modifier.alpha(SwiftlyChipTheme.tvSecondaryIcon)) { trailing() } }
        }
    }
}

/** A thin vertical divider between a choice and its settings in a chip row. */
@Composable
fun SwiftlyChipDividerTV(modifier: Modifier = Modifier) {
    Box(modifier.width((SwiftlyPartsTheme.tabHairline * 2).dp).height(SwiftlyTokens.TV.Spacing.lg.dp).background(SwiftlyTokens.Colors.borderHairline.color))
}

/**
 * A badge that is a button (a device, a profile chip): quiet surface with a hairline at rest, the focus fill on focus.
 * [otherDevice] tints it with the accent (it plays elsewhere) and drops the hairline.
 */
@Composable
fun SwiftlyBadgeButtonTV(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    otherDevice: Boolean = false,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    content: @Composable () -> Unit,
) {
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(if (focused) SwiftlyChipTheme.tvFocusWide else 1f, motion(SwiftlyMotion.Role.Focus), label = "badgeTv")
    val color = if (focused) SwiftlyTokens.Colors.surfaceBase.color
        else if (otherDevice) SwiftlyTokens.Colors.accentSelection.color else SwiftlyTokens.Colors.textPrimary.color
    val fill = when {
        focused -> SwiftlyTokens.Colors.stateFocusFill.color
        otherDevice -> SwiftlyTokens.Colors.accentSelection.color.copy(alpha = SwiftlyChipTheme.tvOtherTint).compositeOver(SwiftlyTokens.Colors.surfaceBase.color)
        else -> SwiftlyTokens.Colors.surfaceRaised.color
    }
    Box(
        modifier.graphicsLayer { scaleX = scale; scaleY = scale }.clip(CircleShape).background(fill)
            .then(if (focused || otherDevice) Modifier else Modifier.border(SwiftlyTokens.Size.edgeHairline.dp, SwiftlyTokens.Colors.borderEdge.color, CircleShape))
            .clickable(interactionSource = interactionSource, indication = null, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { CompositionLocalProvider(LocalContentColor provides color, content = content) }
}

/**
 * A tab of the TV top bar: three states (resting, open, focused). The open tab carries an accent line; focus is the focus fill with
 * dark text and the lift, and the line gives way to it.
 */
@Composable
fun SwiftlyTopTabTV(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
) {
    val focused by interactionSource.collectIsFocusedAsState()
    val scale by animateFloatAsState(if (focused) SwiftlyPartsTheme.focusScale else 1f, motion(SwiftlyMotion.Role.Focus), label = "topTabTv")
    // The open tab's name is pure white on its glass; the others rest in the quiet text colour.
    val color = if (focused) SwiftlyTokens.Colors.surfaceBase.color
        else (if (selected) SwiftlyTokens.Colors.textOnGlass else SwiftlyTokens.Colors.textSecondary).color
    // The iPad sidebar row's radius (8): tvOS takes it at the type step (16 pt), which is 8 dp on Android TV.
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.small.dp)
    Box(
        modifier.graphicsLayer { scaleX = scale; scaleY = scale }
            // The open tab rests on the one glass with its rim, the same material as the filter chips under it.
            .then(if (focused) Modifier.clip(shape).background(SwiftlyTokens.Colors.stateFocusFill.color)
                  else if (selected) Modifier.swiftlyGlass(SwiftlyGlass.Level.Chip, shape) else Modifier.clip(shape))
            .semantics { this.selected = selected }
            .clickable(interactionSource = interactionSource, indication = null, role = Role.Tab, onClick = onClick)
            .height(SwiftlyChipTheme.tvTabHeight.dp).padding(horizontal = SwiftlyChipTheme.tvTabPadding.dp),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(text, Modifier, partText(SwiftlyChipTheme.tvTabLabel).copy(color = color), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
