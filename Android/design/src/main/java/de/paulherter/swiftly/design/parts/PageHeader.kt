// Twin of Parts/PageHeader.swift: the glass veil at the top of every page, the big title that leaves with the content, the small
// title that takes its place, and the way back on a pushed page, as ONE part with modes (`tab`, `pushed`, stacked, pinned).
// Differs from iOS: SwiftUI's `offset` moves the drawing but not the layout, so the glass and the small title stay where they are;
// here that is a `graphicsLayer` translation of the content next to the glass in one Box. The header reaches up under the status
// bar itself (`underStatusBar`), where SwiftUI's veil does `ignoresSafeArea(.top)`. Share uses the system chooser
// (`Intent.createChooser`), not an Apple share sheet. Icons come in as slots (`SwiftlyGlyphSlot`), the package draws none.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.layout.wrapContentHeight
import de.paulherter.swiftly.design.Zero
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import android.app.Activity
import android.content.Context
import android.content.Intent
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.SwiftlyVisibility
import de.paulherter.swiftly.design.motion

/**
 * An icon the app draws (the package draws no symbol set). Same convention as the buttons: it reads its colour from
 * `LocalContentColor` and its point size from `LocalSwiftlyGlyphSize`; a part sets both through [DrawGlyph].
 */
typealias SwiftlyGlyphSlot = @Composable () -> Unit

/** Draws an icon slot at [size] points in [tint]. */
@Composable
internal fun DrawGlyph(glyph: SwiftlyGlyphSlot, size: Dp, tint: Color) {
    CompositionLocalProvider(LocalContentColor provides tint, LocalSwiftlyGlyphSize provides size.value) { glyph() }
}

// MARK: Press (shared by the parts of this batch)

/** The press scales of `SwiftlyPressStyle.Kind`. */
internal enum class PressKind(val scale: Float) {
    Standard(SwiftlyTokens.State.pressedScale), Wide(SwiftlyTokens.State.pressedScaleWide), Mini(SwiftlyTokens.State.pressedMini),
    Glyph(SwiftlyTokens.State.pressedGlyph), Glass(SwiftlyTokens.State.pressedGlass),
}

/**
 * A tap with the package's press feel: scale down at once on touch-down, spring back on release (`SwiftlyPressStyle`). Under
 * Reduce Motion there is no scale. [label] is the spoken name (`accessibilityLabel`).
 */
internal fun Modifier.pressTap(
    kind: PressKind = PressKind.Standard, enabled: Boolean = true, label: String? = null, role: Role? = Role.Button, onClick: () -> Unit,
): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val reduce = LocalReduceMotion.current
    val scale by animateFloatAsState(
        if (pressed && !reduce) kind.scale else 1f,
        if (pressed) motion<Float>(SwiftlyMotion.Role.Instant) else motion<Float>(SwiftlyMotion.Role.Press), label = "pressTap",
    )
    this.graphicsLayer { scaleX = scale; scaleY = scale }
        .clickable(interactionSource = source, indication = null, enabled = enabled, role = role, onClick = onClick)
        .then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier)
}

// MARK: Modes and small types

/** What the header is for. */
enum class SwiftlyHeaderMode {
    /** A root page of a tab: the big title (and the page's own controls), then, scrolled, the small title over the glass. */
    Tab,
    /** A page one level deeper: the way back and the title, pinned; the glass comes up with the scroll. */
    Pushed,
}

/** How the tone under the veil follows the scroll. */
enum class SwiftlyHeaderHistory {
    /** No plain tone under the veil. */
    None,
    /** The tone grows with the veil (strength 0 to 1). */
    Scroll,
    /** The tone stands at `backdrop.header.history-base` at rest and grows to 1 with the veil. */
    Resting,
}

/**
 * The small title of a scrolled tab header. [onSwitch] is set only where the page offers a switch (the library switch): then the
 * title is a button with [switchIcon] after it, else plain text.
 */
class SwiftlyHeaderCompact(val text: String, val switchIcon: SwiftlyGlyphSlot? = null, val onSwitch: (() -> Unit)? = null)

/** Which title a header shows. */
enum class SwiftlyHeaderTitleStyle {
    /** `title.large`: the root page's title. */
    Large,
    /** `title.subpage`: the pushed page's title. */
    Subpage,
}

