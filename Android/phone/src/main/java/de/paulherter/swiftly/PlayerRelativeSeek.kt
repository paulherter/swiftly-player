package de.paulherter.swiftly

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalWindowInfo
import de.paulherter.swiftly.design.SwiftlyPending
import kotlin.math.abs

/**
 * **Relative seeking by swiping across the picture**, the rules alone (twin of `Sources/iOS/PlayerRelativeSeek.swift`). Lengths in dp.
 * The player feeds touches in ([playerRelativeSeek]) and shows the result through the time row it already has.
 */
internal object RelativeSeek {
    /** The swipe engages only when it is clearly horizontal: |dx| > [DOMINANCE] * |dy| and |dx| >= [ENGAGE_DISTANCE]. */
    const val DOMINANCE = 2f
    const val ENGAGE_DISTANCE = 12f
    /** Touches that start closer than this to the left or right edge belong to the system (back gesture). */
    const val EDGE_INSET = 24f
    /** Seconds a swipe over the full width covers for a short title ... */
    const val BASE_SPAN = 90.0
    /** ... which grows to this share of the duration for a long one ... */
    const val DURATION_SHARE = 0.10
    /** ... but never beyond this many seconds. */
    const val MAX_SPAN = 600.0

    /** Seconds a full-width swipe covers for a title of this length. */
    fun span(duration: Double): Double = maxOf(BASE_SPAN, maxOf(duration, 0.0) * DURATION_SHARE).coerceAtMost(MAX_SPAN)

    /** Does this movement (since the touch at [startX]) start a relative seek? */
    fun engages(dx: Float, dy: Float, startX: Float, width: Float): Boolean {
        if (width <= 0f || startX < EDGE_INSET || startX > width - EDGE_INSET) return false
        return abs(dx) >= ENGAGE_DISTANCE && abs(dx) > DOMINANCE * abs(dy)
    }

    /** The target second for a horizontal drag of [dx] from [start], clamped to the title. */
    fun target(start: Double, dx: Float, width: Float, duration: Double): Double {
        if (width <= 0f) return start
        val moved = (dx / width).toDouble() * span(duration)
        return (start + moved).coerceIn(0.0, if (duration > 0) duration else Double.MAX_VALUE)
    }
}

/** The free band of the picture where a swipe may begin: clear of the title row above and the timeline below (dp). */
internal fun playerSwipeBand(startY: Float, height: Float): Boolean =
    startY > SwiftlyPending.edgeClearTop && startY < height - SwiftlyPending.edgeClearBottom

/**
 * Live: does a swipe of [dx], [dy] dp change the channel? `true` = the previous one (down), `false` = the next (up), `null` = neither:
 * at least 60 dp, and clearly vertical (iOS `PlayerScreen`, the live drag: 60 pt, 1.5 times as high as wide).
 */
internal fun zapSwipe(dx: Float, dy: Float): Boolean? = when {
    abs(dy) <= abs(dx) * EdgeSwipe.DOMINANCE -> null
    dy < -ZAP_DISTANCE -> false
    dy > ZAP_DISTANCE -> true
    else -> null
}

private const val ZAP_DISTANCE = 60f

/**
 * The swipe itself, on the player's whole content. It watches on the initial pass, so a swipe may begin on a button too; once it is a
 * seek it takes the finger away from everything below (no tap, no press, no "2x" from the same touch).
 *
 * Decided once, on the first move past the distance: a swipe that starts vertical never turns into a seek.
 *
 * @param begin the finger took the picture; answers where the title stands now.
 * @param end the finger let go at the last target; [cancel]: the system or a second finger took the gesture, nothing moves.
 */
@Composable
internal fun Modifier.playerRelativeSeek(
    blocked: Boolean, duration: Double, begin: () -> Double, move: (Double) -> Unit, end: (Double) -> Unit, cancel: () -> Unit,
): Modifier {
    val blockedNow by rememberUpdatedState(blocked)
    val durationNow by rememberUpdatedState(duration)
    val beginNow by rememberUpdatedState(begin)
    val moveNow by rememberUpdatedState(move)
    val endNow by rememberUpdatedState(end)
    val cancelNow by rememberUpdatedState(cancel)
    // A system prompt over the player keeps the finger's lift from this window: the focus change ends the gesture as cancelled.
    return pointerInput(LocalWindowInfo.current.isWindowFocused) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val width = size.width / density
            val height = size.height / density
            var from: Double? = null
            var target = 0.0
            try {
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    val change = event.changes.firstOrNull { it.id == down.id } ?: break
                    if (event.changes.count { it.pressed } >= 2) break
                    if (!change.pressed) {
                        // A lift that arrives consumed is the system taking the touch away.
                        if (from != null && !change.isConsumed) { change.consume(); from = null; endNow(target) }
                        break
                    }
                    val dx = (change.position.x - down.position.x) / density
                    val dy = (change.position.y - down.position.y) / density
                    if (from == null) {
                        if (dx * dx + dy * dy < RelativeSeek.ENGAGE_DISTANCE * RelativeSeek.ENGAGE_DISTANCE) continue
                        if (blockedNow || durationNow <= 0 || !playerSwipeBand(down.position.y / density, height)
                            || !RelativeSeek.engages(dx, dy, down.position.x / density, width)) break
                        from = beginNow()
                    }
                    change.consume()
                    target = RelativeSeek.target(from, dx, width, durationNow)
                    moveNow(target)
                }
            } finally { if (from != null) cancelNow() }
        }
    }
}
