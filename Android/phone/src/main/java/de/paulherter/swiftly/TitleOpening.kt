package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException

/**
 * F-628. Opening a title can fail before the player has anything to play: no answer, or a title the server no longer hands out (404).
 * The player then shows its failure page, and "Erneut versuchen" opens the title anew. A hint alone went away again and left the loader for good.
 */
internal class TitleOpening {
    private var failed = false
    /** The player's effect is keyed on it: one more is one more open. */
    var tries by mutableIntStateOf(0)
        private set

    /** Runs [open]; false when it failed, after [onFailure]. A player that is left is no failure. */
    suspend fun run(onFailure: () -> Unit, open: suspend () -> Unit): Boolean {
        failed = false
        try { open() } catch (e: CancellationException) { throw e } catch (_: Exception) {
            failed = true
            onFailure()
            return false
        }
        return true
    }

    /** "Erneut versuchen": true when the open itself had failed and now runs again. */
    fun again(): Boolean {
        if (!failed) return false
        failed = false
        tries++
        return true
    }
}
