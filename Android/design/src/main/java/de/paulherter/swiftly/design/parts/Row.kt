// Twin of Parts/Row.swift: one row family. Icon column, title, second line, value, chevron, switch, check, press, hover, focus,
// locked and the hairline are written once; a place picks a mode and passes the colours that follow the user's look.
// Differs from iOS: the device class is `SwiftlyDevice` (Pad = phone metrics with the wide margin, Desktop = the Mac row, Tv = the
// ten-foot row) instead of a separate `SwiftlyRowSize`; icons are slots (`SwiftlyGlyphSlot`) and the look maps a name
// ("chevron.right", "checkmark", "heart.fill" ...) to one; `isEnabled` is the `enabled` parameter; VoiceOver's "named action" on the
// second line is a TalkBack custom action. The Apple TV settings styles (`SwiftlyRowTVStyle`, `SwiftlyPlainRowTV`) are not ported:
// Android TV adds them with D-pad focus; the row's own TV focus face (white surface, lift) is here.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.motion
import kotlin.math.max
import kotlin.math.min

/** What the row is for. */
enum class SwiftlyRowMode {
    /** Shows a value; nothing happens on a tap (a server version, a counter). With an action it behaves like `Action`. */
    Value,
    /** Opens a choice (a list, a menu, a sheet): the value that is set now and an arrow that says "more". */
    Choice,
    /** An on/off setting. The whole row switches, the switch is only the picture of the state. */
    Toggle,
    /** Does something here and now, no arrow (check connection, open a link, share a log). */
    Action,
    /** Opens another page: the arrow points forward (`external` turns it out of the app). */
    Navigation,
    /** An action that cannot be taken back (sign out, remove): the label in the warning colour. */
    Destructive,
    /** A line of a pick list: the check column is always reserved, the chosen entry carries the check. */
    ListEntry,
    /** A song, album, playlist or artist: a cover at the start, title, one quiet line, and a heart, a duration or nothing at the end. */
    Media,
}

/** What a media row stands for; it decides the shape of the cover. */
enum class SwiftlyRowMediaKind {
    Song, Album, Playlist, Artist;

    /** An artist's cover is round, everything else is square. */
    val isRound: Boolean get() = this == Artist
}

/** What a media row carries at its end. */
sealed interface SwiftlyRowAccessory {
    data object None : SwiftlyRowAccessory
    /** A tappable heart, filled when the item is liked. [label] is the spoken text of the button (the app's own string). */
    class Heart(val isOn: Boolean, val label: String, val toggle: () -> Unit) : SwiftlyRowAccessory
    /** A duration as text ("3:41"). */
    class Duration(val text: String) : SwiftlyRowAccessory
    /** A liked song keeps its length: the heart, then the duration. The order is fixed here, so no caller can differ. */
    class HeartAndDuration(val isOn: Boolean, val label: String, val toggle: () -> Unit, val duration: String) : SwiftlyRowAccessory
}

