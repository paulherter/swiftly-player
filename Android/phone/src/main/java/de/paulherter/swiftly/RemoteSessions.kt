package de.paulherter.swiftly

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext

/** What another device's playback is doing right now: paused, place and length in seconds (from the core's offerings answer). */
data class RemoteLive(val session: String, val paused: Boolean, val spot: Double, val runtime: Double)

/** Pause or continue the other device; the wanted state shows at once and the next poll confirms it. */
suspend fun SwiftlyApplication.remoteToggle(session: String, pause: Boolean) {
    remoteAsked.value = pause
    val sent = runCatching { withContext(Dispatchers.IO) { rk.foreignPause(session, pause).await() } }.getOrNull()
    if (sent == null || !sent.contains("\"grund\":\"\"")) remoteAsked.value = null
}

/** Move the other device's playback to [seconds]. */
suspend fun SwiftlyApplication.remoteSeek(session: String, seconds: Double) {
    runCatching { withContext(Dispatchers.IO) { rk.foreignSeek(session, maxOf(seconds, 0.0)).await() } }
}
