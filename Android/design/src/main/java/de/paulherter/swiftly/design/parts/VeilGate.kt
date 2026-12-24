// Twin of Parts/VeilGate.swift: the cold start's first frame stands still. The blur veils (header, tab bar, the "Wer schaut?"
// backdrop) blur what is behind them; at launch nothing is behind them yet, so a veil drawn from frame one shows its bare
// material. The app holds the gate at launch ([hold]); the veils draw nothing while it is held and come up once, softly, when the
// first content frame stands ([releaseAfterFirstFrame]). Apps that never hold it see the veils as before.
//
// iOS -> Android: `@Observable` becomes Compose state (`open` is read in composition, so a veil recomposes when it opens);
// `Task.sleep` becomes a main-looper delay; `CADisplayLink` becomes two `Choreographer` frame callbacks. Call from the main thread.
package de.paulherter.swiftly.design.parts

import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.design.SwiftlyPending

object SwiftlyVeilGate {
    /** `true` when veils may draw. Starts open; only [hold] closes it. */
    var open by mutableStateOf(true)
        private set

    private val main = Handler(Looper.getMainLooper())
    private val failsafe = Runnable { release() }
    private var waiting = false

    /**
     * Closes the gate at the very start of the process, before the first frame. Opens by itself after
     * `SwiftlyPending.veilFailsafe` seconds, so a page that never reaches its first frame cannot lose its veils.
     */
    fun hold() {
        if (!open) return
        open = false
        main.postDelayed(failsafe, (SwiftlyPending.veilFailsafe * 1000).toLong())
    }

    /** Opens the gate now. */
    fun release() {
        main.removeCallbacks(failsafe)
        waiting = false
        if (open) return
        open = true
    }

    /**
     * Opens the gate once two display frames have been shown after the call: the first puts the page that was just built on
     * screen, the second is the first frame that stands with it.
     */
    fun releaseAfterFirstFrame() {
        if (open || waiting) return
        waiting = true
        val choreographer = Choreographer.getInstance()
        choreographer.postFrameCallback { choreographer.postFrameCallback { release() } }
    }
}
