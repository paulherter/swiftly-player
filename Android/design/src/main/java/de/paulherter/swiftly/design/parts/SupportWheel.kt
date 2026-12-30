// Twin of Parts/SupportWheel.swift: the looks to leaf through on the support page, and the light of the look in the middle.
//
// iOS -> Android: `SwiftlySpringDriver` is an `Animatable` (it keeps its velocity and can be caught the same way); the system's own
// direction lock tells a pull along the wheel from the page's scrolling.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** One look as the support page shows it: its icon and the colours the page takes on. [tone] is the glow at the top, [tint] its second tone from the corner. */
class SwiftlySupportLook(val id: String, val name: String, val icon: SwiftlyIconPicture, val accent: Color, val onAccent: Color, val tone: Color, val tint: Color)

/** **Where the wheel stands**, between the icons too: the icons, the glow and the accent all read this one place. */
@Stable
class SwiftlyLookWheelState(val count: Int, start: Int) {
    private val spring = Animatable(start.toFloat(), visibilityThreshold = 0.002f)
    private val spreading = Animatable(1f, visibilityThreshold = 0.002f)
    private var grabbed = 0f
    private var travelled = 0f
    private var job: Job? = null
    private var opened = false

    /** 0 is the first look. Runs a little beyond the ends under a finger. */
    val place: Float get() = spring.value
    /** 0: all icons on one pile. 1: spread. */
    val spread: Float get() = spreading.value
    /** The look in the middle. */
    val chosen: Int by derivedStateOf { place.roundToInt().coerceIn(0, count - 1) }

    internal fun grab() { job?.cancel(); grabbed = place; travelled = 0f }

    internal fun drag(steps: Float, scope: CoroutineScope) {
        travelled += steps
        val to = rubber(grabbed - travelled, count - 1)
        job = scope.launch { spring.snapTo(to) }
    }

    /** Lets go with [velocity] in icons per second. */
    internal fun release(velocity: Float, scope: CoroutineScope) {
        job = scope.launch { spring.animateTo(landing(place, velocity, count - 1).toFloat(), SwiftlyMotion.Support.wheel.spec(), velocity) }
    }

    fun go(to: Int, animated: Boolean, scope: CoroutineScope) {
        val target = to.coerceIn(0, count - 1).toFloat()
        job?.cancel()
        job = scope.launch { if (animated) spring.animateTo(target, SwiftlyMotion.Support.wheel.spec()) else spring.snapTo(target) }
    }

    /** The pile opens once, when the page has come. */
    internal suspend fun open() {
        if (opened) return
        opened = true
        spreading.snapTo(0f)
        delay(SwiftlyMotion.Support.spreadWait)
        spreading.animateTo(1f, SwiftlyMotion.Support.spread.spec())
    }

    companion object {
        /** Beyond the ends the finger pulls against a band. */
        internal fun rubber(place: Float, last: Int): Float =
            if (place < 0) place * 0.35f else if (place > last) last + (place - last) * 0.35f else place

        /** The icon a throw ends on: at most two further than the finger left it. */
        internal fun landing(place: Float, velocity: Float, last: Int): Int =
            (place + (velocity * 0.16f).coerceIn(-2f, 2f)).roundToInt().coerceIn(0, last)
    }
}

/** How one icon stands at a distance from the middle. */
internal class SwiftlyWheelPose(d: Float, spread: Float) {
    private val a = abs(d)
    val x = (if (d < 0) -1f else 1f) * (min(a, 1f) * 96 + max(a - 1, 0f) * 50) * 1.12f * spread
    val turn = -d.coerceIn(-1f, 1f) * 34 * spread
    val scale = max(1 - 0.2f * min(a, 1f) - 0.08f * max(a - 1, 0f), 0.1f)
    val opacity = (3.4f - a).coerceIn(0f, 1f) * (if (a < 0.5f) 1f else min(spread * 2, 1f))
    val light = 1 - 0.16f * min(a, 2f)
}

/** The side the wheel's distances are written for, and the points a finger travels from one icon to the next. */
private const val wheelSize = 150f
private const val wheelStep = 92f
/** SwiftUI's perspective 0.17 on a 150 icon is an eye 880 points away; Compose counts in 72 per unit. */
private const val wheelCamera = 880f / 72f

/**
 * **The looks to leaf through**: the finger moves them 1:1, a throw lands on an icon, a moving wheel can be caught, a tap on a side icon
 * brings it to the middle. TalkBack and the arrow keys step through them.
 */
