// Twin of Parts/Button.swift: one button family (play, primary, secondary, icon, quiet, icon column) plus the action row, the
// dim and wash press looks. "We change all play buttons like so" means one edit here.
//
// iOS -> Android: SwiftUI's `ButtonStyle` is a spec ([SwiftlyButtonStyle]) that [SwiftlyButtonSurface] draws around any label,
// and [SwiftlyButton] is the title/glyph wrapper. Glyphs are composable slots (the app draws its icons), tinted through
// `LocalContentColor`; the icon size comes in `LocalSwiftlyGlyphSize`. Press = down instant, release `Role.Press`. The pointer's
// hover works the same (Chromebook, desktop windowing); the iOS-only `Mac` press look keeps its name.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.R
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.border
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.isSpecified
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.Constraints
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.animateToneAsState
import de.paulherter.swiftly.design.justReleased
import de.paulherter.swiftly.design.motion

/** What the button is for. */
enum class SwiftlyButtonMode {
    /** The one start button of a page: the white fill with the play glyph in front of the label. */
    Play,
    /** The one main action of a sheet or form: the white fill, the label alone. */
    Primary,
    /** A second action: grey surface, radius.control. */
    Secondary,
    /** A glyph without a word: grey disc, or no surface at all (`filled = false`) in bars and headers. */
    Icon,
    /** A text link in the flow: no surface, quiet label. */
    Quiet,
    /** One field of the action row under the play button: a glyph over a small word, no surface, equal width. */
    IconColumn,
}

/** How big. `null` in the style means the platform's own size ([platform]). */
enum class SwiftlyButtonSize {
    Compact, Regular, Large;

    companion object {
        /** The same height on every device (compact stays for bars and dense rows, asked for by name). */
        val platform = Regular
    }
}

/** The colours that follow the app's look. The defaults are the design tokens. */
data class SwiftlyButtonLook(
    val labelOnFill: Color = SwiftlyTokens.Colors.textOnAccent.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val lockedFill: Color = SwiftlyTokens.Colors.surfaceControl.color,
    /** The grey surface of secondary and icon buttons; one step up on a panel that is itself grey. */
    val surface: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val pressedSurface: Color = SwiftlyTokens.Colors.surfacePressed.color,
) {
    companion object { val tokens = SwiftlyButtonLook() }
}

/** The Apple TV / Android TV mode of the button: the label alone (or a glyph alone), at the TV height. */
data class SwiftlyButtonTV(
    /** Without a label, only a glyph: square instead of wide. */
    val onlySymbol: Boolean = false,
    val height: Float = SwiftlyTokens.TV.Size.primaryHeight,
    /** A glyph button that is "on" (watchlist): kept for the page, the drawing stays the same as at rest. */
    val active: Boolean = false,
)

/** The size of the glyph in an icon button / icon column, set by [SwiftlyButtonSurface] (pt). */
val LocalSwiftlyGlyphSize = staticCompositionLocalOf { SwiftlyPartsTheme.iconGlyph }

