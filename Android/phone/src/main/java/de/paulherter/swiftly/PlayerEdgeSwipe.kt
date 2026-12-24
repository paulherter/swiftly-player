package de.paulherter.swiftly

import android.app.Activity
import android.content.Context
import android.graphics.Paint
import android.media.AudioManager
import android.provider.Settings
import android.view.WindowManager
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.animateAlphaAsState
import kotlinx.coroutines.delay
import kotlin.math.abs
import kotlin.math.roundToInt

/** **The edge swipe's rules**: left edge = brightness, right edge = volume (twin of `Sources/iOS/PlayerEdgeSwipe.swift`). Lengths in dp. */
internal object EdgeSwipe {
    enum class Side { Brightness, Volume }

    /** Nothing happens before the finger has moved this far. */
    const val MIN_DISTANCE = 8f
    /** Only a mostly vertical move: |dy| > this * |dx|. */
    const val DOMINANCE = 1.5f

    /** The side whose zone holds [x], clear of the system's back gesture at the very edge. */
    fun side(x: Float, width: Float): Side? {
        val zone = SwiftlyPending.edgeZone
        val inset = SwiftlyPending.edgeInset
        return when {
            x >= inset && x <= inset + zone -> Side.Brightness
            x <= width - inset && x >= width - inset - zone -> Side.Volume
            else -> null
        }
    }

    /** Does this movement (since the touch at [startX], [startY]) take an edge? */
    fun picks(dx: Float, dy: Float, startX: Float, startY: Float, width: Float, height: Float): Side? =
        if (playerSwipeBand(startY, height) && abs(dy) > abs(dx) * DOMINANCE) side(startX, width) else null

    /** The free height between title and timeline: the line's length, and the whole range of a level. */
    fun span(height: Float): Float = (height - SwiftlyPending.edgeClearTop - SwiftlyPending.edgeClearBottom).coerceAtLeast(1f)

    /** The level after a move of [dy] from [start], 1:1 with the finger; up is more. */
    fun level(start: Float, dy: Float, height: Float): Float = (start - dy / span(height)).coerceIn(0f, 1f)
}

/** What the line at the edge shows, held by the player so the gesture (on the tap area) and the line (over it) share it. */
@Stable
internal class PlayerEdgeSwipeState {
    var side by mutableStateOf<EdgeSwipe.Side?>(null)
    var level by mutableFloatStateOf(0f)
    var touching by mutableStateOf(false)
}

/**
 * Brightness (left edge) and volume (right edge) by a vertical swipe on the tap area. A tap in the zone passes through; a swipe that is
 * taken is no tap any more. Put it last in the chain: it then sees the touch before the tap areas do.
 */
@Composable
internal fun Modifier.playerEdgeSwipe(state: PlayerEdgeSwipeState, enabled: Boolean): Modifier {
    val context = LocalContext.current
    val levels = remember(context) { SystemLevels(context) }
    val enabledNow by rememberUpdatedState(enabled)
    return pointerInput(levels, LocalWindowInfo.current.isWindowFocused) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val width = size.width / density
            val height = size.height / density
            var side: EdgeSwipe.Side? = null
            var start = 0f
            try {
                while (true) {
                    val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!change.pressed) { if (side != null) change.consume(); break }
                    // The swipe across the picture took this finger.
                    if (side == null && change.isConsumed) break
                    if (!enabledNow) break
                    val dx = (change.position.x - down.position.x) / density
                    val dy = (change.position.y - down.position.y) / density
                    val taken = side ?: run {
                        if (dx * dx + dy * dy < EdgeSwipe.MIN_DISTANCE * EdgeSwipe.MIN_DISTANCE) return@run null
                        // Decided once, on the first move past the distance.
                        EdgeSwipe.picks(dx, dy, down.position.x / density, down.position.y / density, width, height)?.also {
                            side = it
                            start = levels.read(it)
                            state.side = it
                            state.touching = true
                        } ?: return@awaitEachGesture
                    } ?: continue
                    change.consume()
                    val level = EdgeSwipe.level(start, dy, height)
                    state.level = level
                    levels.write(taken, level)
                }
            } finally { if (side != null) state.touching = false }
        }
    }
}

