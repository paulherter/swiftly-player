// Twin of Sources/Shared/LaunchEntrance.swift: "Wer schaut?" -> Start, the entrance. One motion with one lead: the picked profile
// circle flies to the header's profile circle as one element on one spring and hands over without a jump; everything else follows
// it on the app's own springs. Start holds its rows, header and tab bar back while the picker stands, then they come in on
// `LaunchTiming`.
//
// The modifiers here (`launchRow`, `launchHeader`, `launchProfile`, `LaunchTabs`) sit on the parts of Start. Without a running
// launch they add nothing at all. Call from the main thread.
package de.paulherter.swiftly.design.parts

import android.os.Handler
import android.os.Looper
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import de.paulherter.swiftly.design.FullDuration
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Seconds after the tap (iOS `LaunchTiming`). */
object LaunchTiming {
    /** The question, the server's name, the button and the other people leave (the sheet's exit spring), at the tap. */
    const val leave = 0.0
    /** The picked circle's flight: position and size together. */
    const val flightStart = 0.02
    /** The flight ends once it rests within 0.1 %: the spring overshoots by 1 % on the way, an earlier hand-over would step. */
    const val flightRestShare = 0.001f
    fun flight(): FiniteAnimationSpec<Float> = SwiftlyPending.launchFlight.spec(visibilityThreshold = flightRestShare)
    /** The picker's ground dissolves (sheet), opacity only. */
    const val groundStart = 0.12
    /** Start's header glyphs (standard), the tab bar (land, 8 up), the rows (land, 12 up). */
    const val headerStart = 0.26
    const val tabsStart = 0.29
    const val tabsRise = 8f
    const val rowStart = 0.33
    const val rowRise = 12f
    /** Start delay of row [index] after the first row (the page's first rail is index 1; strictly increasing): 0, 70, 120 ms. */
    fun rowDelay(index: Int): Double = when {
        index <= 1 -> 0.0
        index == 2 -> 0.07
        index == 3 -> 0.12
        else -> 0.12 + 0.05 * (index - 3)
    }
    /** Reduce Motion: the picker fades as a whole and leaves the tree after this. */
    const val reducedLeave = 0.30

    // The picker's own entrance at a cold start.
    const val enterTitleDelay = 0.08
    const val enterPeopleDelay = 0.16
    const val enterButtonDelay = 0.30
    const val enterScale = 0.96f

    /** Start comes in this long after a way out without a flight. */
    const val plainRelease = 0.05
    /** The rows keep the launch timing this long after they are free. */
    internal const val settle = 2.0
    /** Whatever happens to the picker, Start is never held for longer. */
    internal const val holdAtMost = 10.0
}

/**
 * **The cold start as one state machine**: the picker comes in, a person is chosen, the circle flies to the header and the picker
 * is gone. An event that does not fit the stage changes nothing.
 */
enum class ColdStartStage {
    Entering, Choosing, Leaving, Gone;

    enum class Event { Entered, Chose, Gone }

    /** A person or the button may be pressed. */
    val takesChoice: Boolean get() = this == Entering || this == Choosing

    fun after(event: Event): ColdStartStage = when (event) {
        Event.Entered -> if (this == Entering) Choosing else this
        Event.Chose -> if (takesChoice) Leaving else this
        Event.Gone -> Gone
    }
}

/** Start's rows, header, tab bar and profile circle wait while the picker stands; the flow brings them in on the timeline. */
object LaunchEntrance {
    /** Start shows no rows and no glow. */
    var hold by mutableStateOf(false)
        private set
    /** A launch is running: the parts of Start use the launch timing. `false`: they are as if there were no launch. */
    var entering by mutableStateOf(false)
        private set
    /** The header's glyphs and the tab bar wait for their moment. */
    var headerIn by mutableStateOf(true)
        private set
    var tabsIn by mutableStateOf(true)
        private set
    /** The header's profile circle stands invisible: the flying circle is the one picture until it lands on this spot. */
    var profileHeld by mutableStateOf(false)
        private set
    /** Where the header's profile circle stands (window, px); reported by the header, read at the tap. */
    var headerProfile: Rect = Rect.Zero
        internal set

    private val main = Handler(Looper.getMainLooper())
    private var generation = 0
    private var releasing = false

    private fun after(seconds: Double, run: () -> Unit) { main.postDelayed(run, (seconds.coerceAtLeast(0.0) * 1000).toLong()) }

    /** Before the picker's first frame. */
    fun begin() {
        releasing = false
        generation++
        hold = true
        entering = true
        headerIn = false
        tabsIn = false
        profileHeld = true
        headerProfile = Rect.Zero
        val mine = generation
        after(LaunchTiming.holdAtMost) { if (mine == generation && hold) release(0.0) }
    }

    /** Whatever closed the picker, Start is never left held: frees it unless a release is already on its way. */
    fun ensureReleased() {
        if (hold && !releasing) release(LaunchTiming.plainRelease)
    }