data class SwiftlyButtonStyle(
    val mode: SwiftlyButtonMode,
    val size: SwiftlyButtonSize? = null,
    /** Full width of the row, or only as wide as the label. */
    val stretches: Boolean = true,
    /** Spinner instead of the label; the button stops taking taps. */
    val loading: Boolean = false,
    /** Share already watched, 0..1, a thin line inside the bottom edge (play and primary). `null` draws nothing. */
    val progress: Float? = null,
    /** The label (or glyph) in the accent: a second route (secondary), "on" (icon). */
    val tinted: Boolean = false,
    /** Icon mode only: the grey disc, or no surface. */
    val filled: Boolean = true,
    /** Icon mode: a menu hangs from the button, so it keeps the light surface while it is open. */
    val open: Boolean = false,
    /** Icon mode: a wider (or narrower) fixed width than the height. */
    val width: Float? = null,
    /** Replaces the play triangle of the play mode (a plus for a request). */
    val glyph: (@Composable () -> Unit)? = null,
    val look: SwiftlyButtonLook = SwiftlyButtonLook.tokens,
    /** The TV look: grey at rest, the white surface and a lift on focus, no ring. `null` is the touch/pointer look. */
    val tv: SwiftlyButtonTV? = null,
    /** A corner of the caller's choosing for two buttons that stand side by side and must match; `null` keeps the mode's. */
    val radius: Float? = null,
) {
    companion object {
        // Rules (pure, so a test can read them).
        fun height(mode: SwiftlyButtonMode, size: SwiftlyButtonSize): Float = when (mode) {
            SwiftlyButtonMode.Play, SwiftlyButtonMode.Primary -> when (size) {
                SwiftlyButtonSize.Compact -> SwiftlyTokens.Size.controlHeight
                SwiftlyButtonSize.Regular -> SwiftlyTokens.Size.primaryHeight
                SwiftlyButtonSize.Large -> SwiftlyPartsTheme.buttonLarge
            }
            SwiftlyButtonMode.Icon -> when (size) {
                SwiftlyButtonSize.Compact -> SwiftlyTokens.Size.segment
                SwiftlyButtonSize.Regular -> SwiftlyTokens.Size.controlHeight
                SwiftlyButtonSize.Large -> SwiftlyTokens.Size.primaryHeight
            }
            SwiftlyButtonMode.Secondary, SwiftlyButtonMode.Quiet -> when (size) {
                SwiftlyButtonSize.Compact -> SwiftlyTokens.Size.segment
                SwiftlyButtonSize.Regular -> SwiftlyTokens.Size.controlHeight
                SwiftlyButtonSize.Large -> SwiftlyTokens.Size.primaryHeight
            }
            SwiftlyButtonMode.IconColumn -> SwiftlyPartsTheme.columnHeight
        }

        fun radius(mode: SwiftlyButtonMode, stretches: Boolean): Float = when (mode) {
            SwiftlyButtonMode.Play, SwiftlyButtonMode.Primary -> SwiftlyTokens.Radius.button
            SwiftlyButtonMode.Secondary -> SwiftlyCorner.control
            SwiftlyButtonMode.Icon -> if (stretches) SwiftlyTokens.Radius.button else SwiftlyTokens.Radius.pill
            SwiftlyButtonMode.Quiet -> SwiftlyTokens.Radius.small
            SwiftlyButtonMode.IconColumn -> SwiftlyTokens.Radius.button
        }

        fun label(mode: SwiftlyButtonMode, size: SwiftlyButtonSize): TypeToken = when (mode) {
            SwiftlyButtonMode.Play, SwiftlyButtonMode.Primary ->
                if (size == SwiftlyButtonSize.Compact) SwiftlyTokens.TypeScale.labelButton else SwiftlyTokens.TypeScale.labelPrimary
            SwiftlyButtonMode.Secondary, SwiftlyButtonMode.Icon -> SwiftlyTokens.TypeScale.labelButton
            SwiftlyButtonMode.Quiet -> SwiftlyTokens.TypeScale.labelLink
            SwiftlyButtonMode.IconColumn -> SwiftlyTokens.TypeScale.captionMedium
        }

        fun horizontalPadding(mode: SwiftlyButtonMode): Float = when (mode) {
            SwiftlyButtonMode.Play, SwiftlyButtonMode.Primary -> SwiftlyTokens.Spacing.pageWide
            SwiftlyButtonMode.Secondary -> SwiftlyTokens.Spacing.xl
            SwiftlyButtonMode.Quiet -> SwiftlyTokens.Spacing.md
            SwiftlyButtonMode.Icon, SwiftlyButtonMode.IconColumn -> 0f
        }

        /** Every shaped button, the action row's fields included, gives under the finger by the same amount. */
        fun scale(pressed: Boolean): Float = if (pressed) SwiftlyTokens.State.pressedScale else 1f

        fun shownProgress(value: Float?, enabled: Boolean): Float? {
            if (!enabled || value == null || value <= 0f) return null
            return minOf(value, 1f)
        }

        /** How see-through the white fill is: pressed dims it, hover on a pointer takes a little off. */
        fun fillOpacity(pressed: Boolean, hovering: Boolean): Float {
            if (pressed) return SwiftlyTokens.State.pressedPrimary
            return if (hovering) SwiftlyPartsTheme.hoverFill else 1f
        }

        /** The whole button's opacity: a disabled grey or text button fades (the white one falls back to the locked fill). */
        fun wholeOpacity(mode: SwiftlyButtonMode, enabled: Boolean, pressed: Boolean): Float {
            if (!enabled) return if (mode == SwiftlyButtonMode.Play || mode == SwiftlyButtonMode.Primary) 1f else SwiftlyTokens.State.disabledOpacity
            return if (mode == SwiftlyButtonMode.Quiet && pressed) SwiftlyTokens.State.pressedDim else 1f
        }

        /** The label's own opacity: an action-row field dims only its glyph and word when pressed, its surface stays. */
        fun labelOpacity(mode: SwiftlyButtonMode, pressed: Boolean, loading: Boolean): Float {
            if (loading) return 0f
            return if (mode == SwiftlyButtonMode.IconColumn && pressed) SwiftlyTokens.State.pressedDim else 1f
        }
    }
}