@Composable
fun SwiftlyLookWheel(
    looks: List<SwiftlySupportLook>, state: SwiftlyLookWheelState, label: String, modifier: Modifier = Modifier, size: Float = wheelSize,
    enabled: Boolean = true, onChanged: () -> Unit = {},
) {
    val reduce = LocalReduceMotion.current
    val scope = rememberCoroutineScope()
    val ratio = size / wheelSize
    val stepPx = with(LocalDensity.current) { (wheelStep * ratio).dp.toPx() }
    val drag = rememberDraggableState { state.drag(it / stepPx, scope) }
    val chosen = state.chosen
    LaunchedEffect(Unit) { if (!reduce) state.open() }
    // Only a change is felt, not the first look.
    val first = remember { intArrayOf(chosen) }
    LaunchedEffect(chosen) { if (first[0] != chosen) { first[0] = chosen; onChanged() } }
    Box(
        modifier.fillMaxWidth().height((size * 1.64f).dp)
            .clearAndSetSemantics {
                contentDescription = label
                stateDescription = looks[chosen].name
                progressBarRangeInfo = ProgressBarRangeInfo(chosen.toFloat(), 0f..(looks.size - 1).toFloat(), max(looks.size - 2, 0))
                if (enabled) setProgress { state.go(it.roundToInt(), false, scope); true }
            }
            .onKeyEvent { e ->
                val way = when (e.key) { Key.DirectionLeft -> -1; Key.DirectionRight -> 1; else -> 0 }
                if (way == 0 || !enabled) return@onKeyEvent false
                if (e.type == KeyEventType.KeyDown) state.go(state.chosen + way, false, scope)
                true
            }
            .focusable(enabled)
            .draggable(drag, Orientation.Horizontal, enabled = enabled, onDragStarted = { state.grab() },
                       onDragStopped = { v -> state.release(-v / stepPx, scope) }),
        contentAlignment = Alignment.Center,
    ) {
        looks.forEachIndexed { i, look ->
            // The order from back to front changes only when an icon passes another one.
            val depth by remember(i) { derivedStateOf { 100f - (abs(i - state.place) * 2).roundToInt() } }
            val near by remember(i) { derivedStateOf { abs(i - state.place) < 3.4f } }
            if (near) SwiftlyIconTile(
                look.icon, size,
                Modifier.zIndex(depth).graphicsLayer {
                    val pose = SwiftlyWheelPose(i - state.place, state.spread)
                    translationX = pose.x * ratio * density
                    rotationY = pose.turn
                    cameraDistance = wheelCamera
                    scaleX = pose.scale; scaleY = pose.scale
                    alpha = pose.opacity
                }.requiredSize(size.dp).tap({ if (enabled) state.go(i, !reduce, scope) }),
                light = { SwiftlyWheelPose(i - state.place, state.spread).light },
            )
        }
    }
}

/**
 * **The page's light**: each look's own two tones at the top, faded into each other by the wheel's place. The lights are placed in the
 * first [span] of the width and run out softly beyond it.
 */
@Composable
fun SwiftlySupportGlow(looks: List<SwiftlySupportLook>, state: SwiftlyLookWheelState, modifier: Modifier = Modifier, span: Float = 1f) {
    Box(
        modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen; clip = true }
            .drawWithContent {
                drawContent()
                drawRect(Brush.verticalGradient(0.4f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
            }
            .drawBehind {
                looks.forEachIndexed { i, look ->
                    val strength = max(1 - abs(i - state.place), 0f)
                    if (strength > 0f) {
                        glow(look.tone, 0.34f * strength, 0.62f * span, 1f, 0.5f * span)
                        glow(look.tint, 0.2f * strength, 0.6f * span, 0.9f, span)
                    }
                }
            },
    )
}

/** An ellipse of light around a point of the upper edge, its half axes in shares of the area. */
private fun DrawScope.glow(color: Color, strength: Float, wide: Float, high: Float, x: Float) {
    val radius = size.height * high
    if (radius <= 0f) return
    val centre = Offset(size.width * x, 0f)
    withTransform({ scale(size.width * wide / radius, 1f, centre) }) {
        drawCircle(Brush.radialGradient(listOf(color.copy(alpha = strength), color.copy(alpha = 0f)), centre, radius), radius, centre)
    }
}
