package de.paulherter.swiftly.tv

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.Episode
import de.paulherter.swiftly.failureWord
import kotlinx.coroutines.CancellationException

/**
 * The episodes strip of the TV's series page in its four states, as tvOS `SeriesView.episodesStrip` tells them apart: there, loading,
 * empty ("Keine Folgen in dieser Staffel", only once the server really answered) and disturbed (it did not; "Erneut versuchen").
 */
internal class SeasonEpisodes(remembered: List<Episode>) {
    var list by mutableStateOf(remembered); private set
    var loads by mutableStateOf(remembered.isEmpty()); private set
    var disrupted by mutableStateOf(false); private set
    var cause by mutableStateOf<String?>(null); private set

    /** Another season: what is remembered of it, else an empty strip that loads. Never the previous season's episodes under the new name. */
    fun show(remembered: List<Episode>) { list = remembered; begin() }

    /** A load or "Erneut versuchen" starts: the strip loads, the old failure does not stay over it. */
    fun begin() { loads = list.isEmpty(); disrupted = false; cause = null }

    fun arrived(episodes: List<Episode>) { list = episodes; loads = false; disrupted = false; cause = null }

    /** The server did not answer, and [cause] says why. Episodes already there stay; an empty strip says so instead of claiming the season has none. */
    fun failed(e: Throwable) {
        loads = false
        cause = failureWord(e)
        disrupted = list.isEmpty()
    }

    /** Nothing to ask for: a series without a season. */
    fun none() { loads = false; disrupted = false; cause = null }

    /** Asks for one season. [current] says whether it is still the chosen one when the answer comes; a late answer changes nothing here. */
    suspend fun load(current: () -> Boolean, fetch: suspend () -> List<Episode>): List<Episode>? {
        begin()
        return try {
            fetch().also { if (current()) arrived(it) }
        } catch (e: CancellationException) { throw e } catch (e: Exception) { if (current()) failed(e); null }
    }
}