// MARK: shared press helpers of the parts

internal fun Color.times(opacity: Float): Color = copy(alpha = alpha * opacity)

/** The press scale: down at once, back with `Role.Press`; none under Reduce Motion (colour and opacity feedback stay). */
@Composable
internal fun partPressScale(pressed: Boolean, scale: Float): Float = partPressScaleState(pressed, scale).value

/** The same as a state, for a caller that reads it while drawing. */
@Composable
private fun partPressScaleState(pressed: Boolean, scale: Float): androidx.compose.runtime.State<Float> {
    val reduce = LocalReduceMotion.current
    return animateFloatAsState(
        if (pressed && !reduce) scale else 1f,
        SwiftlyMotion.spec(if (pressed) SwiftlyMotion.Role.Instant else SwiftlyMotion.Role.Press, reduceMotion = reduce, visibilityThreshold = SwiftlyMotion.ScaleThreshold),
        label = "partPress",
    )
}

/** A label line of the parts: reads the text style and colour the surface provides; shrinks to 0.8 before it cuts. */
@Composable
internal fun PartLabel(text: String, modifier: Modifier = Modifier, minScale: Float = 0.8f, maxLines: Int = 1) {
    val style = LocalTextStyle.current
    val size = style.fontSize
    BasicText(
        text, modifier, style.copy(color = LocalContentColor.current), maxLines = maxLines, overflow = TextOverflow.Ellipsis,
        autoSize = if (minScale < 1f && size.isSp) TextAutoSize.StepBased(minFontSize = size * minScale, maxFontSize = size, stepSize = size * 0.02f) else null,
    )
}

// MARK: Drawing

/**
 * The button's body around any label: surface, hover and press tone, progress line, spinner, focus. [content] is the label
 * (text in the mode's type, or a glyph at [LocalSwiftlyGlyphSize]), coloured through `LocalContentColor`.
 */