    /**
     * The rows start [delay] seconds from now. [chrome]: header, tab bar and profile circle come with them (every way out but the
     * flight, which brings them on its own times).
     */
    fun release(delay: Double, chrome: Boolean = true) {
        if (!hold) return
        generation++
        releasing = true
        val mine = generation
        after(delay) {
            if (mine != generation) return@after
            hold = false
            releasing = false
            if (chrome) settleChrome()
            after(LaunchTiming.settle) { if (mine == generation) entering = false }
        }
    }

    private fun settleChrome() {
        headerIn = true
        tabsIn = true
        profileHeld = false
    }

    /** **The flight's tap**: the page's parts come in on the table, each at its time after the tap. */
    internal fun playStart() {
        release(LaunchTiming.rowStart, chrome = false)
        after(LaunchTiming.headerStart) { headerIn = true }
        after(LaunchTiming.tabsStart) { tabsIn = true }
    }

    /** The flying circle rests exactly on the header's: the header's own picture takes over in the same frame. */
    internal fun handOver() { profileHeld = false }
}

/**
 * 0 or 1, following [on] with [spec] after [delaySeconds]; turned round midway it goes on from where it is. Reduce Motion: the short
 * fade without a delay, or at once where [cuts].
 */
@Composable
internal fun launchValue(on: Boolean, spec: FiniteAnimationSpec<Float>, delaySeconds: Double = 0.0, cuts: Boolean = false): State<Float> {
    val reduce = LocalReduceMotion.current
    val value = remember { Animatable(if (on) 1f else 0f) }
    LaunchedEffect(on) {
        val goal = if (on) 1f else 0f
        if (value.value == goal && !value.isRunning) return@LaunchedEffect
        if (!reduce) {
            if (delaySeconds > 0) delay((delaySeconds * 1000).toLong())
            value.animateTo(goal, spec)
        } else if (cuts) value.snapTo(goal)
        else withContext(FullDuration) { value.animateTo(goal, SwiftlyMotion.reducedFade()) }
    }
    return value.asState()
}

/** A row of Start: invisible while the picker stands, then it fades in and rises 12, each row a little later (`LaunchTiming.rowDelay`). */
fun Modifier.launchRow(index: Int): Modifier = composed {
    if (!LaunchEntrance.entering) return@composed Modifier
    val present = !LaunchEntrance.hold
    val reduce = LocalReduceMotion.current
    val fade = remember { Animatable(if (present) 1f else 0f) }
    val land = remember { Animatable(if (present) 1f else 0f) }
    LaunchedEffect(present) {
        if (!present) { fade.snapTo(0f); land.snapTo(0f); return@LaunchedEffect }
        if (reduce) {
            land.snapTo(1f)
            withContext(FullDuration) { fade.animateTo(1f, SwiftlyMotion.reducedFade()) }
            return@LaunchedEffect
        }
        delay((LaunchTiming.rowDelay(index) * 1000).toLong())
        launch { fade.animateTo(1f, SwiftlyMotion.spec(SwiftlyMotion.Role.Standard)) }
        land.animateTo(1f, SwiftlyMotion.spec(SwiftlyMotion.Role.EmphasizedLand))
    }
    Modifier.graphicsLayer {
        alpha = fade.value.coerceIn(0f, 1f)
        translationY = (1f - land.value) * LaunchTiming.rowRise * density
    }
}

/** A part of Start's header (title, watchlist, what a page adds): fades in at its moment. */
fun Modifier.launchHeader(): Modifier = composed {
    if (!LaunchEntrance.entering) return@composed Modifier
    val shown = animateAlphaAsState(if (LaunchEntrance.headerIn) 1f else 0f, motion(SwiftlyMotion.Role.Standard), LocalReduceMotion.current, "launchHeader")
    Modifier.graphicsLayer { alpha = shown.value.coerceIn(0f, 1f) }
}

/** The header's profile picture: reports its place for the flight and stands invisible until the flying circle rests on it. */
fun Modifier.launchProfile(): Modifier = composed {
    if (!LaunchEntrance.entering) return@composed Modifier
    Modifier.onGloballyPositioned { LaunchEntrance.headerProfile = it.boundsInWindow() }
        .graphicsLayer { alpha = if (LaunchEntrance.profileHeld) 0f else 1f }
}

/** Around the bottom bar: only its tabs fade and rise; its blurred ground stands from the first frame. */
@Composable
fun LaunchTabs(content: @Composable () -> Unit) {
    val entry = if (!LaunchEntrance.entering) SwiftlyTabItemsEntry.Shown else {
        val reduce = LocalReduceMotion.current
        val shown by animateAlphaAsState(if (LaunchEntrance.tabsIn) 1f else 0f, motion(SwiftlyMotion.Role.EmphasizedLand), reduce, "launchTabs")
        SwiftlyTabItemsEntry(rise = if (reduce) 0f else (1f - shown) * LaunchTiming.tabsRise, opacity = shown.coerceIn(0f, 1f))
    }
    CompositionLocalProvider(LocalSwiftlyTabItemsEntry provides entry, content = content)
}
