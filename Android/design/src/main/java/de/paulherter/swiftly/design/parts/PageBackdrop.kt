// Twin of Parts/PageBackdrop.swift: everything that sits behind a page's content and is not content (title background, top glow,
// album cover ground, the header veil). One part with modes; no page draws its own backdrop or writes a gradient stop.
// Differs from iOS: the glow is drawn with one scaled radial gradient per tone (SwiftUI EllipticalGradient has no Compose twin);
// "ignoresSafeArea(.top)" is the header's job here (SwiftlyPageHeader reaches under the status bar), not the veil's.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.Zero
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.BackdropStop
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlin.math.max
import kotlin.math.min

/** Which page the backdrop is for. */
enum class SwiftlyBackdropMode {
    /** A film's page: the header picture's colour with a long gradient into the ground; no blurred picture. */
    Movie,
    /** A series' page: the same background as a film's. */
    Series,
    /** An album or the playing screen: the cover's colour, darkened and running out into the ground. */
    Album,
    /** A main page: the look's glow at the top edge, going up with the content. */
    Home,
    /** The support page: the same glow, measured from the sheet's own top. */
    Support,
    /** A failed page: the same top glow in the error colour at `glow.error`. */
    Error,
    /** The header veil: real blur plus the dark tone, strength following the scroll. */
    Header;

    companion object {
        /** The header veil's strength for a scroll distance (points): full after `backdrop.header.full-scroll`. */
        fun headerStrength(scrolled: Float): Float = (scrolled / SwiftlyTokens.Backdrop.headerFullScroll).coerceIn(0f, 1f)

        /** Opacity of the tone under the veil for a veil strength: `backdrop.header.history-base` at rest, 1 at full. */
        fun headerHistory(strength: Float): Float {
            val base = SwiftlyTokens.Backdrop.headerHistoryBase
            return base + (1 - base) * strength
        }
    }
}

/** The look's tones for the top glow. The look itself lives in the app; the part gets its colours and strength. */
data class SwiftlyBackdropGlow(
    val tone: Color,
    /** The faint second tone, reaching to one side; `null`: one tone. */
    val tint: Color? = null,
    /** 0 to 1; 0 draws nothing. */
    val strength: Float,
)

/**
 * One page backdrop.
 *
 * @param since `.Movie` / `.Series`: height of the header picture; the page tint runs out below it.
 * @param strength `.Header`: the veil's strength 0 to 1 (blur and tone); `.Album`: the darkening's share.
 * @param history `.Header`: opacity of the plain tone laid over the veil; `null`: none. With `veil = false` it is the tone alone.
 * @param scrolled `.Home` / `.Support`: how far the page has scrolled (points); the glow goes up with it.
 * @param glow `.Home` / `.Support`: the look's tones and strength.
 * @param colour `.Movie` / `.Series` / `.Album`: the image colour (the page's own colour mesh or the cover's tone).
 */
@Composable
fun SwiftlyPageBackdrop(
    mode: SwiftlyBackdropMode,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    since: Dp = Dp.Zero,
    strength: Float = 1f,
    history: Float? = null,
    veil: Boolean = true,
    scrolled: Float = 0f,
    glow: SwiftlyBackdropGlow? = null,
    tone: Color = SwiftlyTokens.Colors.surfaceBase.color,
    colour: @Composable () -> Unit = {},
) {
    when (mode) {
        SwiftlyBackdropMode.Movie, SwiftlyBackdropMode.Series -> {
            // The image colour, running out into the page ground at `backdrop.title.run-out`; no blurred picture.
            Box(
                modifier.fillMaxWidth().height(since + SwiftlyTokens.Backdrop.titleRunOut.dp).clipToBounds()
                    .clearAndSetSemantics {},
                contentAlignment = Alignment.TopStart,
            ) { colour() }
        }
        SwiftlyBackdropMode.Album -> {
            // The cover's colour, darkened at the top by `backdrop.album.darken` and running out into the ground below.
            Box(modifier.clipToBounds().clearAndSetSemantics {}) {
                colour()
                Box(
                    Modifier.matchParentSize().background(
                        Brush.verticalGradient(listOf(tone.copy(alpha = SwiftlyTokens.Backdrop.albumDarken * strength), tone)),
                    ),
                )
            }
        }
        SwiftlyBackdropMode.Home -> SwiftlyBackdropGlowLayer(glow ?: SwiftlyBackdropGlow(Color.Transparent, null, 0f), device, scrolled, true, modifier)
        SwiftlyBackdropMode.Support -> SwiftlyBackdropGlowLayer(glow ?: SwiftlyBackdropGlow(Color.Transparent, null, 0f), device, scrolled, false, modifier)
        SwiftlyBackdropMode.Error -> SwiftlyBackdropGlowLayer(
            SwiftlyBackdropGlow(SwiftlyTokens.Colors.stateError.color, null, SwiftlyTokens.Glow.error), device, scrolled, true, modifier,
        )
        SwiftlyBackdropMode.Header -> HeaderVeil(modifier, device, strength, history, veil, tone)
    }
}