/** Values the header needs that no design token names yet. */
object SwiftlyHeaderTheme {
    /** Room between the header's last row and the content under it. */
    const val bottom: Float = 12f
    /** How far a stacked pushed header follows the finger: past this the big title is far above the bar. */
    const val stackedTravel: Float = 120f
}

/** Pure rules, apart from the view so a test can read them. */
object SwiftlyPageHeaderRules {
    /**
     * **The header's glass is blur-led** (design decision): the veil's own tone sits on the blur, no second plain tone over it.
     */
    val glassHistory: SwiftlyHeaderHistory = SwiftlyHeaderHistory.None

    /** The small title's opacity for the finger's path: it starts where the big title has left its line. */
    fun compactOpacity(scrolled: Float): Float {
        val from = SwiftlyTokens.Backdrop.headerCompactFrom
        val span = SwiftlyTokens.Backdrop.headerCompactSpan
        return ((scrolled - from) / span).coerceIn(0f, 1f)
    }

    /** The big title's opacity: gone by the time the small one starts (half a span before), one title at a time. */
    fun bigOpacity(scrolled: Float): Float {
        val end = SwiftlyTokens.Backdrop.headerCompactFrom
        val start = end - SwiftlyTokens.Backdrop.headerCompactSpan / 2
        return 1f - ((scrolled - start) / (end - start)).coerceIn(0f, 1f)
    }
}

// MARK: Title