@Composable
fun SwiftlyButtonSurface(
    style: SwiftlyButtonStyle,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    description: String? = null,
    selected: Boolean = false,
    content: @Composable () -> Unit,
) {
    if (style.tv != null) {
        SwiftlyTVButtonBody(style, onClick, modifier, enabled, interactionSource, description, content)
        return
    }
    SwiftlyFixedHeightType {
        val mode = style.mode
        val buttonSize = style.size ?: SwiftlyButtonSize.platform
        val look = style.look
        val pressedRaw by interactionSource.collectIsPressedAsState()
        val hoveredRaw by interactionSource.collectIsHoveredAsState()
        val focused by interactionSource.collectIsFocusedAsState()
        val pressed = pressedRaw && enabled && !style.loading
        val hovering = hoveredRaw && enabled
        val whiteFilled = mode == SwiftlyButtonMode.Play || mode == SwiftlyButtonMode.Primary
        val device = SwiftlyDevice.current

        val labelColor = when {
            whiteFilled -> if (enabled) look.labelOnFill else SwiftlyTokens.Colors.textTertiary.color
            mode == SwiftlyButtonMode.Quiet -> if (style.tinted) look.accent else SwiftlyTokens.Colors.textSecondary.color
            else -> if (style.tinted) look.accent else SwiftlyTokens.Colors.textPrimary.color
        }
        val surfaceColor = when (mode) {
            SwiftlyButtonMode.Play, SwiftlyButtonMode.Primary ->
                if (enabled) SwiftlyPartsTheme.buttonFill.times(SwiftlyButtonStyle.fillOpacity(pressed, hovering)) else look.lockedFill
            SwiftlyButtonMode.Secondary, SwiftlyButtonMode.Icon ->
                if (mode == SwiftlyButtonMode.Icon && !style.filled) {
                    if (pressed || style.open) SwiftlyTokens.Colors.surfaceFocus.color
                    else if (hovering) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent
                } else if (pressed) look.pressedSurface else look.surface
            SwiftlyButtonMode.Quiet -> if (hovering) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent
            SwiftlyButtonMode.IconColumn ->
                if (style.open) SwiftlyTokens.Colors.surfaceFocus.color
                else if (hovering) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent
        }
        val hoverTone = if (hovering && !pressed && (mode == SwiftlyButtonMode.Secondary || (mode == SwiftlyButtonMode.Icon && style.filled)))
            SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent
        val shape = smoothRoundedShape((style.radius ?: SwiftlyButtonStyle.radius(mode, style.stretches)).dp)
        val height = SwiftlyButtonStyle.height(mode, buttonSize)
        val isIcon = mode == SwiftlyButtonMode.Icon

        // Down at once, back with the press role together with the scale; a pointer's hover with `quick`.
        val released = justReleased(pressed)
        val surface by animateToneAsState(
            surfaceColor,
            when {
                pressed -> SwiftlyMotion.spec(SwiftlyMotion.Role.Instant)
                released -> motion(SwiftlyMotion.Role.Press)
                else -> motion(SwiftlyMotion.Role.Quick)
            },
            label = "buttonSurface",
        )
        val hoverShown by animateToneAsState(hoverTone, motion(SwiftlyMotion.Role.Quick), label = "buttonHover")
        val dimming by animateAlphaAsState(
            if (pressedRaw) 1f else 0f, if (pressedRaw) SwiftlyMotion.spec(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press),
            LocalReduceMotion.current, label = "buttonDim",
        )
        fun dimmed(opacity: (Boolean) -> Float): Float = opacity(false) + (opacity(true) - opacity(false)) * dimming
        val scale = partPressScale(pressed, SwiftlyButtonStyle.scale(true)) * (if (device == SwiftlyDevice.Tv && focused) SwiftlyPartsTheme.focusScale else 1f)
        val shown = if (whiteFilled) SwiftlyButtonStyle.shownProgress(style.progress, enabled) else null
        val token = SwiftlyButtonStyle.label(mode, buttonSize)
        val textStyle = if (mode == SwiftlyButtonMode.Icon || mode == SwiftlyButtonMode.IconColumn) LocalTextStyle.current else partText(token)
        val glyphSize = when (buttonSize) {
            SwiftlyButtonSize.Compact -> SwiftlyPartsTheme.iconGlyphSmall
            SwiftlyButtonSize.Regular -> SwiftlyPartsTheme.iconGlyph
            SwiftlyButtonSize.Large -> SwiftlyPartsTheme.iconGlyphLarge
        }
        val widthMod = when {
            isIcon && !style.stretches -> Modifier.width((style.width ?: height).dp)
            style.stretches -> Modifier.fillMaxWidth()
            else -> Modifier.padding(horizontal = SwiftlyButtonStyle.horizontalPadding(mode).dp)
        }
        // The play button never stretches across a big screen: from TV on it takes at most `wideButtonShare` of the row.
        val capped = if (mode == SwiftlyButtonMode.Play && style.stretches && device == SwiftlyDevice.Tv)
            Modifier.swiftlyShareCap(SwiftlyPartsTheme.wideButtonShare) else Modifier
        val interactive = Modifier
            .then(capped)
            .graphicsLayer {
                scaleX = scale; scaleY = scale
                alpha = dimmed { SwiftlyButtonStyle.wholeOpacity(mode, enabled, it) }
            }
            .clip(shape)
            .drawBehind {
                drawRect(surface)
                drawRect(hoverShown)
                if (shown != null) {
                    val line = SwiftlyTokens.Size.buttonProgress.dp.toPx()
                    drawRect(SwiftlyPartsTheme.progressTrackOnFill, Offset(0f, size.height - line), Size(size.width, line))
                    drawRect(look.accent, Offset(0f, size.height - line), Size(size.width * shown, line))
                }
            }
            .then(
                if (device == SwiftlyDevice.Tv && focused)
                    Modifier.border(SwiftlyTokens.State.focusRing.dp, look.accent, shape) else Modifier,
            )
            .semantics(mergeDescendants = true) {
                if (description != null) contentDescription = description
                this.selected = selected
            }
            .clickable(interactionSource = interactionSource, indication = null, enabled = enabled && !style.loading, role = Role.Button, onClick = onClick)
            .then(widthMod)
            .heightIn(min = height.dp)
            .then(modifier)

        Box(interactive, contentAlignment = Alignment.Center) {
            CompositionLocalProvider(
                LocalContentColor provides labelColor,
                LocalTextStyle provides textStyle,
                LocalSwiftlyGlyphSize provides glyphSize,
            ) {
                Box(Modifier.graphicsLayer { alpha = dimmed { SwiftlyButtonStyle.labelOpacity(mode, it && enabled, style.loading) } }) { content() }
            }
            if (style.loading) {
                SwiftlySpinner(
                    color = if (whiteFilled) look.labelOnFill else SwiftlyTokens.Colors.textSecondary.color,
                    diameter = if (isIcon) SwiftlyPartsTheme.spinnerSmall else SwiftlyPartsTheme.spinner,
                )
            }
        }
    }
}

