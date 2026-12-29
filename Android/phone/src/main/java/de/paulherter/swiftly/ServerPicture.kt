package de.paulherter.swiftly

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.layout.ContentScale
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import coil3.compose.AsyncImage
import coil3.compose.AsyncImagePainter
import de.paulherter.swiftly.rustcore.serverRetryAfter
import kotlinx.coroutines.delay

/**
 * **The server is back** (iOS `ServerReturn`): counts up when a page whose server was silent has its answer ([TellsServerIsBack]).
 * It asks nothing itself; the pictures that failed meanwhile listen ([PictureMiss]).
 */
internal object ServerReturn {
    var round by mutableIntStateOf(0)
        private set

    fun happened() { round++ }
}

/** The answer that ends the silence also brings back the pictures that failed meanwhile. */
@Composable
internal fun TellsServerIsBack(silent: Boolean) {
    val before = remember { booleanArrayOf(false) }
    SideEffect {
        if (before[0] && !silent) ServerReturn.happened()
        before[0] = silent
    }
}

/**
 * **A picture that did not come, and whether to ask for it again** (F-355, iOS `PictureMiss`). [PictureRetry] gives up after a few
 * seconds, and the place then stayed empty for as long as its page stood. It is asked for once more each time the server returns
 * ([PictureProbe] finds that out where no page does), and only when the reason can pass by itself; a picture the server does not have (404) stays missing.
 */
internal class PictureMiss {
    /** Counts the attempts after the first; a view keyed with it loads again. */
    var tries by mutableIntStateOf(0)
        private set
    /** How often the server had returned when the failed attempt began; `null` while nothing is missing. */
    private var missed by mutableStateOf<Int?>(null)
    private var began = now()

    val missing: Boolean get() = missed != null

    /** The server returned since the failed attempt began, also when it failed after that. The count is read only while something is missing. */
    val due: Boolean get() = missed?.let { ServerReturn.round > it } == true

    fun starts() { began = now(); missed = null }
    fun failed(mayPass: Boolean) { missed = if (mayPass) began else null }
    fun again() { starts(); tries++ }

    private fun now() = Snapshot.withoutReadObservation { ServerReturn.round }
}

@Composable
internal fun rememberPictureMiss(model: Any?): PictureMiss {
    val miss = remember(model) { PictureMiss() }
    if (miss.due) SideEffect { miss.again() }
    else if (miss.missing) {
        @Suppress("DEPRECATION")
        val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
        LaunchedEffect(miss, lifecycle) { lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) { PictureProbe.shared.waits(miss) } }
    }
    return miss
}

/**
 * **Finds out by itself that the server is back** where no page is waiting for an answer: every title is there, only pictures failed
 * (F-355). While pictures are missing on screen, one of them is asked for at the core's pace (`serverRetryAfter`: 3, 6, 12, 24, then
 * every 30 s), another one each time, so one that never comes holds up nobody. When it comes, all the others are asked for.
 */
internal class PictureProbe(private val now: () -> Long = SystemClock::elapsedRealtime, private val after: (UInt) -> Double = { serverRetryAfter(it, null) }) {
    private var waiting = 0
    private var tries = 0u
    private var next = 0L
    private var asked: PictureMiss? = null

    /** Holds until it is this picture's turn, then lets it load again. Main thread only. */
    suspend fun waits(miss: PictureMiss) {
        if (waiting == 0 && next <= now()) { tries = 0u; next = now() + pause() }
        waiting++
        try {
            while (true) {
                val left = next - now()
                if (left <= 0) break
                delay(left)
            }
            // Whoever wakes first asks; the others see the new time and wait on.
            tries++
            next = now() + pause()
            asked = miss
            miss.again()
        } finally { waiting-- }
    }

    fun came(miss: PictureMiss) {
        if (asked !== miss) return
        asked = null; tries = 0u; next = 0L
        ServerReturn.happened()
    }

    private fun pause() = (after(tries) * 1000).toLong()

    companion object { val shared = PictureProbe() }
}

/** Every picture from a server: Coil's `AsyncImage` that asks again when the server is back. */
@Composable
internal fun ServerPicture(model: Any?, contentDescription: String?, modifier: Modifier = Modifier, alignment: Alignment = Alignment.Center,
                           contentScale: ContentScale = ContentScale.Fit, colorFilter: ColorFilter? = null,
                           transform: (AsyncImagePainter.State) -> AsyncImagePainter.State = { it }, onMissing: () -> Unit = {}) {
    val miss = rememberPictureMiss(model)
    key(miss.tries) {
        AsyncImage(model = model, contentDescription = contentDescription, modifier = modifier, transform = transform,
            onState = {
                when (it) {
                    is AsyncImagePainter.State.Loading -> miss.starts()
                    is AsyncImagePainter.State.Error -> { miss.failed(PictureRetry.mayPass(it.result.throwable)); onMissing() }
                    is AsyncImagePainter.State.Success -> PictureProbe.shared.came(miss)
                    else -> Unit
                }
            },
            alignment = alignment, contentScale = contentScale, colorFilter = colorFilter)
    }
}
