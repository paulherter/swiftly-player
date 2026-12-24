// Pull to refresh as `.refreshable` shows it on iPhone and iPad: the content itself goes down with the finger (the list's rubber
// band), the wheel stands in the gap that opens under the header, and while the page reloads the content rests one wheel's height
// lower. Material's circle that slides over the content does not exist there.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.LocalOverscrollFactory
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** The refresh control's height in points (`UIRefreshControl`): pulled this far it starts, and this gap stays open while it runs. */
const val SwiftlyRefreshHeight = 60f

/**
 * One scroll view whose page reloads when it is pulled down.
 * @param top where the content starts under the header: the wheel stands there.
 * @param onRefresh runs until the page has its answer; the gap closes when it returns.
 */
@Composable
fun SwiftlyRefreshable(onRefresh: suspend () -> Unit, top: Dp, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val hold = with(LocalDensity.current) { SwiftlyRefreshHeight.dp.toPx() }
    val haptics = LocalSwiftlyHaptics.current
    val action by rememberUpdatedState<suspend () -> Unit> { haptics.refresh(onRefresh) }
    val pull = remember(scope, hold) { SwiftlyRefreshPull(scope, hold) { action() } }
    val open by remember(pull) { derivedStateOf { pull.running || pull.band.shown > 0f } }
    Box(modifier.fillMaxSize().onSizeChanged { pull.band.length = it.height.toFloat() }.nestedScroll(pull)) {
        if (open) {
            Box(Modifier.offset(y = top).fillMaxWidth().height(SwiftlyRefreshHeight.dp)
                    .graphicsLayer { alpha = (pull.band.shown / hold).coerceIn(0f, 1f) },
                contentAlignment = Alignment.Center) { SwiftlySpinner() }
        }
        Box(Modifier.fillMaxSize().graphicsLayer { translationY = pull.band.shown }) {
            CompositionLocalProvider(LocalOverscrollFactory provides SwiftlyRubberBandFactory, content = content)
        }
    }
}

/** The pull beyond the top edge. It takes what the list inside leaves over, so the list's own band has only its lower edge to do. */
private class SwiftlyRefreshPull(private val scope: CoroutineScope, private val hold: Float, private val refresh: suspend () -> Unit) : NestedScrollConnection {
    val band = SwiftlyBand()
    var running by mutableStateOf(false)
        private set
    private var finger = false
    /** One drag starts one refresh, however long it is held. */
    private var started = false

    private val rest: Float get() = if (running) hold else 0f

    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        if (source == NestedScrollSource.UserInput) finger = true
        return if (available.y < 0f) Offset(0f, band.giveBack(available.y)) else Offset.Zero
    }

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (source != NestedScrollSource.UserInput || available.y <= 0f) return Offset.Zero
        if (band.shown == 0f && available.y <= SwiftlyScrollPhysics.Rounding) return Offset.Zero
        band.stretch(available.y)
        if (!started && !running && band.shown >= hold) start()
        return Offset(0f, available.y)
    }

    override suspend fun onPreFling(available: Velocity): Velocity {
        finger = false
        started = false
        if (band.shown == 0f) return Velocity.Zero
        // Thrown back into the content while the gap is open: the list takes the throw, the gap closes with it.
        if (available.y < 0f) { settle(0f); return Velocity.Zero }
        settle(available.y * SwiftlyScrollPhysics.speedShare(band.shown, band.length))
        return Velocity(0f, available.y)
    }

    override suspend fun onPostFling(consumed: Velocity, available: Velocity): Velocity {
        // A fling that reaches the top runs into the band with the speed it has left; it never starts a refresh.
        if (available.y <= 0f || band.shown != 0f) return Velocity.Zero
        settle(available.y)
        return Velocity(0f, available.y)
    }

    private fun settle(velocity: Float) { scope.launch { band.settle(velocity, if (band.shown > 0f) minOf(rest, band.shown) else 0f) } }

    private fun start() {
        started = true
        running = true
        scope.launch {
            try { refresh() } finally {
                running = false
                if (!finger) settle(0f)
            }
        }
    }
}
