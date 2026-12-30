// Twin of Parts/LookCard.swift: one card family for looks: the look icon as a tile, one look in the picker row, "Your look" at the
// top of the profile, the invitation card, the pill that opens the looks, the rows of the looks panel, the drawn miniature phone and
// the bobbing fan of icons. Radius, ring, lock, glow and type are written once; a page never draws them. Model-free.
//
// iOS -> Android: `Image` / `AnyView` become composable slots (the app draws its pictures; `image(name)` of the fan too). The Swift
// card has one `init` per mode; here [SwiftlyLookCard] holds one composable per mode ([SwiftlyLookCard.Tile], `Choice`, `Current`,
// `Invite`, `Pill`). The cards use `SwiftlyTileButtonStyle`, whose press only reaches a `SwiftlyTile` (it reads the environment
// value), so the look cards show no press of their own on iOS either: same here, a plain tap. The system `Toggle` of a toggle row
// is the package's own [SwiftlySwitch]. `.shadow(radius:, y:)` is `Modifier.shadow` (elevation, no y offset). The fan's bob reads
// the shared loop clock like the skeleton's breath.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight

// MARK: Colours

/** The colours that follow the user's look. The surfaces are the design's; the accent is the look's. */
data class SwiftlyLookColors(
    val page: Color = SwiftlyTokens.Colors.surfaceBase.color,
    val surface: Color = SwiftlyTokens.Colors.surfaceGroup.color,
    val control: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val raised: Color = SwiftlyTokens.Colors.surfaceRaised.color,
    val text: Color = SwiftlyTokens.Colors.textPrimary.color,
    val quiet: Color = SwiftlyTokens.Colors.textSecondary.color,
    val veryQuiet: Color = SwiftlyTokens.Colors.textTertiary.color,
    val line: Color = SwiftlyTokens.Colors.borderHairline.color,
    val border: Color = SwiftlyTokens.Colors.borderTile.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val onAccent: Color = SwiftlyTokens.Colors.textOnAccent.color,
)

/** The type of the support and looks surfaces, as tokens of the family (sizes the type scale has no name for yet). */
object SwiftlyLookType {
    val small = TypeToken(12f, TypeWeight.Regular, 0f, 15f)
    val smallStrong = TypeToken(12f, TypeWeight.Semibold, 0f, 15f)
    val caption = TypeToken(13f, TypeWeight.Regular, 0f, 16f)
    val label = TypeToken(13f, TypeWeight.Medium, 0f, 16f)
    val labelStrong = TypeToken(13f, TypeWeight.Semibold, 0f, 16f)
    val body = TypeToken(15f, TypeWeight.Regular, 0f, 18f)
    val bodyStrong = TypeToken(15f, TypeWeight.Semibold, 0f, 18f)
    val heading = TypeToken(17f, TypeWeight.Semibold, 0f, 21f)
    val title = TypeToken(20f, TypeWeight.Semibold, -0.2f, 24f)
    val price = TypeToken(22f, TypeWeight.Bold, -0.22f, 26f)
    val button = TypeToken(14f, TypeWeight.Semibold, 0f, 17f)

    /** An icon at a point size. */
    fun glyph(size: Float, weight: TypeWeight = TypeWeight.Regular) = TypeToken(size, weight, 0f, size * 1.25f)
}