/** The one thin line at the edge: there on the first move, half a second after the finger left it fades. Only a label. */
@Composable
internal fun PlayerEdgeLine(state: PlayerEdgeSwipeState, modifier: Modifier = Modifier) {
    val reduce = LocalReduceMotion.current
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(state.touching) {
        if (state.touching) shown = true
        else if (shown) { delay((SwiftlyPending.edgeLineHold * 1000).toLong()); shown = false }
    }
    val alpha by animateAlphaAsState(if (shown) 1f else 0f,
        SwiftlyMotion.spec(if (shown) SwiftlyMotion.Role.Quick else SwiftlyMotion.Role.Standard, reduceMotion = reduce), reduce, "edgeLine")
    val track = remember { linePaint(0.28f) }
    val fill = remember { linePaint(1f) }
    Canvas(modifier.fillMaxSize().graphicsLayer { this.alpha = alpha.coerceIn(0f, 1f) }) {
        val side = state.side ?: return@Canvas
        val w = SwiftlyPending.edgeLineWidth.dp.toPx()
        val top = SwiftlyPending.edgeClearTop.dp.toPx()
        val length = EdgeSwipe.span(size.height / density).dp.toPx()
        val gap = (SwiftlyPending.edgeInset / 2).dp.toPx()
        val x = if (side == EdgeSwipe.Side.Brightness) gap else size.width - gap - w
        val shadow = LINE_SHADOW.dp.toPx()
        for ((paint, share, strength) in listOf(Triple(track, 1f, 0.28f), Triple(fill, state.level, 1f))) {
            val h = length * share
            if (h <= 0f) continue
            paint.setShadowLayer(shadow, 0f, 0f, android.graphics.Color.argb((255 * LINE_SHADOW_ALPHA * strength).roundToInt(), 0, 0, 0))
            drawIntoCanvas { it.nativeCanvas.drawRoundRect(x, top + length - h, x + w, top + length, w / 2, w / 2, paint) }
        }
    }
}

// The line's shadow, `PlayerEdgeSwipe.swift` `line(in:)`.
private const val LINE_SHADOW = 2f
private const val LINE_SHADOW_ALPHA = 0.35f

private fun linePaint(alpha: Float) = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = android.graphics.Color.argb((255 * alpha).roundToInt(), 255, 255, 255) }

/** The player window's brightness (the system's own setting stays untouched and is back when the player closes) and the media volume. */
private class SystemLevels(context: Context) {
    private val activity: Activity? = context.activity()
    private val resolver = context.contentResolver
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

    fun read(side: EdgeSwipe.Side): Float = when (side) {
        EdgeSwipe.Side.Brightness -> activity?.window?.attributes?.screenBrightness?.takeIf { it >= 0f }
            ?: (Settings.System.getInt(resolver, Settings.System.SCREEN_BRIGHTNESS, 128) / 255f).coerceIn(0f, 1f)
        EdgeSwipe.Side.Volume -> audio.getStreamVolume(AudioManager.STREAM_MUSIC) / steps().toFloat()
    }

    fun write(side: EdgeSwipe.Side, level: Float) {
        when (side) {
            EdgeSwipe.Side.Brightness -> activity?.window?.let { w ->
                w.attributes = WindowManager.LayoutParams().apply { copyFrom(w.attributes); screenBrightness = level }
            }
            EdgeSwipe.Side.Volume -> {
                val step = (level * steps()).roundToInt()
                // No flag: the line shows the level, the system's own volume bar stays away. "Do not disturb" may refuse the change.
                if (step != audio.getStreamVolume(AudioManager.STREAM_MUSIC)) runCatching { audio.setStreamVolume(AudioManager.STREAM_MUSIC, step, 0) }
            }
        }
    }

    private fun steps() = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).coerceAtLeast(1)
}
