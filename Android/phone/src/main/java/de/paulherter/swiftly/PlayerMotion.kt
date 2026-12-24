package de.paulherter.swiftly

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyFadeLayer
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.animateAlphaAsState
import kotlin.math.roundToInt

// The player's few motions that are not one plain role on one value; every number comes from the roles and the pending tokens.

/** The design's ease-out over [seconds], a token (iOS `SwiftlyMotion.easeOut`). */
internal fun <T> playerEaseOut(seconds: Float): FiniteAnimationSpec<T> = with(SwiftlyPending.curveEaseOut) {
    tween((seconds * 1000).roundToInt(), easing = CubicBezierEasing(this[0], this[1], this[2], this[3]))
}

/**
 * Something over the picture that comes and goes by opacity alone (iOS `.transition(.opacity)`), in the tree only while it is seen. With
 * Reduce Motion the one short fade, which the system's zero duration scale would otherwise cut. [instantIn]: it is there at once.
 */
@Composable
internal fun PlayerFade(
    visible: Boolean, enter: SwiftlyMotion.Role, modifier: Modifier = Modifier, exit: SwiftlyMotion.Role = enter, instantIn: Boolean = false,
    content: @Composable () -> Unit,
) {
    if (LocalReduceMotion.current) SwiftlyFadeLayer(visible, modifier, SwiftlyMotion.reducedFade(), instantIn = instantIn, content = content)
    else AnimatedVisibility(visible, modifier, enter = if (instantIn) EnterTransition.None else fadeIn(SwiftlyMotion.spec(enter)),
        exit = fadeOut(SwiftlyMotion.spec(exit))) { content() }
}

/** The content for [target] fades over into the next one's on [role] (iOS `.transition(.opacity)` under one animation), the short fade with Reduce Motion. */
@Composable
internal fun <T> PlayerCrossfade(target: T, role: SwiftlyMotion.Role, modifier: Modifier = Modifier, content: @Composable (T) -> Unit) {
    if (LocalReduceMotion.current) SwiftlyCrossfade(target, modifier, content = content)
    else Crossfade(target, modifier, animationSpec = SwiftlyMotion.spec(role), label = "playerCrossfade", content = content)
}

/** Fades in when it enters the tree and is gone in the frame it leaves it. */
@Composable
internal fun PlayerAppear(role: SwiftlyMotion.Role, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val reduce = LocalReduceMotion.current
    var up by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { up = true }
    val alpha by animateAlphaAsState(if (up) 1f else 0f, SwiftlyMotion.spec(role, reduceMotion = reduce), reduce, "appear")
    Box(modifier.graphicsLayer { this.alpha = alpha.coerceIn(0f, 1f) }) { content() }
}