/** Grey surface at rest, white when focused (label turns to the page colour), lifts by growth and a faint shadow. */
@Composable
private fun SwiftlyTVButtonBody(
    style: SwiftlyButtonStyle, onClick: () -> Unit, modifier: Modifier, enabled: Boolean,
    interactionSource: MutableInteractionSource, description: String?, content: @Composable () -> Unit,
) {
    val tv = style.tv!!
    val focused by interactionSource.collectIsFocusedAsState()
    val pressed by interactionSource.collectIsPressedAsState()
    val reduce = LocalReduceMotion.current
    val standard = tv.height >= SwiftlyTokens.TV.Size.primaryHeight
    val foreground = when {
        !enabled -> SwiftlyTokens.Colors.textTertiary.color
        focused -> SwiftlyTokens.Colors.surfaceBase.color
        // An "on" glyph button shows it in the accent at rest, as the action row of the iPad does.
        else -> if (tv.active) style.look.accent else SwiftlyTokens.Colors.textPrimary.color
    }
    val surface = when {
        !enabled -> SwiftlyTokens.Colors.surfaceControl.color
        focused -> SwiftlyTokens.Colors.baseWhite.color
        else -> if (tv.onlySymbol && !standard) Color.Transparent else SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyPartsTheme.tvButtonRest)
    }
    val shape = smoothRoundedShape(SwiftlyTokens.TV.Radius.control.dp)
    val shown = SwiftlyButtonStyle.shownProgress(style.progress, enabled)
    val target = if (pressed && !reduce) SwiftlyPartsTheme.tvPressedScale else if (focused) SwiftlyPartsTheme.tvButtonFocusScale else 1f
    val scale by animateFloatAsState(target, motion(SwiftlyMotion.Role.Focus), label = "tvButtonScale")
    val horizontal = if (tv.onlySymbol) 0f else if (standard) SwiftlyTokens.TV.Spacing.sheetInset else SwiftlyTokens.TV.Spacing.tabPadH
    Box(
        modifier
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .then(if (tv.onlySymbol) Modifier.width(tv.height.dp) else Modifier)
            .height(tv.height.dp)
            .clip(shape)
            .drawBehind {
                drawRect(surface)
                if (shown != null) {
                    val line = SwiftlyTokens.Size.buttonProgress.dp.toPx()
                    drawRect(SwiftlyPartsTheme.progressTrackOnFill, Offset(0f, size.height - line), Size(size.width, line))
                    drawRect(style.look.accent, Offset(0f, size.height - line), Size(size.width * shown, line))
                }
            }
            .semantics(mergeDescendants = true) { if (description != null) contentDescription = description }
            .clickable(interactionSource = interactionSource, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = horizontal.dp),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides foreground, LocalTextStyle provides partText(SwiftlyPartsTheme.tvButtonLabel)) { content() }
    }
}