/** Size of the glyph in the icon column, for whoever builds the icon. */
val SwiftlyDevice.rowIconSize: Float get() = if (this == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowIconTV else SwiftlyPartsTheme.rowIconSize

/** The colours that follow the user's look; the app passes them in (the defaults are the design tokens). */
data class SwiftlyRowLook(
    val title: Color = SwiftlyTokens.Colors.textPrimary.color,
    /** The value at the end of the row and a locked row. */
    val value: Color = SwiftlyTokens.Colors.textSecondary.color,
    /** The second line under the title. */
    val under: Color = SwiftlyTokens.Colors.textTertiary.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    /** The group's surface (a titled group draws it, a row on a bare page does not). */
    val group: Color = SwiftlyTokens.Colors.surfaceGroup.color,
    /** The colour of type and arrow on the white focus surface (TV). */
    val onFocus: Color = SwiftlyTokens.Colors.textOnAccent.color,
    val line: Color = SwiftlyTokens.Colors.borderHairline.color,
    val warning: Color = SwiftlyTokens.Colors.stateWarning.color,
    /** The app's typeface; `null` keeps the one in force. */
    val typeface: SwiftlyTypeface? = null,
    /** The app's icon for a name ("chevron.right", "chevron.up", "chevron.down", "arrow.up.right", "checkmark", "heart", "heart.fill"). */
    val glyph: (String) -> SwiftlyGlyphSlot = { { } },
) {
    companion object { val tokens = SwiftlyRowLook() }
}

/** The rows below sit in a group: they draw the hairline above them (the group hides the first one). */
internal val LocalSwiftlyRowInGroup = compositionLocalOf { false }

/** A list whose rows carry a reorder handle: the hairline above each row starts at the card's edge instead of at the text. */
val LocalSwiftlyRowRuleFromEdge = compositionLocalOf { false }

/** The column the rows stand in is entered (TV switches the right column off until you go in; that is not a locked row). */
val LocalSwiftlyRowsActive = compositionLocalOf { true }

/** Pure rules, apart from the view so a test can read them. */
object SwiftlyRowRules {
    fun minHeight(size: SwiftlyDevice): Float = when (size) {
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.Size.rowSettings
        SwiftlyDevice.Desktop -> SwiftlyPartsTheme.rowHeightMac
        SwiftlyDevice.Tv -> SwiftlyPartsTheme.rowHeightTV
    }
    /** Side of a media row's cover (size.row-cover; the source has no TV value yet). */
    fun coverSide(@Suppress("UNUSED_PARAMETER") size: SwiftlyDevice): Float = SwiftlyTokens.Size.rowCover
    fun coverRadius(kind: SwiftlyRowMediaKind): Float? = if (kind.isRound) null else SwiftlyTokens.Radius.thumb
    fun heartGlyph(isOn: Boolean): String = if (isOn) "heart.fill" else "heart"
    fun gap(size: SwiftlyDevice): Float = if (size == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowGapTV else SwiftlyTokens.Spacing.md
    /**
     * A media row on phone and pad is `Size.rowHeight` tall around its `rowCover` (the library list was far too long with
     * settings padding); every other row keeps `rowPadV`.
     */
    fun padV(size: SwiftlyDevice, mode: SwiftlyRowMode): Float {
        if (mode != SwiftlyRowMode.Media || !(size == SwiftlyDevice.Phone || size == SwiftlyDevice.Pad)) return SwiftlyTokens.Spacing.rowPadV
        return (SwiftlyTokens.Size.rowHeight - SwiftlyTokens.Size.rowCover) / 2
    }
    fun padH(size: SwiftlyDevice): Float = if (size == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowInsetTV else SwiftlyTokens.Spacing.rowPadH
    /** The box of a brand mark at the start of a row: a little wider than the icon column. */
    fun markSide(size: SwiftlyDevice): Float = iconColumn(size) + SwiftlyTokens.Spacing.sm
    fun iconColumn(size: SwiftlyDevice): Float = if (size == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowIconColumnTV else SwiftlyPartsTheme.rowIconColumn
    fun titleToken(size: SwiftlyDevice, mode: SwiftlyRowMode, selected: Boolean): TypeToken {
        if (size == SwiftlyDevice.Tv) return SwiftlyPartsTheme.rowTitleTV
        if (mode == SwiftlyRowMode.ListEntry) return if (selected) SwiftlyTokens.TypeScale.headingCategory else SwiftlyTokens.TypeScale.labelField
        return SwiftlyTokens.TypeScale.labelRowTitle
    }
    fun underToken(size: SwiftlyDevice): TypeToken = if (size == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowUnderTV else SwiftlyTokens.TypeScale.captionSmall
    fun valueToken(size: SwiftlyDevice): TypeToken = when (size) {
        SwiftlyDevice.Tv -> SwiftlyPartsTheme.rowTitleTV
        SwiftlyDevice.Desktop -> SwiftlyTokens.TypeScale.bodyDefault
        SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.TypeScale.labelRow
    }
    fun arrowToken(size: SwiftlyDevice): TypeToken = if (size == SwiftlyDevice.Tv) SwiftlyPartsTheme.rowArrowTV else SwiftlyPartsTheme.rowArrow

    /**
     * Colour of the title: locked is one quiet tone for icon, title and line; a pick list's title steps down when it is not the
     * chosen one; a destructive row is the warning colour.
     */
    fun titleColor(mode: SwiftlyRowMode, selected: Boolean, dimmed: Boolean, look: SwiftlyRowLook): Color {
        if (dimmed) return look.under
        if (mode == SwiftlyRowMode.Destructive) return look.warning
        if (mode == SwiftlyRowMode.ListEntry && !selected) return look.value
        return look.title
    }
    fun titleColor(dimmed: Boolean): ColorToken = if (dimmed) SwiftlyTokens.Colors.textTertiary else SwiftlyTokens.Colors.textPrimary

    /** The arrow at the end for a mode (`null`: none). */
    fun arrow(mode: SwiftlyRowMode, size: SwiftlyDevice, expanded: Boolean, external: Boolean): String? = when (mode) {
        SwiftlyRowMode.Navigation -> if (external) "arrow.up.right" else "chevron.right"
        SwiftlyRowMode.Choice -> if (size == SwiftlyDevice.Tv) (if (expanded) "chevron.up" else "chevron.down") else "chevron.right"
        else -> null
    }

    /** Whether a tap does something by itself (the row is a button, or a toggle). */
    fun isInteractive(mode: SwiftlyRowMode, hasAction: Boolean): Boolean = when (mode) {
        SwiftlyRowMode.Toggle, SwiftlyRowMode.ListEntry, SwiftlyRowMode.Choice, SwiftlyRowMode.Action,
        SwiftlyRowMode.Destructive, SwiftlyRowMode.Navigation -> true
        SwiftlyRowMode.Media, SwiftlyRowMode.Value -> hasAction
    }

    /** The surface under a finger: one step up, no scale (a row is wide, not a button). */
    fun veil(pressed: Boolean): ColorToken? = if (pressed) SwiftlyTokens.Colors.surfaceHover else null
}

/** The pressed row: the surface steps up one level under the finger, down at once, back with the press spring. */
@Composable
internal fun Modifier.rowPressVeil(pressed: Boolean): Modifier {
    val alpha by animateFloatAsState(
        if (pressed) 1f else 0f, if (pressed) motion<Float>(SwiftlyMotion.Role.Instant) else motion<Float>(SwiftlyMotion.Role.Press), label = "rowVeil",
    )
    val veil = SwiftlyTokens.Colors.surfaceHover.color
    return drawBehind { drawRect(veil.copy(alpha = veil.alpha * alpha)) }
}

// MARK: Group

/**
 * A settings group: a quiet heading and one card with the rows inside, no outline, a hairline between the rows. [margin] is the
 * page margin (the pad passes the wider one); on TV the group is the box with the rows' inset.
 */
@Composable
fun SwiftlySettingGroup(
    modifier: Modifier = Modifier,
    title: String? = null,
    footer: String? = null,
    size: SwiftlyDevice = SwiftlyDevice.current,
    margin: Dp = defaultMargin(size).dp,
    top: Dp? = null,
    look: SwiftlyRowLook = SwiftlyRowLook.tokens,
    headerAction: (@Composable () -> Unit)? = null,
    titleFromEdge: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    val tv = size == SwiftlyDevice.Tv
    val shape = smoothRoundedShape(groupRadius(size).dp)
    val groupTop = (top ?: (if (tv) Dp.Zero else SwiftlyTokens.Spacing.groupTop.dp))
    val body: @Composable () -> Unit = {
        Column(modifier.fillMaxWidth().padding(horizontal = margin)) {
            if (title != null) {
                // A quiet small heading on touch (the settings design), so the page title leads; the TV keeps its own.
                // [headerAction] sits at the heading's end (the libraries page's "Alle ein").
                Row(
                    Modifier.fillMaxWidth()
                        // The row glyph sits centred in its column, so its ink starts 4 pt inside the row padding; the heading
                        // starts on that same line (the inset-group header in Apple's Settings does the same).
                        .padding(horizontal = if (size == SwiftlyDevice.Desktop || tv || titleFromEdge) Dp.Zero else (SwiftlyTokens.Spacing.rowPadH + SwiftlyTokens.Spacing.xs).dp)
                        .padding(top = groupTop, bottom = (if (tv) SwiftlyPartsTheme.rowGroupTitleGapTV else SwiftlyTokens.Spacing.md).dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    BasicText(
                        title,
                        Modifier.weight(1f).semantics { heading() },
                        style = partText(if (tv) SwiftlyPartsTheme.rowGroupTitleTV else SwiftlyTokens.TypeScale.labelTile)
                            .copy(color = if (tv) look.title else look.value),
                    )
                    headerAction?.invoke()
                }
            }
            // The hairline of the first row is pushed out of the card by the negative top offset and clipped.
            val hairline = SwiftlyPartsTheme.rowHairline
            Column(
                Modifier
                    // Without a heading the card keeps the same gap above it as a headed group, like the system's settings.
                    .padding(top = if (title == null) groupTop else Dp.Zero)
                    .clip(shape).background(look.group, shape)
                    .layout { m, c ->
                        val p = m.measure(c)
                        val h = hairline.dp.roundToPx()
                        // The last row can go while the page still stands (the last account signs out): an empty card is 0 high.
                        layout(p.width, (p.height - h).coerceAtLeast(0)) { p.place(0, -h) }
                    },
            ) {
                CompositionLocalProvider(LocalSwiftlyRowInGroup provides true) { content() }
            }
            if (footer != null) {
                BasicText(
                    footer,
                    Modifier.padding(horizontal = (if (tv) SwiftlyPartsTheme.rowInsetTV else SwiftlyTokens.Spacing.rowPadH).dp)
                        .padding(top = SwiftlyTokens.Spacing.sm.dp),
                    style = partText(if (tv) SwiftlyPartsTheme.rowUnderTV else SwiftlyTokens.TypeScale.captionSmall).copy(color = look.value),
                )
            }
        }
    }
    if (look.typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides look.typeface, content = body) else body()
}

private fun defaultMargin(size: SwiftlyDevice): Float = when (size) {
    SwiftlyDevice.Phone -> SwiftlyTokens.Spacing.page
    SwiftlyDevice.Pad -> SwiftlyTokens.Spacing.pageWide
    SwiftlyDevice.Desktop, SwiftlyDevice.Tv -> 0f
}

private fun groupRadius(size: SwiftlyDevice): Float = when (size) {
    SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyCorner.group
    SwiftlyDevice.Desktop -> SwiftlyCorner.tileSmall
    SwiftlyDevice.Tv -> SwiftlyPartsTheme.rowGroupRadiusTV
}

// MARK: Row

/**
 * A row. Model-free: icons and texts in; what belongs at the end comes from the mode (value, arrow, switch, check) or, for
 * something of its own (a button, a handle), as [custom].
 *
 * @param isOn the state of a `Toggle` row, changed through [onIsOnChange]; [tick] is the haptic of a switch.
 * @param selected the chosen entry of a `ListEntry` row.
 * @param expanded a choice that is open now (the arrow turns on TV).
 * @param external the arrow of a `Navigation` row leaves the app.
 * @param trailingIcon a small glyph at the end (the sync mark of "check connection").
 * @param dimmed locked; `enabled = false` does the same.
 * @param hovers the desktop highlights under the pointer; `null` follows the row (anything that does something).
 * @param cover media row: the app's own picture (an async image, a placeholder); the part clips it to the shape of [mediaKind].
 * @param mark a brand's own mark (a logo) instead of a glyph, fitted into a square box.
 * @param titleToken type of this one row's title; `null` keeps the row token.
 */
@Composable
fun SwiftlyRow(
    mode: SwiftlyRowMode,
    title: String,
    modifier: Modifier = Modifier,
    icon: SwiftlyGlyphSlot? = null,
    under: String? = null,
    value: String? = null,
    isOn: Boolean? = null,
    onIsOnChange: ((Boolean) -> Unit)? = null,
    selected: Boolean = false,
    expanded: Boolean = false,
    external: Boolean = false,
    trailingIcon: SwiftlyGlyphSlot? = null,
    dimmed: Boolean = false,
    hovers: Boolean? = null,
    size: SwiftlyDevice = SwiftlyDevice.current,
    look: SwiftlyRowLook = SwiftlyRowLook.tokens,
    enabled: Boolean = true,
    tick: (() -> Unit)? = null,
    cover: (@Composable () -> Unit)? = null,
    mediaKind: SwiftlyRowMediaKind = SwiftlyRowMediaKind.Song,
    accessory: SwiftlyRowAccessory = SwiftlyRowAccessory.None,
    mark: (@Composable () -> Unit)? = null,
    playing: Boolean = false,
    onUnder: (() -> Unit)? = null,
    onUnderLabel: String? = null,
    action: (() -> Unit)? = null,
    titleToken: TypeToken? = null,
    custom: @Composable RowScope.() -> Unit = {},
) {
    val active = LocalSwiftlyRowsActive.current
    val inGroup = LocalSwiftlyRowInGroup.current
    val ruleFromEdge = LocalSwiftlyRowRuleFromEdge.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val hovering by source.collectIsHoveredAsState()
    val focused by source.collectIsFocusedAsState()
    val reduce = de.paulherter.swiftly.design.LocalReduceMotion.current
    val accessibilitySize = LocalDensity.current.fontScale >= 1.5f
    val tv = size == SwiftlyDevice.Tv

    val locked = dimmed || (!enabled && active)
    val interactive = SwiftlyRowRules.isInteractive(mode, action != null) || (mode == SwiftlyRowMode.Toggle && isOn != null)
    // The desktop's pointer, over a row that does something.
    val lit = hovering && size == SwiftlyDevice.Desktop && (hovers ?: interactive) && !locked
    val onFocusSurface = tv && focused
    val underGap = if (tv) SwiftlyTokens.Spacing.xs else SwiftlyTokens.Spacing.xs / 2
    val inkTitle = when {
        onFocusSurface -> look.onFocus
        playing && !locked -> look.accent
        else -> SwiftlyRowRules.titleColor(mode, selected, locked, look)
    }
    // Ink of the value and arrow: quiet at rest, the dark of the focus surface on TV, muted when locked.
    val inkValue = if (onFocusSurface) look.onFocus else if (locked) look.under else look.value
    // The value stands under the title instead of at the end (accessibility text sizes; never on TV).
    val valueStacked = accessibilitySize && !tv
    val litAlpha by animateFloatAsState(if (lit) 1f else 0f, motion<Float>(if (tv) SwiftlyMotion.Role.Focus else SwiftlyMotion.Role.Quick), label = "rowLit")
    val focusScale by animateFloatAsState(
        if (tv && focused && !reduce) SwiftlyPartsTheme.rowFocusScale else 1f, motion<Float>(SwiftlyMotion.Role.Focus), label = "rowFocus",
    )
    val padH = SwiftlyRowRules.padH(size)

    val face: @Composable () -> Unit = {
        Row(
            Modifier.fillMaxWidth().heightIn(min = SwiftlyRowRules.minHeight(size).dp)
                .background(SwiftlyTokens.Colors.surfaceHover.color.copy(alpha = SwiftlyTokens.Colors.surfaceHover.alpha * litAlpha))
                .drawBehind {
                    // The hairline above the row, in the text column: the first row of a group has its one clipped by the group.
                    if (inGroup && !onFocusSurface) {
                        val lead = if (ruleFromEdge) 0f else padH + when {
                            cover != null -> SwiftlyRowRules.coverSide(size) + SwiftlyRowRules.gap(size)
                            mark != null -> SwiftlyRowRules.markSide(size) + SwiftlyRowRules.gap(size)
                            icon != null || mode == SwiftlyRowMode.ListEntry -> SwiftlyRowRules.iconColumn(size) + SwiftlyRowRules.gap(size)
                            else -> 0f
                        }
                        drawRect(look.line, Offset(lead.dp.toPx(), 0f), Size(this.size.width - lead.dp.toPx(), SwiftlyPartsTheme.rowHairline.dp.toPx()))
                    }
                }
                .padding(horizontal = padH.dp, vertical = SwiftlyRowRules.padV(size, mode).dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyRowRules.gap(size).dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            when {
                cover != null -> {
                    val side = SwiftlyRowRules.coverSide(size).dp
                    val shape: Shape = SwiftlyRowRules.coverRadius(mediaKind)?.let { smoothRoundedShape(it.dp) } ?: CircleShape
                    Box(Modifier.size(side).clip(shape).clearAndSetSemantics { }) { cover() }
                }
                mark != null -> Box(Modifier.size(SwiftlyRowRules.markSide(size).dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) { mark() }
                icon != null -> {
                    // The icon column is a fixed width: its glyph stays at the capped size so the growing title never runs into it.
                    Box(Modifier.width(SwiftlyRowRules.iconColumn(size).dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                        SwiftlyFixedHeightType { DrawGlyph(icon, SwiftlyTokens.TypeScale.labelRow.size.dp, inkTitle) }
                    }
                }
                mode == SwiftlyRowMode.ListEntry -> {
                    // The check column is always reserved, so no label moves when the choice changes.
                    Box(Modifier.width(SwiftlyRowRules.iconColumn(size).dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                        DrawGlyph(look.glyph("checkmark"), SwiftlyTokens.TypeScale.headingCategory.size.dp, if (selected) look.title else Color.Transparent)
                    }
                }
            }
            // Title block and trailing view share the width fairly (see `SwiftlyRowEnds`): a long title wraps and a long value
            // shortens, and neither pushes the other out of the row. A media row keeps one line each, cut with an ellipsis at full
            // size, so every song row stays the same height.
            SwiftlyRowEnds(SwiftlyRowRules.gap(size).dp, Modifier.weight(1f), title = {
                Column(verticalArrangement = Arrangement.spacedBy(underGap.dp)) {
                    WholeWords(
                        title, partText(titleToken ?: SwiftlyRowRules.titleToken(size, mode, selected)).copy(color = inkTitle, textAlign = TextAlign.Start),
                        lines = if (mode == SwiftlyRowMode.ListEntry || mode == SwiftlyRowMode.Media) (if (accessibilitySize) 2 else 1) else 8,
                        floor = if (mode == SwiftlyRowMode.Media) 1f else 0.8f,
                    )
                    if (under != null) {
                        val line: @Composable (Modifier) -> Unit = { m ->
                            WholeWords(
                                under, partText(SwiftlyRowRules.underToken(size)).copy(color = if (onFocusSurface) look.onFocus else look.under, textAlign = TextAlign.Start),
                                m, lines = if (mode == SwiftlyRowMode.Media) (if (accessibilitySize) 2 else 1) else 8,
                                floor = if (mode == SwiftlyRowMode.Media) 1f else 0.8f,
                            )
                        }
                        if (onUnder != null) {
                            // The second line opens its own page (the artist under a song): same colour, no tint, no underline; it
                            // only dims under the finger. TalkBack reaches it as an action of the row.
                            line(Modifier.swiftlyWashPress(onClick = onUnder, kind = SwiftlyWashKind.Dim).clearAndSetSemantics { })
                        } else line(Modifier)
                    }
                    // At the accessibility sizes the value moves under the title, as in the system settings.
                    if (valueStacked && value != null) {
                        WholeWords(value, partText(SwiftlyRowRules.valueToken(size)).copy(color = inkValue, textAlign = TextAlign.Start), lines = 8, floor = 0.8f)
                    }
                }
            }, value = if (value == null || valueStacked) null else {
                { BasicText(value, style = partText(SwiftlyRowRules.valueToken(size)).copy(color = inkValue, textAlign = TextAlign.End), maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }, valueGap = (if (tv) SwiftlyPartsTheme.rowValueGapTV else SwiftlyTokens.Spacing.sm).dp,
            // A plain setting shows its value whole or not at all; with a second line, or in a list, it shortens.
            valueWhole = under == null && mode != SwiftlyRowMode.Media && mode != SwiftlyRowMode.ListEntry, end = {
                Row(
                    horizontalArrangement = Arrangement.spacedBy((if (tv) SwiftlyPartsTheme.rowValueGapTV else SwiftlyTokens.Spacing.sm).dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (trailingIcon != null) {
                        Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(trailingIcon, SwiftlyRowRules.arrowToken(size).size.dp, inkValue) }
                    }
                    // A switch row carries its extra end view (a reorder handle) after the switch; other rows before their arrow.
                    if (mode != SwiftlyRowMode.Toggle || isOn == null) custom()
                    when (mode) {
                        SwiftlyRowMode.Media -> AccessoryView(accessory, size, look, inkValue)
                        SwiftlyRowMode.Toggle -> if (isOn != null) {
                            SwiftlySwitchGlyph(isOn, look.accent, size = size, enabled = enabled, rowsActive = active, focused = focused)
                            custom()
                        }
                        SwiftlyRowMode.ListEntry -> if (icon != null && selected) {
                            // With an icon the check column is not there: the chosen entry carries its check at the end, in the accent.
                            Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(look.glyph("checkmark"), SwiftlyTokens.TypeScale.headingCategory.size.dp, look.accent) }
                        }
                        else -> SwiftlyRowRules.arrow(mode, size, expanded, external)?.let { name ->
                            Box(Modifier.clearAndSetSemantics { }) { DrawGlyph(look.glyph(name), SwiftlyRowRules.arrowToken(size).size.dp, inkValue) }
                        }
                    }
                }
            })
        }
    }

    // The face's own press veil (touch and pointer) or, on TV, the white focus surface that reaches over the group's inset.
    val surfaced = Modifier
        .then(if (tv) Modifier.graphicsLayer { scaleX = focusScale; scaleY = focusScale; alpha = if (enabled || !active) 1f else SwiftlyPartsTheme.rowLockedTV } else Modifier)
        .then(if (tv && focused) Modifier.shadow(SwiftlyTokens.Shadows.small.blur.dp / 2, smoothRoundedShape(SwiftlyPartsTheme.rowFocusRadius.dp), clip = false) else Modifier)
        .then(if (tv) Modifier.background(if (focused) SwiftlyTokens.Colors.stateFocusFill.color else Color.Transparent, smoothRoundedShape(SwiftlyPartsTheme.rowFocusRadius.dp)) else Modifier.rowPressVeil(pressed && !locked))
    val semanticsRow = Modifier.semantics {
        if (selected) this.selected = true
        if (onUnder != null) customActions = listOf(CustomAccessibilityAction(onUnderLabel ?: "Open") { onUnder(); true })
    }
    val root = modifier.hoverable(source).then(semanticsRow)
    val ground: @Composable () -> Unit = {
        when {
            mode == SwiftlyRowMode.Toggle && isOn != null -> Box(
                root.then(surfaced).toggleable(
                    value = isOn, interactionSource = source, indication = null, enabled = enabled && !dimmed, role = Role.Switch,
                    onValueChange = { tick?.invoke(); onIsOnChange?.invoke(it) },
                ).semantics { if (under != null) contentDescription = "$title, $under" },
            ) { face() }
            // Not a button around the face: the heart is a button of its own and must not sit inside another. No press veil: a
            // scroll that starts on such a row must not flash it.
            mode == SwiftlyRowMode.Media && action != null -> Box(
                root.clickable(source, indication = null, enabled = enabled, role = Role.Button, onClick = action),
            ) { face() }
            // A media row inside the caller's own button leaves the tap to that button.
            mode == SwiftlyRowMode.Media -> Box(root) { face() }
            action != null && interactive -> Box(
                root.then(surfaced).clickable(source, indication = null, enabled = enabled && !dimmed, role = Role.Button, onClick = action),
            ) { face() }
            // Title and value as one statement ("Server, 10.9.11").
            mode == SwiftlyRowMode.Value -> Box(root.semantics(mergeDescendants = true) { }) { face() }
            else -> Box(root) { face() }
        }
    }
    val withLooks: @Composable () -> Unit = {
        CompositionLocalProvider(LocalSwiftlyTextScales provides !tv) {
            if (look.typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides look.typeface) { ground() } else ground()
        }
    }
    withLooks()
}

@Composable
private fun AccessoryView(accessory: SwiftlyRowAccessory, size: SwiftlyDevice, look: SwiftlyRowLook, ink: Color) {
    when (accessory) {
        SwiftlyRowAccessory.None -> Unit
        is SwiftlyRowAccessory.Heart -> HeartButton(accessory.isOn, accessory.label, accessory.toggle, look, ink)
        is SwiftlyRowAccessory.Duration -> DurationText(accessory.text, size, ink)
        is SwiftlyRowAccessory.HeartAndDuration -> Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically) {
            HeartButton(accessory.isOn, accessory.label, accessory.toggle, look, ink)
            DurationText(accessory.duration, size, ink)
        }
    }
}

@Composable
private fun HeartButton(isOn: Boolean, label: String, toggle: () -> Unit, look: SwiftlyRowLook, ink: Color) {
    Box(
        Modifier.size(SwiftlyTokens.Size.controlHeight.dp)
            .clickable(role = Role.Checkbox, onClick = toggle)
            .semantics { contentDescription = label; selected = isOn },
        contentAlignment = Alignment.Center,
    ) { DrawGlyph(look.glyph(SwiftlyRowRules.heartGlyph(isOn)), SwiftlyTokens.TypeScale.labelRow.size.dp, if (isOn) look.accent else ink) }
}

@Composable
private fun DurationText(text: String, size: SwiftlyDevice, ink: Color) {
    BasicText(text, style = partText(SwiftlyRowRules.valueToken(size)).copy(color = ink, fontFeatureSettings = "tnum"), maxLines = 1)
}

/**
 * Text of a row never breaks inside a word. A word that is wider than the line shrinks (down to [floor], 80 %, the floor of every
 * text in the app), and what still does not fit ends in a tail ellipsis. The line limit is generous so ordinary wrapping, at word
 * gaps, is left alone: the scale only ever answers a word that would have to break.
 */
@Composable
internal fun WholeWords(text: String, style: androidx.compose.ui.text.TextStyle, modifier: Modifier = Modifier, lines: Int = 8, floor: Float = 0.8f) {
    BasicText(
        text, modifier, style, maxLines = lines, overflow = TextOverflow.Ellipsis,
        autoSize = if (floor < 1f && style.fontSize.isSp) TextAutoSize.StepBased(
            minFontSize = (style.fontSize.value * floor).sp, maxFontSize = style.fontSize, stepSize = (style.fontSize.value * 0.02f).sp,
        ) else null,
    )
}

/**
 * Lays out the two ends of a row: the title block on the left, the trailing view on the right. When both fit, each gets its
 * natural width. When they do not, the title gets the width first and the value keeps only a share of the row (a third at most)
 * that it truncates into, so a long value never squeezes the title into breaking inside a word, and a long title never pushes a
 * short value out. With [valueWhole] the value goes away altogether when the row has no room for all of it.
 */
@Composable
internal fun SwiftlyRowEnds(
    gap: Dp,
    modifier: Modifier = Modifier,
    title: @Composable () -> Unit,
    value: (@Composable () -> Unit)? = null,
    valueGap: Dp = 0.dp,
    valueWhole: Boolean = false,
    end: @Composable () -> Unit,
) {
    Layout(content = { Box { title() }; Box { end() }; if (value != null) Box { value() } }, modifier = modifier) { measurables, c ->
        val titleBox = measurables[0]
        val endBox = measurables[1]
        val wantTitle = titleBox.maxIntrinsicWidth(Constraints.Infinity)
        val fixedEnd = endBox.maxIntrinsicWidth(Constraints.Infinity)
        val wantValue = measurables.getOrNull(2)?.maxIntrinsicWidth(Constraints.Infinity) ?: 0
        val vg = if (fixedEnd > 0 && wantValue > 0) valueGap.roundToPx() else 0
        val withValue = wantValue > 0 && (!valueWhole || !c.hasBoundedWidth ||
            SwiftlyRowEndsRules.fits(wantTitle, wantValue + vg + fixedEnd, c.maxWidth - gap.roundToPx()))
        val valueBox = if (withValue) measurables[2] else null
        val wantEnd = fixedEnd + (if (withValue) wantValue + vg else 0)
        val g = if (wantEnd > 0) gap.roundToPx() else 0
        val total = if (c.hasBoundedWidth) c.maxWidth else wantTitle + g + wantEnd
        val (wt, we) = SwiftlyRowEndsRules.shares(wantTitle, wantEnd, total - g)
        val pt = titleBox.measure(Constraints(minWidth = 0, maxWidth = wt, minHeight = 0, maxHeight = Constraints.Infinity))
        val pe = endBox.measure(Constraints(minWidth = 0, maxWidth = we, minHeight = 0, maxHeight = Constraints.Infinity))
        val pv = valueBox?.measure(Constraints(minWidth = 0, maxWidth = max(0, we - vg - pe.width), minHeight = 0, maxHeight = Constraints.Infinity))
        val h = maxOf(pt.height, pe.height, pv?.height ?: 0)
        val width = if (c.hasBoundedWidth) c.maxWidth else pt.width + g + wantEnd
        layout(width, h) {
            pt.placeRelative(0, (h - pt.height) / 2)
            pe.placeRelative(width - pe.width, (h - pe.height) / 2)
            pv?.placeRelative(width - pe.width - vg - pv.width, (h - pv.height) / 2)
        }
    }
}

internal object SwiftlyRowEndsRules {
    /** What the trailing end may keep when the two do not fit together: a third of the room. */
    const val valueShare: Float = 1f / 3f

    /** Whether both ends stand in the room at their full width (gap already taken off). */
    fun fits(wantTitle: Int, wantEnd: Int, room: Int): Boolean = wantTitle + wantEnd <= room

    /** Widths for the two ends given what each wants and the room there is (gap already taken off). */
    fun shares(wantTitle: Int, wantEnd: Int, room: Int): Pair<Int, Int> {
        val r = max(0, room)
        if (fits(wantTitle, wantEnd, r)) return wantTitle to wantEnd
        val reserve = min(wantEnd, (r * valueShare).toInt())
        val title = min(wantTitle, r - reserve)
        return title to min(wantEnd, r - title)
    }
}
