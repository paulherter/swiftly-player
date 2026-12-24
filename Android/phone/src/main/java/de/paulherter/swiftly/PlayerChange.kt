package de.paulherter.swiftly

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableIntState
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

// **The episode change** (iOS `changeMotion`, `headShow`): with the switch the old picture steps back and dims, with the new episode's
// first frame it comes forward again out of a blur; the head names the new episode for a moment, also with the controls away.

/** Whether the picture stands back, which title it stood back from, and how many new titles have come forward since. */
internal data class PlayerChange(val back: Boolean = false, val from: String? = null, val arrivals: Int = 0) {
    /**
     * [covered]: the card zooms into the picture and has its own motion. A failed switch keeps the title [from], so the picture just comes
     * back; another title waits for its first frame ([pictureUp]).
     */
    fun next(switches: Boolean, item: String?, pictureUp: Boolean, covered: Boolean): PlayerChange = when {
        !back -> if (switches && !covered) PlayerChange(true, item, arrivals) else this
        switches -> this
        item == from -> PlayerChange(arrivals = arrivals)
        pictureUp -> PlayerChange(arrivals = arrivals + 1)
        else -> this
    }
}

/** How far the picture stands back (0..1). None with Reduce Motion. [arrivals] counts the new titles that came forward. */
@Composable
internal fun rememberPlayerChange(switches: Boolean, item: String?, pictureUp: Boolean, covered: Boolean,
                                  arrivals: MutableIntState = remember { mutableIntStateOf(0) }): State<Float> {
    var change by remember { mutableStateOf(PlayerChange()) }
    val reduce = LocalReduceMotion.current
    LaunchedEffect(change.arrivals) { arrivals.intValue = change.arrivals }
    LaunchedEffect(switches, pictureUp) { change = change.next(switches, item, pictureUp, covered) }
    return animateFloatAsState(if (change.back && !reduce) 1f else 0f, playerEaseOut(SwiftlyPending.playerChangeTime), label = "playerChange")
}

/**
 * **The new episode's picture comes in from a blur** (iOS `changeBlur`). The video is a surface no effect of the app reaches, so its first
 * frame ([copy], a small one) lies over it, blurred, and clears away while the picture grows back ([back]). No copy (a black first
 * frame) or a system without blur: the picture just comes forward.
 */
@Composable
internal fun PlayerArrivalBlur(arrivals: Int, back: State<Float>, copy: suspend () -> SwiftlyPlayerPicture?) {
    if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) return
    val reduce = LocalReduceMotion.current
    var still by remember { mutableStateOf<SwiftlyPlayerPicture?>(null) }
    val left = remember { Animatable(0f) }
    var place by remember { mutableStateOf(Offset.Zero) }
    LaunchedEffect(arrivals) {
        still = null
        if (arrivals == 0 || reduce) return@LaunchedEffect
        val c = copy() ?: return@LaunchedEffect
        // Its own bitmap: the engine writes the next copies into the same few buffers.
        val own = c.image.asAndroidBitmap().copy(android.graphics.Bitmap.Config.ARGB_8888, false) ?: return@LaunchedEffect
        left.snapTo(1f)
        still = SwiftlyPlayerPicture(own.asImageBitmap(), c.area)
        left.animateTo(0f, playerEaseOut(SwiftlyPending.playerChangeTime))
        still = null
    }
    val picture = still ?: return
    Box(Modifier.fillMaxSize().onGloballyPositioned { place = it.positionInWindow() }.graphicsLayer {
        val s = 1f - (1f - SwiftlyPending.playerChangeScale) * back.value
        scaleX = s; scaleY = s
        alpha = left.value
        // RenderEffect takes a radius and blurs with sigma = 0.57735 * radius + 0.5; the token is the sigma.
        val radius = (SwiftlyPending.playerChangeBlur.dp.toPx() * left.value - 0.5f) / 0.57735f
        renderEffect = if (radius > 0f) BlurEffect(radius, radius, TileMode.Decal) else null
        clip = true
    }.drawBehind {
        val at = picture.area.translate(-place.x, -place.y)
        drawImage(picture.image, dstOffset = IntOffset(at.left.roundToInt(), at.top.roundToInt()),
                  dstSize = IntSize(at.width.roundToInt(), at.height.roundToInt()))
    })
}

/** How much the head shows by itself (0..1), for a few seconds after another episode took the place of [item]. */
@Composable
internal fun rememberHeadFlash(item: String?): State<Float> {
    var flash by remember { mutableStateOf(false) }
    var before by remember { mutableStateOf(item) }
    LaunchedEffect(item) {
        val old = before
        before = item
        if (old == null || item == null || old == item) return@LaunchedEffect
        flash = true
        delay((SwiftlyPending.playerChangeHead * 1000).toLong())
        flash = false
    }
    return animateAlphaAsState(if (flash) 1f else 0f, playerEaseOut(if (flash) SwiftlyPending.playerSlotIn else SwiftlyPending.playerSlotOut),
        LocalReduceMotion.current, "headFlash")
}