/**
 * The app's own play icon in the label colour (`LocalContentColor`), [SwiftlyPartsTheme.playGlyph] tall as drawn and framed by
 * its drawn edges, so the gap to the label is the gap one sees. The drawable lies in this module: there is no stand-in.
 */
@Composable
fun SwiftlyPlayGlyph(modifier: Modifier = Modifier) {
    val box = SwiftlyPartsTheme.playGlyph / PlayInk.HEIGHT
    Box(modifier.size((box * PlayInk.WIDTH).dp, SwiftlyPartsTheme.playGlyph.dp), contentAlignment = Alignment.Center) {
        Image(
            painterResource(R.drawable.ic_play_fill), contentDescription = null, colorFilter = ColorFilter.tint(LocalContentColor.current),
            modifier = Modifier.absoluteOffset(x = (-box * PlayInk.SHIFT).dp).requiredSize(box.dp),
        )
    }
}

/** The drawn shape of `ic_play_fill` as shares of its 24 unit box: height, width, and how far its middle sits right of the box's. */
private object PlayInk {
    const val HEIGHT = 19.96f / 24f
    const val WIDTH = 17.9f / 24f
    const val SHIFT = 1f / 24f
}

// MARK: The composable that wraps a button (title, glyph, accessibility in one place)

/**
 * A button with the family's style: a title, a glyph, or both. The accessibility label is the title.
 * [caption]: icon mode, a small word under the glyph; icon column: the word under the glyph. [columnGlyph]: an action-row field
 * whose glyph is a composable of its own (a progress ring in place of the arrow).
 */
@Composable
fun SwiftlyButton(
    title: String,
    style: SwiftlyButtonStyle,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    glyph: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    caption: String? = null,
    selected: Boolean = false,
    enabled: Boolean = true,
    columnGlyph: (@Composable () -> Unit)? = null,
) {
    val accessibilitySize = LocalDensity.current.fontScale >= 1.5f
    val tint = when {
        style.mode == SwiftlyButtonMode.IconColumn && selected -> style.look.accent
        else -> Color.Unspecified
    }
    SwiftlyButtonSurface(style, onClick, modifier, enabled, description = title, selected = selected) {
        when {
            style.mode == SwiftlyButtonMode.IconColumn -> Column(
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.columnGap.dp),
            ) {
                val g = columnGlyph ?: glyph
                val sizeDp = LocalSwiftlyGlyphSize.current.dp * LocalDensity.current.fontScale
                if (g != null) Box(Modifier.size(sizeDp), contentAlignment = Alignment.Center) {
                    CompositionLocalProvider(LocalContentColor provides if (tint.isSpecified) tint else LocalContentColor.current) { g() }
                }
                if (caption != null) {
                    CompositionLocalProvider(
                        LocalContentColor provides SwiftlyTokens.Colors.textTertiary.color,
                        LocalTextStyle provides partText(SwiftlyTokens.TypeScale.captionMedium),
                    ) { PartLabel(caption, minScale = if (accessibilitySize) 1f else 0.8f, maxLines = if (accessibilitySize) Int.MAX_VALUE else 1) }
                }
            }
            style.mode == SwiftlyButtonMode.Icon && glyph != null ->
                if (caption != null) Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.xs / 2).dp)) {
                    glyph()
                    CompositionLocalProvider(LocalTextStyle provides partText(SwiftlyTokens.TypeScale.labelTile)) { PartLabel(caption) }
                } else glyph()
            style.mode == SwiftlyButtonMode.Play -> Row(
                horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.playGlyphGap.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                if (style.glyph != null) style.glyph.invoke() else SwiftlyPlayGlyph()
                PartLabel(title)
                trailing?.invoke()
            }
            else -> Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
                if (glyph != null) glyph()
                if (style.mode != SwiftlyButtonMode.Icon) PartLabel(title)
                trailing?.invoke()
            }
        }
    }
}

