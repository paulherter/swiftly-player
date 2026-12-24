// The scroll feel of the Apple app, which SwiftUI gets from the system: at its edge a list does not stretch its content (Android's
// effect) but gives way under the finger and springs back, and a fling runs out exponentially. Twin of `UIScrollView`: the rubber
// band is the sheet's formula (`SwiftlySheetPhysics.rubber`), the run-out is `DecelerationRate.normal`.
//
// Use: `LocalOverscrollFactory provides SwiftlyRubberBandFactory` once at the root of a touch window gives every list the band. There
// is no such local for the fling, so a list passes `flingBehavior = rememberSwiftlyFling()` itself. A page whose header picture grows
// with the pull remembers its own band and hands it to `verticalScroll` and `rememberHeroTop`.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.DecayAnimationSpec
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.animateDecay
import androidx.compose.animation.core.animateTo
import androidx.compose.animation.core.exponentialDecay
import androidx.compose.animation.core.spring
import androidx.compose.foundation.OverscrollEffect
import androidx.compose.foundation.OverscrollFactory
import androidx.compose.foundation.gestures.FlingBehavior
import androidx.compose.foundation.gestures.ScrollScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.LayoutModifierNode
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Velocity
import de.paulherter.swiftly.design.FullDuration
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.sign
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The numbers of `UIScrollView`, apart from the effect so a test can read them. Lengths in px. */
object SwiftlyScrollPhysics {
    /** `UIScrollView.DecelerationRate.normal`: what is left of the speed after each millisecond. */
    const val Deceleration = 0.998f
    /** Below this speed (points per second) a fling has stopped: its last two or three points would take over a second. */
    const val StopSpeed = 5f
    /** The way back from beyond the edge: critically damped, so it never swings past the edge. */
    const val BounceStiffness = 100f
    /** What a frame may leave over at an edge from rounding alone. */
    const val Rounding = 0.5f

    /** Compose's `exponentialDecay` has the friction 4.2 per second; this multiplier turns it into [Deceleration]. */
    val frictionMultiplier: Float get() = (-1000f * ln(Deceleration)) / 4.2f

    /** The way a fling of [velocity] (px per second) still goes until it has run out. */
    fun runOut(velocity: Float): Float = velocity / 1000f * Deceleration / (1f - Deceleration)

    /** How far the content stands beyond the edge after [travel] of finger way, in a view of [length]. */
    fun shown(travel: Float, length: Float): Float = sign(travel) * SwiftlySheetPhysics.rubber(abs(travel), length)

    /** The finger way behind [shown]: the inverse, so a finger that catches the content on its way back holds it where it is. */
    fun travel(shown: Float, length: Float): Float {
        val d = max(length, 1f)
        val s = abs(shown).coerceAtMost(d * 0.999f)
        return sign(shown) * (s / (d - s)) * d / SwiftlyPartsTheme.sheetRubber
    }

    /** The share of the finger's speed the content has at [shown]. */
    fun speedShare(shown: Float, length: Float): Float {
        val rest = 1f - (abs(shown) / max(length, 1f)).coerceIn(0f, 1f)
        return SwiftlyPartsTheme.sheetRubber * rest * rest
    }

    fun bounce(): SpringSpec<Float> = spring(dampingRatio = 1f, stiffness = BounceStiffness, visibilityThreshold = 0.5f)
}

/** One axis of the band: where the content stands beyond its edge. Every touch takes a running spring over where it is. */
class SwiftlyBand {
    /** Px beyond the edge, positive to the right or down. */
    var shown by mutableFloatStateOf(0f)
        private set
    /** The view's length on this axis, in px. */
    internal var length = 1f
    private var turn = 0

    /** Takes from [delta] what brings the content back to its edge; returns that part. */
    internal fun giveBack(delta: Float): Float {
        if (shown == 0f || delta == 0f || sign(delta) == sign(shown)) return 0f
        turn++
        val travel = SwiftlyScrollPhysics.travel(shown, length)
        if (abs(delta) >= abs(travel)) { shown = 0f; return -travel }
        shown = SwiftlyScrollPhysics.shown(travel + delta, length)
        return delta
    }

    /** The finger goes on past the edge by [delta]. */
    internal fun stretch(delta: Float) {
        turn++
        shown = SwiftlyScrollPhysics.shown(SwiftlyScrollPhysics.travel(shown, length) + delta, length)
    }