/** Sizes of the look family that pages lay out around. */
object SwiftlyLookMetric {
    /** The card radius of today's cards (invitation, ask, current look); the redesign card is rounder. */
    const val cardRadius = 14f
    const val tileCorner = 0.225f
    const val currentIcon = 44f
    /** The overlapping icons of the support card. */
    const val stackSide = 36f
    const val stackMiddle = 48f
    const val stackOverlap = 14f
    const val currentMinHeight = 76f
    val currentPadH = SwiftlyTokens.Spacing.lg
    const val currentPadV = 14f
    const val currentGap = 14f
    const val currentLineGap = 2f
    const val currentWebRoom = 44f
    const val choiceIcon = 60f
    const val choiceColumn = 68f
    const val choiceColumnMax = 140f
    val choiceGap = SwiftlyTokens.Spacing.sm
    const val ringWidth = 2f
    const val ringGap = 4f
    const val lockDisc = 20f
    const val lockGlyph = 10f
    const val lockOffset = 4f
    const val stripGap = 6f
    const val stripTop = 6f
    const val stripBottom = 2f
    // Invitation card.
    const val inviteSide = 18f
    val inviteTop = SwiftlyTokens.Spacing.sm + 2
    const val inviteBottom = 18f
    val inviteLineGap = SwiftlyTokens.Spacing.xs
    const val inviteCaptionSpacing = 2f
    const val invitePillHeight = 34f
    const val invitePillPadH = 14f
    val invitePillTop = SwiftlyTokens.Spacing.sm + 2
    const val invitePillGap = 6f
    // Pill (the way to try a look).
    const val pillHeight = 32f
    val pillGap = SwiftlyTokens.Spacing.sm
    val pillLeading = SwiftlyTokens.Spacing.md
    const val pillTrailing = 14f
    val pillPadH = SwiftlyTokens.Spacing.md
    // Looks panel.
    val panelTop = SwiftlyTokens.Spacing.xl
    const val panelTitleTrailing = 50f
    val panelNoteTop = SwiftlyTokens.Spacing.xs
    const val panelNoteHeight = 17f
    const val panelNoteGap = 6f
    val panelStripTop = SwiftlyTokens.Spacing.md
    const val panelGroupTop = 14f
    val panelButtonTop = SwiftlyTokens.Spacing.lg
    val panelBottom = SwiftlyTokens.Spacing.lg
    const val groupRadius = 14f
    const val groupDimmed = 0.42f
    const val rowHeight = 52f
    val rowPadH = SwiftlyTokens.Spacing.lg
    val rowGap = SwiftlyTokens.Spacing.md
    const val rowDimmed = 0.45f
    const val macSegments = 168f
    // Gift pages.
    const val giftIconTop = 36f
    val giftTitleTop = SwiftlyTokens.Spacing.page
    val giftTextTop = SwiftlyTokens.Spacing.sm
    const val giftNoteTop = 6f
    val giftButtonsTop = SwiftlyTokens.Spacing.page
    const val giftButtonsGap = 10f
    val giftBottom = SwiftlyTokens.Spacing.lg
    const val giftIcon = 76f
    const val giftClaimIcon = 114f
    const val giftRing = 120f
    const val giftRingLine = 1.5f
    const val giftRingSpan = 0.6f
    val sheetBottomRoom = SwiftlyTokens.Spacing.xl
    const val sheetMacWidth = 480f
    const val sheetMacTextTop = 300f

    /** The corner of a look icon of this size (the shape of an app icon). */
    fun tileRadius(size: Float) = size * tileCorner
    /** The ring around a chosen icon follows the icon's corner at a distance. */
    fun ringRadius(size: Float) = tileRadius(size) + ringGap
    /** The column of one look in the strip, at the text size's scale; never wider than the cap. */
    fun column(scaled: Float) = minOf(scaled, choiceColumnMax)
}

// Values only this file uses (LookCard.swift, the raw numbers of the bodies).
private const val glowInner = 0.28f // :144
private const val glowOuter = 0.06f // :144
private const val glowCenterY = 0.4f // :145
private const val glowRadiusShare = 0.6f // :145
private const val lockedNameOpacity = 0.6f // :312
private const val nameMinScale = 0.8f // :314
private const val chevronGlyph = 11f // :375
private val pillFill = SwiftlyTokens.State.lookPillGrey // :414: Color(white: 0.16, opacity: 0.92)
private val pillFillOpacity = SwiftlyTokens.State.lookPillFill
private val pillEdge = SwiftlyTokens.State.lookPillEdge // :415
private const val fanOverlap = -10f // :561
private val fanTop = SwiftlyTokens.Size.lookFanTop // :569
private const val fanHeight = 104f // :570
private const val fanBob = 3f // :637 ("-3 *")
private const val fanBobPeriod = 3.2 // :575
private const val fanShadow = 6f // :592 (radius)
private const val stackShadow = 6f // :667