/** Lays its one child out at [share] of the offered width (the play button on a wide screen); height as the child needs. */
fun Modifier.swiftlyShareCap(share: Float): Modifier = layout { measurable, c ->
    val max = if (c.hasBoundedWidth) (c.maxWidth * share).toInt() else Constraints.Infinity
    val p = measurable.measure(Constraints(minWidth = 0, maxWidth = max, minHeight = c.minHeight, maxHeight = c.maxHeight))
    layout(p.width, p.height) { p.place(0, 0) }
}

/** The action row under the play button: its fields share the width equally, `columnGap` apart. */
@Composable
fun SwiftlyActionRow(modifier: Modifier = Modifier, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.columnGap.dp), content = content)
}

/** The action row of a movie or series page: Merken, Gesehen, Laden, Mehr, as `IconColumn` buttons. */
class SwiftlyTitleActionField(
    val glyph: @Composable () -> Unit,
    val title: String,
    val caption: String,
    val selected: Boolean = false,
    val open: Boolean = false,
    /** Spoken after the label (TalkBack), e.g. the download state; empty says nothing. */
    val value: String = "",
    /** What the page hangs on the button (the anchor of the menu). */
    val decorate: (Modifier) -> Modifier = { it },
    val action: () -> Unit,
)

/** `style(selected, open)` gives the app's look for one field. At large text sizes [across] of them stand side by side. */
@Composable
fun SwiftlyTitleActionRow(fields: List<SwiftlyTitleActionField>, style: (Boolean, Boolean) -> SwiftlyButtonStyle, modifier: Modifier = Modifier, across: Int = 2) {
    val accessibilitySize = LocalDensity.current.fontScale >= 1.5f
    @Composable
    fun field(f: SwiftlyTitleActionField, m: Modifier) {
        SwiftlyButton(
            f.title, style(f.selected, f.open), f.action, f.decorate(m.semantics { if (f.value.isNotEmpty()) stateDescription = f.value }),
            caption = f.caption, selected = f.selected, columnGlyph = f.glyph,
        )
    }
    if (accessibilitySize) {
        val gap = SwiftlyPartsTheme.columnGap.dp
        Column(modifier, verticalArrangement = Arrangement.spacedBy(gap)) {
            fields.chunked(across).forEach { pair ->
                Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(gap)) {
                    pair.forEach { field(it, Modifier.weight(1f).fillMaxHeight()) }
                }
            }
        }
    } else {
        SwiftlyActionRow(modifier) { fields.forEach { field(it, Modifier.weight(1f).fillMaxHeight()) } }
    }
}

/**
 * The Mac's press look for a row whose whole label is one button: the content dims briefly instead of getting a fill behind it.
 * While the keyboard drives ([markShown]), the focused button shows the quiet hover surface (TalkBack/keyboard users see where
 * they are).
 */
@Composable
fun Modifier.swiftlyDimPress(
    onClick: () -> Unit, markShown: Boolean = false, enabled: Boolean = true,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
): Modifier {
    val pressed by interactionSource.collectIsPressedAsState()
    val focusedRaw by interactionSource.collectIsFocusedAsState()
    val focused = focusedRaw && markShown
    val shape = smoothRoundedShape(SwiftlyCorner.control.dp)
    val dim by animateFloatAsState(
        if (pressed) SwiftlyPartsTheme.dimPressed else 1f,
        if (pressed) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), label = "dimPress",
    )
    return this
        .background(if (focused) SwiftlyTokens.Colors.surfaceHover.color else Color.Transparent, shape)
        .graphicsLayer { alpha = dim }
        .clickable(interactionSource = interactionSource, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
}

/** What a wash press does. */
enum class SwiftlyWashKind {
    /** Faint wash behind the label. */
    Wash,
    /** Label dims (text on artwork, a row that is tapped to select or play). */
    Dim,
    /** No feedback: the same label while a tap does nothing, so the view stays one view when it switches. */
    Still,
}