// MARK: Header veil

@Composable
private fun HeaderVeil(modifier: Modifier, device: SwiftlyDevice, strength: Float, history: Float?, veil: Boolean, tone: Color) {
    // Every device gets the glass veil (element-04); the desktop picks `head-fade-large` itself.
    if (device == SwiftlyDevice.Desktop) {
        Box(modifier.fillMaxWidth().wrapContentHeight(Alignment.Top, unbounded = true)) {
            SwiftlyEdgeBlur(SwiftlyEdge.Top, strength = strength, tone = tone, mode = SwiftlyEdgeMode.Large)
        }
        return
    }
    Box(modifier.fillMaxWidth().wrapContentHeight(Alignment.Top, unbounded = true)) {
        if (veil) {
            SwiftlyEdgeBlur(SwiftlyEdge.Top, strength = strength, tone = tone, mode = if (device == SwiftlyDevice.Tv) SwiftlyEdgeMode.Large else SwiftlyEdgeMode.Phone)
        }
        // The plain tone only where there is no blur (mood pages); over the blur it was a second dark band (measured).
        if (history != null && !veil) {
            Box(
                Modifier.fillMaxWidth().height(SwiftlyEdgeFade.height(SwiftlyEdge.Top))
                    .graphicsLayer { alpha = history }
                    .background(SwiftlyEdgeFade.toneBrush(SwiftlyEdge.Top, tone)),
            )
        }
    }
}

// MARK: Glow

/**
 * A plain elliptical gradient, drawn once: no real-time blur, no mask. Anchored to the screen's top (or to its own top) and
 * moving up with the scroll, so it starts behind the status bar whatever the view it hangs on. Takes no layout height.
 */
@Composable
internal fun SwiftlyBackdropGlowLayer(glow: SwiftlyBackdropGlow, device: SwiftlyDevice, scrolled: Float, anchoredToScreen: Boolean, modifier: Modifier = Modifier) {
    var windowTop by remember { mutableFloatStateOf(0f) }
    val density = LocalDensity.current
    val scrolledPx = with(density) { scrolled.dp.toPx() }
    Layout(
        content = { Box(Modifier.drawBehind { if (glow.strength > 0f) drawGlow(glow, device) }.clearAndSetSemantics {}) },
        // Read in the layer block (draw phase), not in composition: the glow follows the screen and the scroll without recomposing.
        modifier = modifier.fillMaxWidth()
            .onGloballyPositioned { windowTop = it.positionInWindow().y }
            .graphicsLayer { translationY = -(if (anchoredToScreen) windowTop else 0f) - scrolledPx },
    ) { measurables, c ->
        val w = c.maxWidth
        val reach = swiftlyGlowReach(device, w.toDp().value).dp.roundToPx()
        val p = measurables[0].measure(Constraints.fixed(w, reach))
        layout(w, 0) { p.place(0, 0) }
    }
}

/** The reach of the glow downward, points; never deeper than the TV's, so a wide page keeps about the phone's share. */
fun swiftlyGlowReach(device: SwiftlyDevice, widthPt: Float): Float =
    if (device == SwiftlyDevice.Tv) SwiftlyTokens.Backdrop.glowReachTv
    else min(max(widthPt, SwiftlyTokens.Backdrop.glowReachMinWidth) * SwiftlyTokens.Backdrop.glowReach, SwiftlyTokens.Backdrop.glowReachTv)