    /** Springs to [target] with [velocity] (px per second); ends without a jump when a finger takes over. */
    internal suspend fun settle(velocity: Float, target: Float = 0f) {
        val mine = ++turn
        val from = shown
        if (from == target && velocity == 0f) return
        // The spring is the system's own, so it runs as on iOS when animations are off too.
        withContext(FullDuration) {
            AnimationState(from, velocity).animateTo(target, SwiftlyScrollPhysics.bounce()) {
                when {
                    turn != mine -> cancelAnimation()
                    // A throw back into the content ends at the edge instead of opening a gap at the other end.
                    from != target && sign(value - target) == -sign(from - target) -> { shown = target; cancelAnimation() }
                    else -> shown = value
                }
            }
        }
        if (turn == mine) shown = target
    }
}

/** The rubber band as Compose's overscroll effect. One instance belongs to one scroll view. */
class SwiftlyRubberBand : OverscrollEffect {
    private val x = SwiftlyBand()
    private val y = SwiftlyBand()

    /** How far the content is pulled down past its top, in px (read it while drawing: it changes with every frame). */
    val pulledDown: Float get() = max(0f, y.shown)

    override val isInProgress: Boolean get() = x.shown != 0f || y.shown != 0f

    override fun applyToScroll(delta: Offset, source: NestedScrollSource, performScroll: (Offset) -> Offset): Offset {
        val back = Offset(x.giveBack(delta.x), y.giveBack(delta.y))
        val left = delta - back
        val used = performScroll(left)
        if (source == NestedScrollSource.UserInput) {
            val over = left - used
            pull(x, over.x)
            pull(y, over.y)
        }
        return back + used
    }

    private fun pull(band: SwiftlyBand, over: Float) {
        if (abs(over) > SwiftlyScrollPhysics.Rounding || (band.shown != 0f && over != 0f)) band.stretch(over)
    }

    override suspend fun applyToFling(velocity: Velocity, performFling: suspend (Velocity) -> Velocity) {
        val left = velocity - performFling(velocity)
        coroutineScope {
            launch { x.settle(speed(x, left.x)) }
            launch { y.settle(speed(y, left.y)) }
        }
    }

    /** A fling that meets the edge keeps its speed; content let go beyond the edge has only the band's share of the finger's. */
    private fun speed(band: SwiftlyBand, left: Float): Float =
        if (band.shown == 0f) left else left * SwiftlyScrollPhysics.speedShare(band.shown, band.length)

    override val node: DelegatableNode = BandNode(x, y)

    private class BandNode(private val x: SwiftlyBand, private val y: SwiftlyBand) : Modifier.Node(), LayoutModifierNode {
        override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
            val content = measurable.measure(constraints)
            x.length = content.width.toFloat()
            y.length = content.height.toFloat()
            // Read in the layer's block: the pull moves the finished layer, nothing is measured or drawn again.
            return layout(content.width, content.height) { content.placeWithLayer(0, 0) { translationX = x.shown; translationY = y.shown } }
        }
    }
}

/** Gives every list under `LocalOverscrollFactory` its own [SwiftlyRubberBand]. */
data object SwiftlyRubberBandFactory : OverscrollFactory {
    override fun createOverscrollEffect(): OverscrollEffect = SwiftlyRubberBand()
}

/** The band of one scroll view whose page wants to read the pull. */
@Composable
fun rememberSwiftlyRubberBand(): SwiftlyRubberBand = remember { SwiftlyRubberBand() }

/** The run-out of a list after a flick (`UIScrollView`'s, not Android's spline). */
@Composable
fun rememberSwiftlyFling(): FlingBehavior {
    val density = LocalDensity.current.density
    return remember(density) {
        SwiftlyFling(exponentialDecay(SwiftlyScrollPhysics.frictionMultiplier, SwiftlyScrollPhysics.StopSpeed * density))
    }
}

private class SwiftlyFling(private val decay: DecayAnimationSpec<Float>) : FlingBehavior {
    override suspend fun ScrollScope.performFling(initialVelocity: Float): Float {
        if (abs(initialVelocity) <= 1f) return initialVelocity
        var left = initialVelocity
        var last = 0f
        // Scrolling is not an animation: it runs out the same with the system's animations off.
        withContext(FullDuration) {
            AnimationState(0f, initialVelocity).animateDecay(decay) {
                val step = value - last
                val used = scrollBy(step)
                last = value
                left = velocity
                // At the edge: the speed that is left goes to the band.
                if (abs(step - used) > SwiftlyScrollPhysics.Rounding) cancelAnimation()
            }
        }
        return left
    }
}