@Composable
internal fun LookText(
    text: String, token: TypeToken, color: Color, modifier: Modifier = Modifier, align: TextAlign = TextAlign.Start,
    maxLines: Int = Int.MAX_VALUE, shrink: Boolean = false, extraLine: Float = 0f, tabular: Boolean = false,
) {
    val style = partText(token).let { if (extraLine > 0f) it.copy(lineHeight = (token.lineHeight + extraLine).sp) else it }.copy(textAlign = align, fontFeatureSettings = if (tabular) "tnum" else null)
    if (shrink) {
        CompositionLocalProvider(LocalTextStyle provides style, LocalContentColor provides color) {
            PartLabel(text, modifier, minScale = nameMinScale, maxLines = maxLines)
        }
    } else {
        BasicText(text, modifier, style.copy(color = color), maxLines = maxLines)
    }
}

/** A glyph slot at the font size of a type token (`partFont(token)`). */
@Composable
private fun LookGlyph(glyph: SwiftlyGlyphSlot, token: TypeToken, tint: Color) = DrawGlyph(glyph, token.size.dp, tint)

internal fun Modifier.tap(onClick: () -> Unit, role: Role = Role.Button): Modifier = composed {
    clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, role = role, onClick = onClick)
}

// MARK: Glow

/** A disc with a soft glow and a glyph in the accent (the supporter heart). */
@Composable
fun SwiftlyLookGlow(glyph: SwiftlyGlyphSlot?, size: Float, glyphSize: Float, colors: SwiftlyLookColors, modifier: Modifier = Modifier) {
    if (glyph == null) return
    Box(
        modifier.size(size.dp).clearAndSetSemantics { }
            .drawBehind {
                drawCircle(
                    Brush.radialGradient(
                        listOf(colors.accent.copy(alpha = colors.accent.alpha * glowInner), colors.accent.copy(alpha = colors.accent.alpha * glowOuter)),
                        center = Offset(this.size.width * 0.5f, this.size.height * glowCenterY), radius = this.size.width * glowRadiusShare,
                    ),
                )
            },
        contentAlignment = Alignment.Center,
    ) { DrawGlyph(glyph, glyphSize.dp, colors.accent) }
}

// MARK: The card

/** What the look card is. */
enum class SwiftlyLookCardMode {
    /** The look's icon, rounded like an app icon. */
    Tile,
    /** One look in the picker row: icon, name, a ring when chosen, a lock when not allowed. */
    Choice,
    /** "Your look: Halloween - Change", the quiet card at the top of the profile. */
    Current,
    /** "Make Swiftly yours": a card with a picture on top, two lines and a pill, the whole card a button. */
    Invite,
    /** A small capsule that opens the looks ("Try a look", "Become a supporter"). */
    Pill,
}

/** One card of the looks: one composable per [SwiftlyLookCardMode]. */
object SwiftlyLookCard {
    /** The look's icon at [size]; [picture] draws the app's image into the modifier it gets. */
    @Composable
    fun Tile(picture: (@Composable (Modifier) -> Unit)?, size: Float, colors: SwiftlyLookColors, modifier: Modifier = Modifier) {
        if (picture == null) return
        val shape = smoothRoundedShape(SwiftlyLookMetric.tileRadius(size).dp)
        Box(modifier.size(size.dp).clearAndSetSemantics { }.clip(shape)) {
            picture(Modifier.fillMaxSize())
            Box(Modifier.fillMaxSize().border(SwiftlyTokens.Size.edgeLine.dp, colors.border, shape))
        }
    }