/** A one-line title in the header's own line height, at every system text size. */
@Composable
fun SwiftlyHeaderTitle(text: String, style: SwiftlyHeaderTitleStyle = SwiftlyHeaderTitleStyle.Large, modifier: Modifier = Modifier) {
    val token = titleToken(style)
    // The header is laid out on this line height: the title keeps its size at every system text size instead of growing out of
    // its row into the back arrow.
    SwiftlyTextScales(false) {
        BasicText(
            // Measured free inside that height: with it as the limit the text counts as overflowing and is cut there, through the g and p.
            text, modifier.height(token.lineHeight.dp).wrapContentHeight(Alignment.Top, unbounded = true).semantics { heading() },
            style = partText(token).copy(color = SwiftlyTokens.Colors.textPrimary.color), maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

internal fun titleToken(style: SwiftlyHeaderTitleStyle): TypeToken =
    if (style == SwiftlyHeaderTitleStyle.Large) SwiftlyTokens.TypeScale.titleTab else SwiftlyTokens.TypeScale.titleSubpage

// MARK: Glass

/**
 * **The glass.** The single entry for the header veil on every device: pages and bars that need the fade ask for it here.
 * [strength] 0 (none) to 1 (full); [history] opacity of the plain tone laid over the veil; [veil] `false` draws the plain tone
 * alone (no blur): mood pages whose colour must not turn grey.
 */
@Composable
fun SwiftlyHeaderGlass(
    strength: Float, modifier: Modifier = Modifier, device: SwiftlyDevice = SwiftlyDevice.current, history: Float? = null, veil: Boolean = true,
) {
    SwiftlyPageBackdrop(SwiftlyBackdropMode.Header, modifier, device = device, strength = strength, history = history, veil = veil)
}

/** The veil for a scroll distance (points), as every header derives it. */
@Composable
fun SwiftlyHeaderGlass(
    scrolled: Float, modifier: Modifier = Modifier, device: SwiftlyDevice = SwiftlyDevice.current,
    history: SwiftlyHeaderHistory = SwiftlyHeaderHistory.Scroll,
) {
    val strength = SwiftlyBackdropMode.headerStrength(scrolled)
    val plain = when (history) {
        SwiftlyHeaderHistory.None -> null
        SwiftlyHeaderHistory.Scroll -> strength
        SwiftlyHeaderHistory.Resting -> SwiftlyBackdropMode.headerHistory(strength)
    }
    SwiftlyHeaderGlass(strength, modifier, device, plain)
}

// MARK: Header

/**
 * **The header.** Rows of the title line plus what hangs under it (search field, the page's own rows), with the glass.
 *
 * - `Tab`: [title] and [trail] on one line. With [away] the whole header leaves with the finger ([scrolled] is the finger's whole
 *   path) and the glass stays: the small title ([compact]) fades in over it. Without [away] the header stays and only the glass
 *   comes up.
 * - `Pushed`: [lead] (the way back), [title], [trail]; pinned. With [stacked] the way back has its own line, pinned exactly where
 *   it stands without a title, and the big title stands under it and leaves with the content; the small title ([compact]) fades
 *   into the bar like on a tab page.
 * - `Pushed` with [pinned]: one row only, the way back left, [trail] right and the small title ([compact]) in the middle from the
 *   start; it never moves (titles always stand at a fixed position).
 *
 * [glass] `false`: this header stands above the scroll area and has no veil of its own. [showsRow] `false` hides the title line
 * (the search state) while [below] stays. [top] is room above the line, [rowBottom] between the line and [below].
 * [underStatusBar]: the header sits at the top of the screen, so its box and veil reach up under the status bar (turn it off for a
 * header inside a sheet).
 */
@Composable
fun SwiftlyPageHeader(
    mode: SwiftlyHeaderMode,
    leadingInset: Dp,
    trailingInset: Dp,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    scrolled: Float = 0f,
    /** The distance the veil alone answers to: a wide page's veil comes by time, while its title still follows the finger. */
    veilScrolled: Float = scrolled,
    away: Boolean = false,
    glass: Boolean = true,
    showsRow: Boolean = true,
    stacked: Boolean = false,
    pinned: Boolean = false,
    compact: SwiftlyHeaderCompact? = null,
    top: Dp = Dp.Zero,
    bottom: Dp = SwiftlyHeaderTheme.bottom.dp,
    rowBottom: Dp = Dp.Zero,
    underStatusBar: Boolean = true,
    /**
     * A row above the title line, inside the glass (the wide layout's search field and profile picture). On a pushed page it brings the way
     * back itself: the title stands under it with [trail] at its end and leaves with the finger, no small title follows.
     */
    above: (@Composable () -> Unit)? = null,
    lead: @Composable () -> Unit = {},
    trail: @Composable () -> Unit = {},
    below: @Composable () -> Unit = {},
    title: @Composable () -> Unit,
) {
    val isAway = away && mode == SwiftlyHeaderMode.Tab
    val isPinned = pinned && mode == SwiftlyHeaderMode.Pushed
    val isStacked = (stacked || pinned) && mode == SwiftlyHeaderMode.Pushed
    val inset = if (underStatusBar) WindowInsets.statusBars.asPaddingValues().calculateTopPadding() else Dp.Zero
    val density = LocalDensity.current
    // The header's buttons stand under its veil: their glass takes the veil's tone at their height (see `SwiftlyGlassVeil`).
    val headerTop = remember { FloatArray(1) }
    val scrolledNow by androidx.compose.runtime.rememberUpdatedState(veilScrolled)
    val veil = remember { SwiftlyGlassVeil(strength = { SwiftlyBackdropMode.headerStrength(scrolledNow) }, edgePx = { headerTop[0] }) }
    Box(modifier.fillMaxWidth().onGloballyPositioned { headerTop[0] = it.boundsInRoot().top }) {
    androidx.compose.runtime.CompositionLocalProvider(LocalSwiftlyGlassVeil provides if (glass) veil else LocalSwiftlyGlassVeil.current) {
        if (above != null && mode == SwiftlyHeaderMode.Pushed) {
            TopRowBody(device, scrolled, veilScrolled, glass, showsRow, leadingInset, trailingInset, inset, top, bottom, above, trail, below, title)
        } else if (isStacked) {
            StackedBody(
                mode, device, scrolled, veilScrolled, isPinned, glass, showsRow, compact, leadingInset, trailingInset, inset, top, bottom,
                lead, trail, title,
            )
        } else {
            val lineScrollPx = with(density) { (if (isAway) scrolled else 0f).dp.toPx() }
            // Behind the header while it stays; when it leaves, the veil is fixed in the compact bar instead.
            if (!isAway && glass) {
                SwiftlyHeaderGlass(veilScrolled, Modifier.matchParentSize(), device, SwiftlyPageHeaderRules.glassHistory)
            }
            Column(
                Modifier.fillMaxWidth()
                    .padding(start = leadingInset, end = trailingInset, top = inset + top, bottom = bottom)
                    .graphicsLayer { translationY = -lineScrollPx },
            ) {
                above?.invoke()
                SwiftlyVisibility(showsRow, enter = fadeIn(rowFade()), exit = fadeOut(rowFade())) {
                    Box(Modifier.padding(bottom = rowBottom)) { HeaderRow(mode, lead, trail, title) }
                }
                below()
            }
            if (isAway) CompactBar(device, scrolled, veilScrolled, compact, inset, Modifier.matchParentSize())
        }
    }
    }
}

/** The row appearing or leaving: the standard role (springs and the reduced fade are finite). */
@Composable
private fun rowFade(): FiniteAnimationSpec<Float> = motion<Float>(SwiftlyMotion.Role.Standard)

@Composable
private fun HeaderRow(mode: SwiftlyHeaderMode, lead: @Composable () -> Unit, trail: @Composable () -> Unit, title: @Composable () -> Unit) {
    when (mode) {
        // Centred, so the title and the page's controls sit on one line.
        SwiftlyHeaderMode.Tab -> Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { title() }
            SwiftlyFixedHeightType { trail() }
        }
        SwiftlyHeaderMode.Pushed -> Row(
            Modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.controlHeight.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            SwiftlyFixedHeightType { lead() }
            Box(Modifier.weight(1f)) { title() }
            SwiftlyFixedHeightType { trail() }
        }
    }
}

/** A pushed page of a wide window: the window's top row pinned, under it the big title and the page's own control on one line. */
@Composable
private fun androidx.compose.foundation.layout.BoxScope.TopRowBody(
    device: SwiftlyDevice, scrolled: Float, veilScrolled: Float, glass: Boolean, showsRow: Boolean,
    leadingInset: Dp, trailingInset: Dp, inset: Dp, top: Dp, bottom: Dp,
    row: @Composable () -> Unit, trail: @Composable () -> Unit, below: @Composable () -> Unit, title: @Composable () -> Unit,
) {
    val scrolledPx = with(LocalDensity.current) { scrolled.dp.toPx() }
    val gone = SwiftlyTokens.Backdrop.headerCompactFrom
    if (glass) SwiftlyHeaderGlass(veilScrolled, Modifier.matchParentSize(), device, SwiftlyPageHeaderRules.glassHistory)
    Column(Modifier.fillMaxWidth().padding(start = leadingInset, end = trailingInset, top = inset + top, bottom = bottom)) {
        Box(Modifier.height(SwiftlyTopRow.height))
        if (showsRow) Row(
            Modifier.fillMaxWidth().padding(top = SwiftlyTopRow.titleTop),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).graphicsLayer { translationY = -scrolledPx; alpha = 1f - (scrolled / gone).coerceIn(0f, 1f) }) { title() }
            SwiftlyFixedHeightType { trail() }
        }
        below()
    }
    Box(Modifier.align(Alignment.TopStart).fillMaxWidth().padding(start = leadingInset, end = trailingInset, top = inset + top)) { row() }
}

