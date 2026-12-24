package de.paulherter.swiftly

/**
 * **How long has the title been without a new picture?** (F-283) The counting behind `PlayItem.pictureCheck`; when the player stops
 * waiting is the core's rule ([givesUp]: `playerStreamGivesUp`).
 *
 * Unlike [StreamStandstill] it goes on through every rebuild of the stream: only a picture, a pause ([rest]) or a jump of the viewer
 * ([restart]) starts it anew. A clock that runs is no picture, unless loaded data lies ahead of it: then the title plays, over a
 * still or a sound that outlasts the video track. "Picture" is a decoded one: without a surface (sound in the background)
 * the decoder shows none and the title still plays. All times are milliseconds of the same clock.
 */
internal class PictureWait(
    /** (seconds without a picture, seconds since the last new bytes or `null`) -> over. */
    private val givesUp: (Double, Double?) -> Boolean,
) {
    private var since: Long? = null
    private var pictures = 0L
    private var bytes = 0L
    private var bytesGrew: Long? = null
    /** The title has shown a picture at all; one without (sound only) cannot miss any. */
    private var seen = false

    /** The next look only takes over the counters: they may still hold the pictures and bytes from before the jump or the rebuild. */
    private var takesOver = true

    /** The last jump of the viewer has not brought a picture yet. */
    var jumpOpen = false; private set

    /** Another title. */
    fun newTitle() { since = null; seen = false; jumpOpen = false; pictures = 0; bytes = 0; bytesGrew = null; takesOver = false }

    /** The same title from a new connection: the wait goes on. */
    fun newStream() { takesOver = true }

    /** The title does not want to play. */
    fun rest() { since = null }

    /** The viewer jumped ([jump]) or asked for another try: the wait starts here. */
    fun restart(now: Long, jump: Boolean) { since = now; takesOver = true; if (jump) jumpOpen = true }

    /** One look while the title should play; [stocked]: the clock runs with data loaded ahead of it. `true`: the player gives up. */
    fun look(now: Long, picturesDecoded: Long, bytesRead: Long, stocked: Boolean): Boolean {
        val counted = !takesOver
        takesOver = false
        if (counted && bytesRead > bytes) bytesGrew = now
        bytes = bytesRead
        // The counter also starts anew when the decoder does.
        val fresh = counted && picturesDecoded > 0 && picturesDecoded != pictures
        pictures = picturesDecoded
        if (fresh) seen = true
        if (fresh || stocked) { jumpOpen = false; since = now; return false }
        if (!seen) return false
        return givesUp(missing(now) / 1000.0, bytesGrew?.let { (now - it) / 1000.0 })
    }

    /** Milliseconds without a picture; 0 while nothing is waited for. */
    fun missing(now: Long): Long = now - (since ?: now.also { if (seen) since = it })

    /** A clock that runs now counts as played. A jump has to bring its first picture; after that a gap of a second is none. */
    fun counts(now: Long): Boolean = !seen || (!jumpOpen && (since ?: now) > now - GAP_MS)

    companion object { const val GAP_MS = 1000L }
}