    /** One look in the strip. [tile] is the icon (the app may attach a shared-element key to it). */
    @Composable
    fun Choice(
        name: String, tile: @Composable () -> Unit, chosen: Boolean, locked: Boolean, lockedNote: String, lockGlyph: SwiftlyGlyphSlot,
        colors: SwiftlyLookColors, onClick: () -> Unit, modifier: Modifier = Modifier, tileSize: Float = SwiftlyLookMetric.choiceIcon,
    ) {
        SwiftlyTextScales(true) {
            val column = SwiftlyLookMetric.column(SwiftlyLookMetric.choiceColumn * LocalDensity.current.fontScale)
            Column(
                modifier.width(column.dp)
                    .semantics { contentDescription = name; stateDescription = if (locked) lockedNote else ""; selected = chosen }
                    .tap(onClick),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.choiceGap.dp),
            ) {
                Box {
                    val dim = if (locked) SwiftlyLookMetric.rowDimmed else 1f
                    Box(Modifier.alpha(dim)) { tile() }
                    // The ring: 2 pt of the sheet's colour, then 2 pt of white. An overlay as in Swift: it reaches past the tile and
                    // takes no room, so the lock, the name and the tile itself stand where they do on the iPhone. It carries its own
                    // `dim`: `alpha` clips to its box, which would cut the ring off at the tile's edge.
                    Box(
                        Modifier.matchParentSize().requiredSize((tileSize + 2 * SwiftlyLookMetric.ringGap).dp).alpha(if (chosen) dim else 0f)
                            .border(SwiftlyLookMetric.ringWidth.dp, colors.text, smoothRoundedShape(SwiftlyLookMetric.ringRadius(tileSize).dp)),
                    )
                    if (locked) {
                        Box(
                            Modifier.align(Alignment.BottomEnd).offset(SwiftlyLookMetric.lockOffset.dp, SwiftlyLookMetric.lockOffset.dp)
                                .size(SwiftlyLookMetric.lockDisc.dp).clearAndSetSemantics { }.background(colors.raised, CircleShape),
                            contentAlignment = Alignment.Center,
                        ) { DrawGlyph(lockGlyph, SwiftlyLookMetric.lockGlyph.dp, colors.text) }
                    }
                }
                LookText(
                    name, if (chosen) SwiftlyLookType.smallStrong else SwiftlyLookType.small, if (chosen) colors.text else colors.quiet,
                    Modifier.alpha(if (locked) lockedNameOpacity else 1f).padding(horizontal = (SwiftlyTokens.Spacing.xs / 2).dp),
                    maxLines = 1, shrink = true,
                )
            }
        }
    }

    /** "Your look". [reserve] keeps room at the end for a decoration (the season's web). */
    @Composable
    fun Current(
        tile: @Composable () -> Unit, caption: String?, name: String, actionTitle: String?, reserve: Boolean, accessibility: String,
        colors: SwiftlyLookColors, onClick: () -> Unit, modifier: Modifier = Modifier, decoration: (@Composable () -> Unit)? = null,
    ) {
        SwiftlyTextScales(true) {
            val shape = smoothRoundedShape(SwiftlyCorner.area.dp)
            Box(
                modifier.fillMaxWidth().clip(shape).background(colors.surface)
                    .semantics(mergeDescendants = true) { contentDescription = accessibility }
                    .tap(onClick),
            ) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = SwiftlyLookMetric.currentMinHeight.dp)
                        .padding(horizontal = SwiftlyLookMetric.currentPadH.dp, vertical = SwiftlyLookMetric.currentPadV.dp),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.currentGap.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    tile()
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.currentLineGap.dp)) {
                        if (caption != null) LookText(caption, SwiftlyLookType.caption, colors.quiet)
                        LookText(name, SwiftlyLookType.heading, colors.text)
                    }
                    if (actionTitle != null) {
                        LookText(actionTitle, SwiftlyLookType.bodyStrong, colors.accent, Modifier.padding(end = (if (reserve) SwiftlyLookMetric.currentWebRoom else 0f).dp))
                    }
                }
                decoration?.invoke()
            }
        }
    }

    /** The invitation. [top] is the picture (the fan of icons). */
    @Composable
    fun Invite(
        top: @Composable () -> Unit, title: String, caption: String, pill: String, chevron: SwiftlyGlyphSlot?, colors: SwiftlyLookColors,
        onClick: () -> Unit, modifier: Modifier = Modifier,
    ) {
        SwiftlyTextScales(true) {
            // The standard card, flat: the same fill as every other card on the page, no gradient, no live blur.
            Column(
                modifier.fillMaxWidth().clip(smoothRoundedShape(SwiftlyLookMetric.cardRadius.dp)).background(colors.surface)
                    .semantics(mergeDescendants = true) { }.tap(onClick),
            ) {
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { top() }
                Column(
                    Modifier.fillMaxWidth().padding(
                        start = SwiftlyLookMetric.inviteSide.dp, end = SwiftlyLookMetric.inviteSide.dp,
                        top = SwiftlyLookMetric.inviteTop.dp, bottom = SwiftlyLookMetric.inviteBottom.dp,
                    ),
                    verticalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.inviteLineGap.dp),
                ) {
                    LookText(title, SwiftlyLookType.title, colors.text)
                    LookText(caption, SwiftlyLookType.caption, colors.quiet, extraLine = SwiftlyLookMetric.inviteCaptionSpacing)
                    Row(
                        Modifier.padding(top = SwiftlyLookMetric.invitePillTop.dp).height(SwiftlyLookMetric.invitePillHeight.dp)
                            .swiftlyGlassPill(colors).padding(horizontal = SwiftlyLookMetric.invitePillPadH.dp),
                        horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.invitePillGap.dp), verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LookText(pill, SwiftlyLookType.button, colors.text)
                        if (chevron != null) Box(Modifier.clearAndSetSemantics { }) {
                            LookGlyph(chevron, SwiftlyLookType.glyph(chevronGlyph, TypeWeight.Bold), colors.text)
                        }
                    }
                }
            }
        }
    }

    /** A small capsule: a word, optionally a leading [mark], on [fill] (the page's quiet surface by default). */
    @Composable
    fun Pill(
        title: String, colors: SwiftlyLookColors, onClick: () -> Unit, modifier: Modifier = Modifier, mark: (@Composable () -> Unit)? = null,
        strong: Boolean = true, fill: Color? = null,
    ) {
        SwiftlyTextScales(true) {
            val tint = if (mark == null) colors.text else colors.quiet
            // The 44 pt reach is the outer box; the visible capsule is 32 high inside it.
            Box(modifier.heightIn(min = SwiftlyTokens.Size.controlHeight.dp).tap(onClick), contentAlignment = Alignment.Center) {
                Row(
                    Modifier.height(SwiftlyLookMetric.pillHeight.dp).background(fill ?: colors.surface, CircleShape)
                        .padding(
                            start = (if (mark == null) SwiftlyLookMetric.pillPadH else SwiftlyLookMetric.pillLeading).dp,
                            end = (if (mark == null) SwiftlyLookMetric.pillPadH else SwiftlyLookMetric.pillTrailing).dp,
                        ),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.pillGap.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    mark?.invoke()
                    LookText(title, if (strong) SwiftlyLookType.labelStrong else SwiftlyLookType.label, tint)
                }
            }
        }
    }
}