// The art frame of the SwiftUI glow is `glowWidth` x the screen wide and twice the reach high, its ellipses end at a share of it.
private fun DrawScope.drawGlow(glow: SwiftlyBackdropGlow, device: SwiftlyDevice) {
    val w = size.width
    val reach = size.height
    val artW = w * SwiftlyTokens.Backdrop.glowWidth
    val artH = reach * 2
    glow.tint?.let {
        // Centre at the art frame's top trailing corner.
        ellipse(SwiftlyTokens.Backdrop.glowTint, it, glow.strength, Offset(w / 2 + artW / 2, 0f),
            artW * SwiftlyTokens.Backdrop.glowTintRadius, artH * SwiftlyTokens.Backdrop.glowTintRadius)
    }
    ellipse(SwiftlyTokens.Backdrop.glowMain, glow.tone, glow.strength, Offset(w / 2, 0f),
        artW * SwiftlyTokens.Backdrop.glowMainRadius, artH * SwiftlyTokens.Backdrop.glowMainRadius)
}

/** One radial gradient squeezed to the ellipse rx x ry (a circle of rx, scaled in y). */
private fun DrawScope.ellipse(curve: List<BackdropStop>, color: Color, strength: Float, center: Offset, rx: Float, ry: Float) {
    if (rx <= 0f || ry <= 0f) return
    val brush = Brush.radialGradient(
        colorStops = curve.map { it.at to color.copy(alpha = (color.alpha * strength * it.alpha).coerceIn(0f, 1f)) }.toTypedArray(),
        center = center, radius = rx,
    )
    withTransform({ scale(1f, ry / rx, pivot = center) }) { drawCircle(brush, radius = rx, center = center) }
}

// MARK: Fades

/** Which way a curve runs across the filled area. */
enum class SwiftlyCurveDirection { TopToBottom, BottomToTop, LeadingToTrailing }

/** The fade curves of the backdrop tokens as gradients and masks. */
object SwiftlyBackdropCurve {
    /** A curve as a gradient of black (for masks) by its alpha. */
    fun brush(stops: List<BackdropStop>, direction: SwiftlyCurveDirection, extent: Float = Float.POSITIVE_INFINITY): Brush {
        val flip = direction == SwiftlyCurveDirection.BottomToTop
        val list = stops.map { (if (flip) 1f - it.at else it.at) to SwiftlyTokens.Colors.baseBlack.color.copy(alpha = it.alpha) }.let { if (flip) it.reversed() else it }.toTypedArray()
        return if (direction == SwiftlyCurveDirection.LeadingToTrailing) Brush.horizontalGradient(colorStops = list, startX = 0f, endX = extent)
        else Brush.verticalGradient(colorStops = list, startY = 0f, endY = extent)
    }
}

/** How a picture that sits at one side of a page fades into the page. */
enum class SwiftlyBackdropFade {
    /** A picture on the right of a detail page (desktop, TV): out to the left and down. */
    Side,
    /** The header picture of the wide title page (pad): out to the left and downward. */
    Hero,
}

/** Fades a picture into the page with the tokens' curves, as a **mask**, not a paint-over: what lies behind shows through. */
fun Modifier.swiftlyBackdropFade(fade: SwiftlyBackdropFade): Modifier {
    val across = if (fade == SwiftlyBackdropFade.Side) SwiftlyTokens.Backdrop.sideAcross else SwiftlyTokens.Backdrop.heroAcross
    val other = if (fade == SwiftlyBackdropFade.Side) SwiftlyTokens.Backdrop.sideDown else SwiftlyTokens.Backdrop.heroUp
    val otherDirection = if (fade == SwiftlyBackdropFade.Side) SwiftlyCurveDirection.TopToBottom else SwiftlyCurveDirection.BottomToTop
    return graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        drawRect(SwiftlyBackdropCurve.brush(across, SwiftlyCurveDirection.LeadingToTrailing, size.width), blendMode = BlendMode.DstIn)
        drawRect(SwiftlyBackdropCurve.brush(other, otherDirection, size.height), blendMode = BlendMode.DstIn)
    }
}

/** Content that fades under a subpage header by the `backdrop.header.under` curve. */
fun Modifier.swiftlyFadeUnderHeader(): Modifier =
    graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        val h = SwiftlyTokens.Backdrop.headerUnderHeight.dp.toPx()
        drawRect(
            SwiftlyBackdropCurve.brush(SwiftlyTokens.Backdrop.headerUnder, SwiftlyCurveDirection.TopToBottom, h),
            size = Size(size.width, h), blendMode = BlendMode.DstIn,
        )
    }

// MARK: Error glow owner

/**
 * `true` inside a page frame that already draws the error glow at its top (`.Error` backdrop); a status page then does not
 * lay a second one over it. (`swiftlyPageOwnsErrorGlow`.)
 */
val LocalSwiftlyPageOwnsErrorGlow = compositionLocalOf { false }
