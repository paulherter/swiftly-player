package de.paulherter.swiftly

import java.net.HttpURLConnection
import java.net.URL

/**
 * **When a film whose stream broke off goes on by itself** (F-651; the same rules as `PlayerComeBack.swift` and `come_back.rs`).
 *
 * The player gives a stream up that brings no picture for half a minute and leaves the rest to the viewer. This says when the app
 * presses "Erneut versuchen" itself: only while the server answers, with a growing gap between the tries, and not once the break is
 * [LIMIT] old, so that nothing starts to play in a room somebody left long ago. Times are seconds of a clock that goes on in sleep.
 */
internal class ComeBack {
    enum class Shown {
        /** The picture runs. */
        PLAYS,
        /** The stream broke off and the player gave it up. */
        BROKEN,
        /** Anything else (a pause, a load, the end). */
        OTHER,
    }

    private var since: Double? = null
    private var tries = 0
    /** No try before this. */
    private var next = 0.0
    /** Since when the picture runs again. */
    private var runs: Double? = null
    private var looked: Double? = null

    /** The film was to play when it broke off, and nobody paused or left it since. */
    var wanted = false; private set

    /** The player gave the stream up; [plays]: it was to play, and playing it again can help (a refused format stays refused). */
    fun brokeOff(plays: Boolean) { wanted = plays }

    /** A pause, the sleep timer, leaving the app, another app's sound: only the button plays it from here. */
    fun staysStill() { wanted = false }

    /** Follows what the player shows. `true`: a try is allowed now, if the server answers. */
    fun due(shown: Shown, now: Double): Boolean {
        val last = looked ?: now
        looked = now
        // The device slept: a break found then is as old as the last look before.
        if (now - last > SLEPT) { since = since ?: last; runs = null }
        when (shown) {
            Shown.PLAYS -> {
                if (since == null) return false
                val from = runs ?: now.also { runs = it }
                if (now - from >= OVER) { since = null; runs = null; tries = 0; next = 0.0 }
                return false
            }
            Shown.OTHER -> { runs = null; return false }
            Shown.BROKEN -> {
                runs = null
                val from = since ?: now.also { since = it }
                return wanted && now >= next && now - from <= LIMIT
            }
        }
    }

    /** A try goes out: the next one waits longer. */
    fun tried(now: Double) {
        next = now + minOf(GAP * (1 shl minOf(tries, 8)), GAP_MOST)
        tries++
    }

    companion object {
        /** Seconds after the break in which the film may go on by itself. */
        const val LIMIT = 300.0
        /** Seconds to the second try; every further gap is twice as long, up to [GAP_MOST]. */
        private const val GAP = 5.0
        private const val GAP_MOST = 60.0
        /** A break is over once the picture ran this many seconds: the next one counts anew. */
        private const val OVER = 30.0
        /** Seconds without a look that mean the device slept. */
        private const val SLEPT = 60.0
    }
}

/** Whether the server of a stream answers at all. Any answer counts, a refusal too: only silence keeps the film waiting. */
internal object StreamServer {
    private const val WAIT_MS = 4_000

    /** The address asked: nothing of the stream's own goes along, it carries the access key. */
    fun question(stream: String): URL? = runCatching {
        val u = URL(stream)
        if (u.protocol != "http" && u.protocol != "https") null else URL(u.protocol, u.host, u.port, "/System/Info/Public")
    }.getOrNull()

    /** Blocks; off the main thread only. */
    fun answers(stream: String): Boolean {
        val ask = question(stream) ?: return false
        return runCatching {
            val c = ask.openConnection() as HttpURLConnection
            try {
                c.connectTimeout = WAIT_MS; c.readTimeout = WAIT_MS
                c.instanceFollowRedirects = false; c.useCaches = false
                c.responseCode > 0
            } finally { c.disconnect() }
        }.getOrDefault(false)
    }
}