/**
 * The stacked pushed header. The bar (the way back's row, the same as the unstacked pushed header's row, inset and glass) is
 * pinned and drawn above; the big title is laid out under it and travels up with the finger, under the bar.
 */
@Composable
private fun androidx.compose.foundation.layout.BoxScope.StackedBody(
    mode: SwiftlyHeaderMode, device: SwiftlyDevice, scrolled: Float, veilScrolled: Float, pinned: Boolean, glass: Boolean, showsRow: Boolean,
    compact: SwiftlyHeaderCompact?, leadingInset: Dp, trailingInset: Dp, inset: Dp, top: Dp, bottom: Dp,
    lead: @Composable () -> Unit, trail: @Composable () -> Unit, title: @Composable () -> Unit,
) {
    check(mode == SwiftlyHeaderMode.Pushed)
    val density = LocalDensity.current
    val shown = if (pinned) 1f else SwiftlyPageHeaderRules.compactOpacity(scrolled)
    var leadWidth by remember { mutableStateOf(Dp.Zero) }
    var trailWidth by remember { mutableStateOf(Dp.Zero) }
    val scrolledPx = with(density) { scrolled.dp.toPx() }
    val bigAlpha = SwiftlyPageHeaderRules.bigOpacity(scrolled)
    Column(Modifier.fillMaxWidth().padding(start = leadingInset, end = trailingInset, top = inset + top, bottom = bottom)) {
        Box(Modifier.height(SwiftlyTokens.Size.controlHeight.dp))
        SwiftlyVisibility(showsRow && !pinned, enter = fadeIn(rowFade()), exit = fadeOut(rowFade())) {
            Box(
                Modifier.padding(start = (SwiftlyTokens.Spacing.page.dp - leadingInset).coerceAtLeast(Dp.Zero))
                    // Hands over to the small title: gone before it starts, so the bar never shows two titles at once.
                    .graphicsLayer { translationY = -scrolledPx; alpha = bigAlpha },
            ) { title() }
        }
    }
    if (glass) SwiftlyHeaderGlass(veilScrolled, Modifier.matchParentSize(), device, SwiftlyPageHeaderRules.glassHistory)
    Box(
        Modifier.align(Alignment.TopStart).fillMaxWidth()
            .padding(start = leadingInset, end = trailingInset, top = inset + top, bottom = bottom),
    ) {
        // Each side measured on its own: a measure over several buttons would stack them in one place.
        Row(
            Modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.controlHeight.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                Modifier.onSizeChanged { leadWidth = with(density) { it.width.toDp() } },
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically,
            ) { SwiftlyFixedHeightType { lead() } }
            Box(Modifier.weight(1f))
            Row(
                Modifier.onSizeChanged { trailWidth = with(density) { it.width.toDp() } },
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically,
            ) { SwiftlyFixedHeightType { trail() } }
        }
        if (compact != null) {
            // One line between the buttons, cut at the end; never under the back arrow or the heart.
            Box(
                Modifier.barLine().padding(horizontal = maxOf(leadWidth, trailWidth) + SwiftlyTokens.Spacing.xs.dp)
                    .alpha(shown).then(if (shown < 0.5f) Modifier.clearAndSetSemantics {} else Modifier),
                contentAlignment = Alignment.Center,
            ) { SwiftlyHeaderCompactLabel(compact, enabled = shown > 0.5f) }
        }
    }
}