/**
 * The design's pill: a dark, slightly lighter capsule with a thin light edge. No material: a live blur over a whole page cost
 * frames in the looks preview.
 */
fun Modifier.swiftlyGlassPill(colors: SwiftlyLookColors): Modifier = this
    .background(Color(pillFill, pillFill, pillFill, pillFillOpacity), CircleShape)
    .border(SwiftlyTokens.Size.edgeLine.dp, colors.text.copy(alpha = colors.text.alpha * pillEdge), CircleShape)

/** A group of settings rows on the raised surface; greyed and inert while the look may not be worn yet. */
fun Modifier.swiftlyLookGroup(colors: SwiftlyLookColors, wearable: Boolean): Modifier = this
    .background(colors.raised, smoothRoundedShape(SwiftlyLookMetric.groupRadius.dp))
    .alpha(if (wearable) 1f else SwiftlyLookMetric.groupDimmed)
    .then(
        if (wearable) Modifier else Modifier.pointerInput(Unit) {
            // `disabled(true)`: the rows inside see every touch as already taken.
            awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
        },
    )

// MARK: Rows

/** The row's label, shrinking to 0.8 before it cuts. */
@Composable
private fun LookRowLabel(title: String, colors: SwiftlyLookColors, modifier: Modifier = Modifier) =
    LookText(title, SwiftlyLookType.bodyStrong, colors.text, modifier, maxLines = 1, shrink = true)

