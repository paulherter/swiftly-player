// Twin of the one step in Picture.swift (`reveal()`): a picture that arrives dissolves once over what stands in for it, in
// `motion.select` with the ease-out curve. A plain dissolve, so it also runs under Reduce Motion (the clock is the frame's, not
// Compose's animator scale). Coil's own crossfade is linear and takes no curve, so this painter stands in its place.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.runtime.RememberObserver
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isUnspecified
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.DefaultAlpha
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.IntSize
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import kotlin.math.roundToInt

object SwiftlyPictureFadeRules {
    /** `motion.select`: a picture's dissolve is as long as a small selection (`Picture.fadeDuration`). */
    val seconds: Float get() = SwiftlyTokens.Motion.select.response
    private val curve = SwiftlyPending.curveEaseOut.let { CubicBezierEasing(it[0], it[1], it[2], it[3]) }

    /** How much of the picture shows [elapsed] seconds after it arrived. */
    fun share(elapsed: Float): Float = if (seconds <= 0f) 1f else curve.transform((elapsed / seconds).coerceIn(0f, 1f))
}

/** Draws [end] dissolving once over [start] (the stand-in, `null`: over whatever lies behind). Fills its place and scales both itself. */
class SwiftlyPictureFade(
    private var start: Painter?,
    private val end: Painter,
    private val contentScale: ContentScale = ContentScale.Crop,
    private val alignment: Alignment = Alignment.Center,
) : Painter(), RememberObserver {
    private var tick by mutableIntStateOf(0)
    private var began = 0L
    private var settled = false
    private var paintAlpha = DefaultAlpha
    private var paintFilter: ColorFilter? = null

    override val intrinsicSize: Size get() = Size.Unspecified

    override fun applyAlpha(alpha: Float): Boolean { paintAlpha = alpha; return true }
    override fun applyColorFilter(colorFilter: ColorFilter?): Boolean { paintFilter = colorFilter; return true }

    override fun DrawScope.onDraw() {
        if (settled) { place(end, paintAlpha); return }
        val now = System.nanoTime()
        if (began == 0L) began = now
        val elapsed = (now - began) / 1_000_000_000f
        // The stand-in stays whole under the picture, so the surface never shows through in between.
        start?.let { place(it, paintAlpha) }
        place(end, paintAlpha * SwiftlyPictureFadeRules.share(elapsed))
        if (elapsed >= SwiftlyPictureFadeRules.seconds) { settled = true; start = null }
        tick++ // read and written while drawing: asks for the next frame
    }

    private fun DrawScope.place(painter: Painter, alpha: Float) {
        val own = painter.intrinsicSize
        val drawn = if (own.isUnspecified || own.isEmpty() || size.isEmpty()) size
            else contentScale.computeScaleFactor(own, size).let { Size(own.width * it.scaleX, own.height * it.scaleY) }
        val at = alignment.align(
            IntSize(drawn.width.roundToInt(), drawn.height.roundToInt()), IntSize(size.width.roundToInt(), size.height.roundToInt()), layoutDirection,
        )
        translate(at.x.toFloat(), at.y.toFloat()) { with(painter) { draw(drawn, alpha, paintFilter) } }
    }

    // The loaded picture may be an animated one that starts and stops with its place on the page.
    override fun onRemembered() { (end as? RememberObserver)?.onRemembered() }
    override fun onForgotten() { (end as? RememberObserver)?.onForgotten() }
    override fun onAbandoned() { (end as? RememberObserver)?.onAbandoned() }
}
