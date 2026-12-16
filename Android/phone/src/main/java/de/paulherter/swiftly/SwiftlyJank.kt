package de.paulherter.swiftly

import android.app.Activity
import android.app.Application
import android.os.Bundle
import android.util.Log
import android.view.View
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView
import androidx.metrics.performance.JankStats
import androidx.metrics.performance.PerformanceMetricsState

/**
 * **Jank per screen** (`Design-Arbeit/android-1zu1/effekte/05-messung.md`). Every resumed activity gets a [JankStats] on its window; each
 * frame lands in the bucket of the screen that is open ([JankScreen]). A summary line per screen goes to logcat under the tag `Swiftly`
 * when the screen changes or the app pauses: `jank screen=Start frames=412 janky=9 (2.2%) p50=5.1ms p99=19.4ms refresh=120Hz`.
 * A frame counts as janky when it takes longer than 1.5 refresh intervals (stricter than the library's 2x; `jankHeuristicMultiplier`).
 */
object SwiftlyJank {
    private const val TAG = "Swiftly"
    private const val SCREEN_KEY = "Screen"
    private class Bucket { val ms = ArrayList<Float>(); var janky = 0 }
    private val buckets = LinkedHashMap<String, Bucket>()
    private val trackers = HashMap<Activity, JankStats>()

    fun install(app: Application) {
        app.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            override fun onActivityResumed(activity: Activity) {
                val window = activity.window ?: return
                val decor = window.decorView
                // The state holder lives on the window's view hierarchy; Compose screens put their name into it.
                PerformanceMetricsState.getHolderForHierarchy(decor)
                trackers.getOrPut(activity) {
                    JankStats.createAndTrack(window) { frame ->
                        val screen = frame.states.lastOrNull { it.key == SCREEN_KEY }?.value ?: "Main"
                        record(screen, frame.frameDurationUiNanos / 1_000_000f, frame.isJank)
                    }.also { it.jankHeuristicMultiplier = 1.5f }
                }.isTrackingEnabled = true
            }
            override fun onActivityPaused(activity: Activity) { trackers[activity]?.isTrackingEnabled = false; flush(activity) }
            override fun onActivityDestroyed(activity: Activity) { trackers.remove(activity) }
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
            override fun onActivityStarted(activity: Activity) {}
            override fun onActivityStopped(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
        })
    }

    private fun record(screen: String, ms: Float, janky: Boolean) {
        synchronized(buckets) {
            val b = buckets.getOrPut(screen) { Bucket() }
            if (b.ms.size < 50_000) b.ms.add(ms)
            if (janky) { b.janky++; Log.i(TAG, "jank frame screen=$screen ${"%.1f".format(ms)}ms") }
        }
    }

    /** Writes one summary line per screen that has frames, then starts them from zero. */
    fun flush(activity: Activity? = null) {
        val hz = @Suppress("DEPRECATION") activity?.windowManager?.defaultDisplay?.refreshRate?.toInt() ?: 0
        val lines = synchronized(buckets) {
            val out = buckets.filter { it.value.ms.size > 0 }.map { (screen, b) ->
                val sorted = b.ms.sorted()
                fun p(q: Double) = sorted[((sorted.size - 1) * q).toInt()]
                "jank screen=$screen frames=${sorted.size} janky=${b.janky} (${"%.1f".format(100f * b.janky / sorted.size)}%) " +
                    "p50=${"%.1f".format(p(0.5))}ms p90=${"%.1f".format(p(0.9))}ms p99=${"%.1f".format(p(0.99))}ms refresh=${hz}Hz"
            }
            buckets.clear(); out
        }
        lines.forEach { Log.i(TAG, it) }
    }

    internal fun screen(view: View, name: String?) {
        PerformanceMetricsState.getHolderForHierarchy(view).state?.let { if (name == null) it.removeState(SCREEN_KEY) else it.putState(SCREEN_KEY, name) }
    }
}

/** Tells the jank counter which screen is open while this is in the composition; the frames of the page frames call it with the page's title. */
@Composable
fun JankScreen(name: String) {
    val view = LocalView.current
    DisposableEffect(view, name) {
        SwiftlyJank.flush()
        SwiftlyJank.screen(view, name)
        onDispose { SwiftlyJank.flush(); SwiftlyJank.screen(view, null) }
    }
}
