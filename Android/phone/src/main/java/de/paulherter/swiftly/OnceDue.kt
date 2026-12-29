package de.paulherter.swiftly

import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import kotlinx.coroutines.ensureActive

/**
 * **A request kept in a state and answered once** (a link from outside, a notice that is due). [prepare] may wait and ask the server;
 * what it returns shows the answer, `null` shows nothing. The request is cleared only then: cleared first, it changed the key of its
 * own effect, which cancelled itself at the first wait, and nothing was ever shown. While [ready] is false the request stays.
 */
@Composable
internal fun <T> OnceDue(request: MutableState<T>, nothing: T, ready: Boolean = true, prepare: suspend (T) -> (() -> Unit)?) {
    val due = request.value
    LaunchedEffect(due, ready) {
        if (due == nothing || !ready) return@LaunchedEffect
        val show = prepare(due)
        // A newer request or a page in front came meanwhile: this answer is void, also where [prepare] swallowed the cancelling.
        ensureActive()
        request.value = nothing
        show?.invoke()
    }
}

/**
 * The link an activity starts with. A restored activity and one from the list of recent apps get their old intent again: that link was
 * answered back then, a film must not start by itself.
 */
internal fun linkAtCreate(restored: Boolean, intent: Intent?): Uri? =
    if (restored || intent == null || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) null else intent.data

/**
 * Never two at once: after several episodes in a row the rating question still waits for the player to close when the Discord notice
 * falls due. Then nothing is marked as shown, and the next finished title brings the notice.
 */
internal fun nudgeNow(due: String, ratingWaits: Boolean): String = if (due == "discord" && ratingWaits) "" else due
