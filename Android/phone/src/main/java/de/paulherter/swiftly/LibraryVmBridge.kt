package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Badge
import de.paulherter.swiftly.rustcore.LibraryVm
import de.paulherter.swiftly.rustcore.LoadState
import de.paulherter.swiftly.rustcore.Tile
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * What the pages read off the core's grid (`LibraryVm`): the page classes keep their own names (`items`, `loads`, `disrupted`), the core
 * keeps the list. One place for the tile and the load state, shared by the library page and the Merkliste.
 */
internal fun gridTileOf(t: Tile): GridTile {
    var mark: String? = null
    var count = 0
    for (b in t.badges) when (b) {
        is Badge.Watched -> { mark = "gesehen"; count = 0 }
        is Badge.Unplayed -> if (mark == null) { mark = "offen"; count = b.count.toInt() }
        is Badge.Seasons -> if (mark == null) { mark = "staffeln"; count = b.count.toInt() }
        else -> {}
    }
    // Year and runtime ride along for the hold menu's line (worded only when a tile is drawn, see `GridTileView`).
    return GridTile(t.id, t.title, t.facts.kind.orEmpty(), t.subtitle, t.image?.address, t.progress?.toDouble(), mark, count, null, t.rowKey,
        year = t.facts.year, runTimeTicks = t.facts.runTimeTicks, positionTicks = t.facts.positionTicks)
}

/** The page's three words for the core's load state. */
internal enum class VmShows { Waiting, Titles, Nothing, Disrupted }

internal fun vmShows(load: LoadState, hasTiles: Boolean): VmShows = when {
    hasTiles -> VmShows.Titles
    load is LoadState.Idle || load is LoadState.Loading || load is LoadState.Refreshing -> VmShows.Waiting
    load is LoadState.Empty -> VmShows.Nothing
    else -> VmShows.Disrupted
}

/** Calls [apply] now and after every change the core announces, until the job is cancelled. */
internal fun CoroutineScope.followVm(core: LibraryVm, apply: () -> Unit): Job = launch {
    var seen = core.version()
    apply()
    while (isActive) {
        try {
            seen = core.changed(seen).version
            apply()
            // Changes that follow each other within a blink show once.
            delay(30)
        } catch (e: CancellationException) { throw e } catch (_: Exception) { delay(500) }
    }
}
