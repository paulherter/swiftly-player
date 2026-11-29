package de.paulherter.swiftly

/**
 * Owns `FLAG_KEEP_SCREEN_ON` of the player window; `apply(true)` adds the flag, `apply(false)` clears it.
 *
 * **The flag follows the core's "playing" state and nothing else** (u9a-6): nothing sets it before the first
 * play, so a start that fails (or a title that never plays) leaves the screen to the system timeout. On TV
 * the screensaver and on the phone the display timeout may run again as soon as playback is not running.
 */
class ScreenKeep(private val apply: (Boolean) -> Unit) {
    private var on = false

    /** The core's play state changed (or was read again on a tick). */
    fun playing(running: Boolean) {
        if (running == on) return
        on = running
        apply(running)
    }

    /** The start failed or the player closes: always clear, whatever was set before. */
    fun failed() {
        on = false
        apply(false)
    }
}