/**
 * Press feedback of a plain label that has no shape of its own (a list line, text on artwork): a faint wash of the text
 * colour, or the whole label dims on artwork. No scale. Feedback starts a short hold-off after touch-down
 * (`motion.pressHoldOff.response`), so a finger that starts a scroll does not flash the rows; the release runs out.
 */
@Composable
fun Modifier.swiftlyWashPress(
    onClick: () -> Unit, kind: SwiftlyWashKind = SwiftlyWashKind.Wash, enabled: Boolean = true,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
): Modifier = this
    .swiftlyWashFeedback(interactionSource, kind)
    .clickable(interactionSource = interactionSource, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)

/** What [swiftlyWashPress] shows, without the tap, for a caller that brings its own tap or long press on the same [interactionSource]. */
@Composable
fun Modifier.swiftlyWashFeedback(interactionSource: MutableInteractionSource, kind: SwiftlyWashKind = SwiftlyWashKind.Wash): Modifier {
    val pressed by interactionSource.collectIsPressedAsState()
    val hovering by interactionSource.collectIsHoveredAsState()
    var shown by remember { androidx.compose.runtime.mutableStateOf(false) }
    androidx.compose.runtime.LaunchedEffect(pressed, kind) {
        if (!pressed || kind == SwiftlyWashKind.Still) { shown = false; return@LaunchedEffect }
        // A pointer click never scrolls, so under a pointer the press shows at once.
        if (!hovering) kotlinx.coroutines.delay((SwiftlyTokens.Motion.pressHoldOff.response * 1000).toLong())
        shown = true
    }
    // The hover tone under a pointer, the stronger press tone on press (Button.swift, `wash`).
    val wash = animateFloatAsState(
        if (kind != SwiftlyWashKind.Wash) 0f
        else if (shown) SwiftlyPartsTheme.washPressed * SwiftlyPartsTheme.washPressStrength
        else if (hovering) SwiftlyPartsTheme.washPressed else 0f,
        SwiftlyMotion.spec(
            if (shown) SwiftlyMotion.Role.Instant else if (hovering) SwiftlyMotion.Role.Quick else SwiftlyMotion.Role.Press,
            reduceMotion = LocalReduceMotion.current && !shown, visibilityThreshold = SwiftlyMotion.ScaleThreshold,
        ),
        label = "wash",
    )
    val dim = animateFloatAsState(
        if (kind == SwiftlyWashKind.Dim && shown) SwiftlyPartsTheme.dimPressed else 1f,
        if (shown) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), label = "washDim",
    )
    // Rounded like every other surface: a wash was a hard rectangle with sharp corners.
    val shape = smoothRoundedShape(SwiftlyCorner.control.dp)
    val tone = SwiftlyTokens.Colors.textPrimary.color
    return this
        .drawBehind {
            if (wash.value > 0f) drawOutline(shape.createOutline(size, layoutDirection, this), tone.times(wash.value))
        }
        .then(if (kind == SwiftlyWashKind.Dim) Modifier.graphicsLayer { alpha = dim.value } else Modifier)
}

/** Press scale of a plain tappable (the `swiftlyPress` style): down at once, back with `Role.Press`, no scale under Reduce Motion. */
@Composable
internal fun Modifier.swiftlyPressable(
    interactionSource: MutableInteractionSource, pressedScale: Float, enabled: Boolean = true, role: Role = Role.Button, onClick: () -> Unit,
): Modifier {
    return this.swiftlyPressFeedback(interactionSource, pressedScale)
        .clickable(interactionSource = interactionSource, indication = null, enabled = enabled, role = role, onClick = onClick)
}

/**
 * What the `swiftlyPress` style shows, without the tap: the scale alone, no opacity. For a caller that brings its own tap or long
 * press on the same [interactionSource].
 */
@Composable
fun Modifier.swiftlyPressFeedback(interactionSource: MutableInteractionSource, pressedScale: Float = SwiftlyTokens.State.pressedScale): Modifier {
    val pressed by interactionSource.collectIsPressedAsState()
    val scale = partPressScaleState(pressed, pressedScale)
    return this.graphicsLayer { scaleX = scale.value; scaleY = scale.value }
}