/** The compact title's line: the bar's height, as wide as the room between the buttons. */
private fun Modifier.barLine(): Modifier = this.fillMaxWidth().height(SwiftlyTokens.Size.controlHeight.dp)

/**
 * The fixed part of a header that leaves: the same glass as every other header (blur and the design's tone, growing with the
 * scroll) and the small title on it.
 */
@Composable
private fun CompactBar(device: SwiftlyDevice, scrolled: Float, veilScrolled: Float, compact: SwiftlyHeaderCompact?, inset: Dp, modifier: Modifier) {
    val shown = SwiftlyPageHeaderRules.compactOpacity(scrolled)
    Box(modifier) {
        SwiftlyHeaderGlass(veilScrolled, Modifier.matchParentSize(), device, SwiftlyPageHeaderRules.glassHistory)
        if (compact != null) {
            Box(
                Modifier.align(Alignment.TopCenter).fillMaxWidth().padding(top = inset).height(SwiftlyTokens.Size.controlHeight.dp)
                    .alpha(shown).then(if (shown < 0.5f) Modifier.clearAndSetSemantics {} else Modifier),
                contentAlignment = Alignment.Center,
            ) { SwiftlyHeaderCompactLabel(compact, enabled = shown > 0.5f) }
        }
    }
}

/** The small title, as text or as the switch button. [enabled] is the hit-testing: off while the label is still fading in. */
@Composable
fun SwiftlyHeaderCompactLabel(compact: SwiftlyHeaderCompact, modifier: Modifier = Modifier, enabled: Boolean = true) {
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        val text: @Composable () -> Unit = {
            BasicText(
                compact.text,
                style = partText(SwiftlyTokens.TypeScale.headingCategory).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        val onSwitch = compact.onSwitch
        if (onSwitch != null) {
            Row(
                modifier.padding(horizontal = SwiftlyTokens.Spacing.md.dp).height(SwiftlyTokens.Size.controlHeight.dp)
                    .pressTap(enabled = enabled, onClick = onSwitch),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                text()
                compact.switchIcon?.let { DrawGlyph(it, SwiftlyPartsTheme.iconGlyph.dp, SwiftlyTokens.Colors.textSecondary.color) }
            }
        } else {
            Box(modifier) { text() }
        }
    }
}

// MARK: Header buttons

/** What a header button's glyph stands on. */
enum class SwiftlyHeaderSurface {
    /** The bare glyph on the page (subpages over a plain background). */
    Bare,
    /** The player's glass circle: over a hero picture, where a bare arrow drowns on bright frames. The hit area stays 44. */
    Glass,
}

/**
 * The way back of a pushed page: a bare chevron glyph (no surface) in a 44 pt hit area, with the press scale. The glyph and its
 * spoken [label] come from the app (icon set, wording). Predictive back stays the system's; this is the on-screen arrow.
 */
@Composable
fun SwiftlyBackButton(
    glyph: SwiftlyGlyphSlot, label: String, modifier: Modifier = Modifier, surface: SwiftlyHeaderSurface = SwiftlyHeaderSurface.Bare,
    perform: () -> Unit,
) {
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
    SwiftlyFixedHeightType {
        // A chevron's weight sits right of its box: on a disc it is moved left to look centred.
        SwiftlyHeaderGlyph(
            glyph, modifier.pressTap(label = label, onClick = perform), surface,
            optical = if (surface == SwiftlyHeaderSurface.Glass) -SwiftlyPending.chevronOptical else 0f,
        )
    }
}

/**
 * The bare glyph of a header button (the way back, the share arrow): no surface, the icon glyph size, in a 44 pt hit area. One
 * drawing for both sides of the bar, so the two arrows never drift apart in size or weight.
 */
@Composable
fun SwiftlyHeaderGlyph(
    glyph: SwiftlyGlyphSlot, modifier: Modifier = Modifier, surface: SwiftlyHeaderSurface = SwiftlyHeaderSurface.Bare,
    optical: Float = 0f, opticalY: Float = 0f,
) {
    // The same 44 pt target; the glass circle is the player's 40 pt disc inside it. In the wide window's top row the disc is the target.
    val inTopRow = LocalSwiftlyTopDisc.current
    Box(modifier.size(if (inTopRow) SwiftlyTopRow.height else SwiftlyTokens.Size.controlHeight.dp), contentAlignment = Alignment.Center) {
        if (surface == SwiftlyHeaderSurface.Glass) {
            Box(Modifier.size(if (inTopRow) SwiftlyTopRow.height else SwiftlyTokens.Size.playerGlass.dp).swiftlyGlass(SwiftlyGlass.Level.Knopf, CircleShape))
        }
        Box(Modifier.offset(optical.dp, opticalY.dp)) { DrawGlyph(glyph, SwiftlyPartsTheme.iconGlyph.dp, (if (surface == SwiftlyHeaderSurface.Glass) SwiftlyTokens.Colors.textOnGlass else SwiftlyTokens.Colors.textPrimary).color) }
    }
}

/**
 * The share action on the right of a pushed header: the way back's twin (same bare glyph, hit area and press), but it hands a
 * link to the system chooser (Android's share sheet).
 */
@Composable
fun SwiftlyShareButton(
    url: String, subject: String, glyph: SwiftlyGlyphSlot, label: String, modifier: Modifier = Modifier,
    surface: SwiftlyHeaderSurface = SwiftlyHeaderSurface.Bare,
) {
    val context = LocalContext.current
    SwiftlyFixedHeightType {
        // The share glyph's weight sits low (an open box under the arrow): on a disc it moves up to look centred.
        SwiftlyHeaderGlyph(
            glyph, modifier.pressTap(label = label) { share(context, url, subject, label) }, surface,
            opticalY = if (surface == SwiftlyHeaderSurface.Glass) -SwiftlyPending.shareOptical else 0f,
        )
    }
}

private fun share(context: Context, url: String, subject: String, label: String) {
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, subject).putExtra(Intent.EXTRA_TEXT, url)
    val chooser = Intent.createChooser(send, label)
    if (context !is Activity) chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(chooser)
}
