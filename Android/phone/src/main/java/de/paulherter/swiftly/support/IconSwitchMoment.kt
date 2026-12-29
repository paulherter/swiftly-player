package de.paulherter.swiftly.support

/**
 * **When the launcher icon may change.** Changing it removes the launcher entry the app was opened with, and the system then closes the
 * app's task. So it waits until the user has left the app: no activity of ours stands, none is on its way, nothing plays on in the
 * small window, the screen is on (switching it off is no leaving), and the app did not send the user to another app itself (they come
 * back with "Back" and must find the page they left).
 */
class IconSwitchMoment {
    private var started = 0
    private var sentAway = false
    private var screenOn = true

    /** The app may change its icon now. */
    val free: Boolean get() = left && started == 0 && screenOn && !sentAway
    private var left = false

    fun onStarted() { started++; left = false; sentAway = false; screenOn = true }

    /** The app opens another app's page (browser, store, share sheet). */
    fun onSentAway() { sentAway = true }

    /** An activity of ours stopped; [turning]: it is only being rebuilt. */
    fun onStopped(turning: Boolean, screenOn: Boolean) {
        started = (started - 1).coerceAtLeast(0)
        this.screenOn = screenOn
        left = started == 0 && !turning
    }
}
