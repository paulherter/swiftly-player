package de.paulherter.swiftly.tv

import de.paulherter.swiftly.shared.DesignTokens

/** The guide's sums, apart from the page: which minutes are on screen and where the view goes (tvOS `TVLiveGuideView`). */
internal object LiveGuideMath {
    /** One step of the time ruler. */
    const val STEP = 30

    /** Minutes between the channel column and the screen's right edge: [width] and [edge] in tvOS points. */
    fun viewportMinutes(width: Int, edge: Int, column: Int, perMinute: Int): Int = (width - edge - column) / perMinute

    /** The minutes this app's guide shows on a 1920 point wide screen. */
    val viewport: Int = viewportMinutes(1920, 80, DesignTokens.Tv.SIZE_GUIDE_CHANNEL_COLUMN.toInt(), DesignTokens.Tv.SIZE_GUIDE_POINTS_PER_MINUTE.toInt())

    /** One screen of time less one step, so a bit of the last stretch stays in sight. */
    fun pageStep(viewport: Int): Int = maxOf(STEP, (viewport / STEP - 1) * STEP)

    fun visible(start: Int, end: Int, scroll: Int, viewport: Int): Boolean = end > scroll && start < scroll + viewport

    /** Where the view stands once a programme is in sight: one already partly in view leaves it where it is. */
    fun reveal(start: Int, end: Int, scroll: Int, viewport: Int): Int {
        var at = scroll
        while (at > 0 && end <= at) at -= STEP
        while (start >= at + viewport) at += STEP
        return maxOf(0, at)
    }

    /** Whether the now line stands in the view. */
    fun nowInView(now: Int, scroll: Int, viewport: Int): Boolean = now >= scroll && now <= scroll + viewport
}

/**
 * **OK on the guide**: a short press acts when it is let go, a held one opens the channel menu while it is still down, and its release
 * does nothing. Repeats of a held key never act, and a release whose press began elsewhere belongs to that other place.
 */
internal class LivePress(private val holdMs: Long = HOLD_MS) {
    private var armed = false

    /** The key went down or repeats; `true`: the hold is long enough, open the menu. */
    fun down(repeat: Int, heldMs: Long, longPress: Boolean): Boolean {
        if (repeat == 0) { armed = true; return false }
        if (!armed || !(longPress || heldMs >= holdMs)) return false
        armed = false
        return true
    }

    /** The key was let go; `true`: it was a click. */
    fun up(): Boolean = armed.also { armed = false }

    companion object { const val HOLD_MS = 500L }
}

/** Whether the screen must stay awake: the channel plays or is about to, not while it is paused, ended or broken. */
internal fun liveKeepsAwake(playWhenReady: Boolean, state: Int): Boolean =
    playWhenReady && (state == androidx.media3.common.Player.STATE_READY || state == androidx.media3.common.Player.STATE_BUFFERING)
