package de.paulherter.swiftly

/**
 * **Does the running stream still deliver?** The counting behind `PlayItem.streamCheck`; what the counted seconds mean is the core's
 * rule ([advice]: `streamWatchRat`, [picturesStand]: `streamWatchImagesState`).
 *
 * It only counts while the title plays. [rest] is called whenever playing stops or starts: a pause is no standstill, no missing picture
 * and no buffer that stopped growing (22.12.: nine seconds of pause counted as nine seconds without a picture, the healthy stream was
 * rebuilt and the player said "Verbindung unterbrochen"). All times are milliseconds of the same clock.
 */
internal class StreamStandstill(
    /** (seconds of standstill, seconds since the last new bytes, now) -> the core's word. */
    private val advice: (Double, Double, Long) -> String,
    private val picturesStand: (Long, Long) -> Boolean,
    private val reconnect: String,
) {
    /** What one look says: whether the clock runs, and why the stream has to be rebuilt (`null`: it does not). */
    class Look(val clockRuns: Boolean, val reason: String?, val advice: String = "")

    private var standsSince: Long? = null
    private var pictureStandsSince: Long? = null
    private var bytesGrew = 0L
    private var bytes = 0L
    private var pictures = -1L
    /** The clock at the last look at which it ran; -1 before the first. */
    var lastTime = -1L; private set

    /** A new media: its counters start anew. */
    fun newStream(now: Long) {
        rest(now)
        bytes = 0; pictures = -1; lastTime = -1
    }

    /** The title does not play, or starts to play again: what was counted until now says nothing about the stream. */
    fun rest(now: Long) {
        standsSince = null; pictureStandsSince = null; bytesGrew = now
    }

    fun look(now: Long, time: Long, bytesRead: Long, picturesShown: Long): Look {
        // If the buffer grows, the stream is alive.
        if (bytesRead > bytes) bytesGrew = now
        bytes = bytesRead
        if (time == lastTime || time <= 0) {
            val stands = now - (standsSince ?: now.also { standsSince = it })
            val word = word(stands, now)
            return Look(false, if (word == reconnect) "Bild steht seit ${stands / 1000} s" else null, word)
        }
        lastTime = time
        standsSince = null
        // **The clock runs, but does a frame arrive?** (iOS `imageFlow`: measured 76 s of frozen picture with a running clock.)
        if (!picturesStand(pictures, picturesShown)) pictureStandsSince = null
        else if (pictureStandsSince == null) pictureStandsSince = now
        pictures = picturesShown
        val since = pictureStandsSince ?: return Look(true, null)
        if (word(now - since, now) != reconnect) return Look(true, null)
        pictureStandsSince = null
        return Look(true, "kein neues Bild seit ${(now - since) / 1000} s, Uhr laeuft weiter")
    }

    private fun word(stands: Long, now: Long) = advice(stands / 1000.0, (now - bytesGrew) / 1000.0, now)
}