/** One row of the looks panel: a title and a control at the end (a segmented control, dots, a pill). */
@Composable
fun SwiftlyLookRow(title: String, colors: SwiftlyLookColors, modifier: Modifier = Modifier, enabled: Boolean = true, trailing: @Composable () -> Unit) {
    SwiftlyTextScales(true) {
        Row(
            modifier.fillMaxWidth().heightIn(min = SwiftlyLookMetric.rowHeight.dp).alpha(if (enabled) 1f else SwiftlyLookMetric.rowDimmed)
                .padding(horizontal = SwiftlyLookMetric.rowPadH.dp).semantics(mergeDescendants = true) { },
            horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.rowGap.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            LookRowLabel(title, colors, Modifier.weight(1f))
            trailing()
        }
    }
}

/** A row that is a switch (Swift: `SwiftlyLookRow(toggle:)`). */
@Composable
fun SwiftlyLookToggleRow(
    title: String, isOn: Boolean, onChange: (Boolean) -> Unit, colors: SwiftlyLookColors, modifier: Modifier = Modifier, enabled: Boolean = true,
) {
    SwiftlyTextScales(true) {
        Row(
            modifier.fillMaxWidth().heightIn(min = SwiftlyLookMetric.rowHeight.dp).alpha(if (enabled) 1f else SwiftlyLookMetric.rowDimmed)
                .padding(horizontal = SwiftlyLookMetric.rowPadH.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyLookMetric.rowGap.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            LookRowLabel(title, colors, Modifier.weight(1f))
            SwiftlySwitch(isOn, onChange, colors.accent, title, enabled = enabled)
        }
    }
}

/** The hairline between two rows of the looks panel, set in from the start. */
@Composable
fun SwiftlyLookDivider(colors: SwiftlyLookColors, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(start = SwiftlyLookMetric.rowPadH.dp).height(SwiftlyTokens.Size.edgeLine.dp).background(colors.line))
}

// MARK: The drawn miniature

// LookCard.swift:480-575, the raw numbers of the drawn phone.
private val miniatureW = SwiftlyTokens.Size.lookMiniW.dp
private val miniatureH = SwiftlyTokens.Size.lookMiniH.dp
private val miniaturePad = SwiftlyTokens.Size.lookMiniPad.dp
private const val miniatureGlowHeight = 64f
private const val miniatureGlowInner = 0.34f
private const val miniatureGlowRadius = 0.75f
private const val miniatureTitleSize = 11f
private const val miniatureHeartSize = 10f
private const val miniatureRowSize = 7.5f
private val miniatureBarGrey = SwiftlyTokens.State.lookMiniBarGrey
private val miniatureBarRadius = SwiftlyTokens.Size.lookMiniBarRadius // LookCard.swift:567 (the miniature's tab-bar dots; no radius token is this small)

/**
 * A phone of 104 x 208 showing the home page in a look. Drawn, not a screenshot: the page title, a heart, a row, the bar, all
 * in the look's own colours. Its type scales with the picture, never with the text size. [corner] is the corner of the phone.
 */
@Composable
fun SwiftlyLookMiniature(
    colors: SwiftlyLookColors, title: String, row: String, heart: SwiftlyGlyphSlot, corner: Float, modifier: Modifier = Modifier,
) {
    val accent = colors.accent
    val shape = smoothRoundedShape(corner.dp)
    Box(
        modifier.size(miniatureW, miniatureH).clearAndSetSemantics { }.clip(shape).background(colors.page),
    ) {
        // EllipticalGradient from the top centre, radii at 0.75 of the frame (104 x 64).
        Box(
            Modifier.fillMaxWidth().height(miniatureGlowHeight.dp).drawBehind {
                val center = Offset(size.width / 2, 0f)
                val rx = size.width * miniatureGlowRadius
                val ry = size.height * miniatureGlowRadius
                val brush = Brush.radialGradient(listOf(accent.copy(alpha = accent.alpha * miniatureGlowInner), accent.copy(alpha = 0f)), center = center, radius = rx)
                withTransform({ scale(1f, ry / rx, pivot = center) }) { drawCircle(brush, radius = rx, center = center) }
            },
        )
        // The title the Start page has instead of a logo, at the scale of this picture.
        BasicText(title, Modifier.offset(miniaturePad, SwiftlyTokens.Size.lookMiniTitleY.dp), partDrawnText(miniatureTitleSize, TypeWeight.Bold).copy(color = colors.text))
        Box(Modifier.align(Alignment.TopEnd).padding(end = miniaturePad).offset(y = SwiftlyTokens.Size.lookMiniTagY.dp)) {
            DrawGlyph(heart, miniatureHeartSize.dp, colors.text)
        }
        BasicText(row, Modifier.offset(miniaturePad, SwiftlyTokens.Size.lookMiniRowY.dp), partDrawnText(miniatureRowSize, TypeWeight.Semibold).copy(color = colors.text), maxLines = 1)
        MiniPoster(SwiftlyTokens.Size.lookMiniHeroW.dp, SwiftlyTokens.Size.lookMiniHeroH.dp, SwiftlyTokens.Size.lookMiniHeroCorner.dp, colors, progress = 0.44f, accent = accent, modifier = Modifier.offset(miniaturePad, SwiftlyTokens.Size.lookMiniHeroY.dp))
        MiniPoster(SwiftlyTokens.Size.lookMiniThumbW.dp, SwiftlyTokens.Size.lookMiniThumbH.dp, SwiftlyTokens.Size.lookMiniThumbCorner.dp, colors, modifier = Modifier.offset(miniaturePad, SwiftlyTokens.Size.lookMiniThumbY.dp))
        MiniPoster(SwiftlyTokens.Size.lookMiniThumbW.dp, SwiftlyTokens.Size.lookMiniThumbH.dp, SwiftlyTokens.Size.lookMiniThumbCorner.dp, colors, modifier = Modifier.offset(SwiftlyTokens.Size.lookMiniThumbX.dp, SwiftlyTokens.Size.lookMiniThumbY.dp))
        Row(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(SwiftlyTokens.Size.lookMiniFootH.dp).drawBehind {
            drawRect(colors.line, size = androidx.compose.ui.geometry.Size(size.width, SwiftlyTokens.Size.edgeLine.dp.toPx()))
        }) {
            for (index in 0 until 4) {
                Box(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.Center) {
                    Box(
                        Modifier.size(SwiftlyTokens.Size.lookMiniDot.dp).background(
                            if (index == 0) accent else Color(miniatureBarGrey, miniatureBarGrey, miniatureBarGrey, 1f), smoothRoundedShape(miniatureBarRadius.dp),
                        ),
                    )
                }
            }
        }
        Box(Modifier.fillMaxSize().border(SwiftlyTokens.Size.edgeLine.dp, colors.text.copy(alpha = colors.text.alpha * SwiftlyTokens.State.lookMiniEdge), shape))
    }
}

@Composable
private fun MiniPoster(
    width: androidx.compose.ui.unit.Dp, height: androidx.compose.ui.unit.Dp, corner: androidx.compose.ui.unit.Dp, colors: SwiftlyLookColors,
    modifier: Modifier = Modifier, progress: Float? = null, accent: Color = Color.Transparent,
) {
    Box(
        modifier.size(width, height).clip(smoothRoundedShape(corner)).background(Brush.verticalGradient(listOf(colors.raised, colors.control))),
    ) {
        if (progress != null) {
            Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(SwiftlyTokens.Size.lookMiniProgress.dp).background(colors.text.copy(alpha = colors.text.alpha * SwiftlyTokens.State.lookMiniProgressAlpha))) {
                Box(Modifier.width(width * progress).fillMaxHeight().background(accent))
            }
        }
    }
}

// MARK: The fan of icons

/** One icon of the fan. */
class SwiftlyLookFanIcon(val name: String, val turn: Float, val drop: Float, val size: Float, val delay: Double)

/**
 * Five icons in a fan, bobbing gently. Plain repeating offsets on each icon, nothing that rebuilds the whole fan each frame. Still
 * when [stopped] or under Reduce Motion. [image] draws the app's icon of that name into the modifier it gets.
 */
@Composable
fun SwiftlyLookFan(
    icons: List<SwiftlyLookFanIcon>, stopped: Boolean, image: @Composable (name: String, modifier: Modifier) -> Unit,
    modifier: Modifier = Modifier, corner: Float = SwiftlyLookMetric.cardRadius,
) {
    val loops = SwiftlyLoop.runs(true, LocalReduceMotion.current, stopped)
    if (loops) DisposableEffect(Unit) { SwiftlyLoopTicker.join(); onDispose { SwiftlyLoopTicker.leave() } }
    Row(
        modifier.height(fanHeight.dp).padding(top = fanTop.dp).clearAndSetSemantics { },
        horizontalArrangement = Arrangement.spacedBy(fanOverlap.dp), verticalAlignment = Alignment.Top,
    ) {
        icons.forEachIndexed { index, icon ->
            val shape = smoothRoundedShape(corner.dp)
            Box(Modifier.zIndex(if (index == icons.size / 2) 2f else 0f).offset(y = icon.drop.dp)) {
                Box(
                    Modifier.graphicsLayer {
                        // The bob is read here, so a tick redraws the layer and does not recompose the fan.
                        translationY = if (loops) -fanBob.dp.toPx() * SwiftlyLoop.wave(SwiftlyLoopTicker.time - icon.delay, fanBobPeriod).toFloat() else 0f
                        rotationZ = icon.turn
                    }
                        // No blinking pick ring: it showed a selection nobody made, endlessly, on a page people visit often.
                        .shadow((fanShadow / 2).dp, shape, clip = false, ambientColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.Shadows.small.alpha), spotColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.Shadows.small.alpha))
                        .size(icon.size.dp).clip(shape),
                ) { image(icon.name, Modifier.fillMaxSize()) }
            }
        }
    }
}

// MARK: The overlapping look icons

/** Three look icons overlapping, the middle one larger and on top: the support card's picture. Fixed, no motion. */
@Composable
fun SwiftlyLookStack(icons: List<@Composable (Modifier) -> Unit>, modifier: Modifier = Modifier) {
    Row(modifier.clearAndSetSemantics { }, horizontalArrangement = Arrangement.spacedBy((-SwiftlyLookMetric.stackOverlap).dp), verticalAlignment = Alignment.CenterVertically) {
        icons.forEachIndexed { index, icon ->
            val middle = index == icons.size / 2
            val side = if (middle) SwiftlyLookMetric.stackMiddle else SwiftlyLookMetric.stackSide
            val shape = smoothRoundedShape((side * SwiftlyLookMetric.tileCorner).dp)
            Box(
                Modifier.zIndex(if (middle) 1f else 0f)
                    .shadow((stackShadow / 2).dp, shape, clip = false, ambientColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.Shadows.small.alpha), spotColor = SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.Shadows.small.alpha))
                    .size(side.dp).clip(shape),
            ) { icon(Modifier.fillMaxSize()) }
        }
    }
}
