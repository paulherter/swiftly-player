package de.paulherter.swiftly

import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow

/** A list that comes page by page, as its grid sees it. Everything here is observable. */
interface PagedTiles {
    val items: List<GridTile>
    /** The server has more than what is shown. */
    val stillMorePresent: Boolean
    /** The list is being read again, also behind tiles that stand. */
    val reloading: Boolean
    /** The next page is on its way. */
    val fetching: Boolean
}

/**
 * **When the end of a list asks for its next page** (F-442, iOS `ListEnd`). Scrolling into the last rows asks. A list that is taken over
 * in place moves nothing, so it asks by itself, once: with other titles, or when a reload is over, because a request during a reload may
 * have been dropped. When asking brought nothing, only scrolling, another list or a reload asks again.
 */
internal class ListEnd {
    private var shown = emptyList<String>()
    private var askedAt: Int? = null
    private var reloaded = false

    /** [last]: the last grid item in view, counted from the first title; [reach]: how many titles before the end count as the end. */
    fun asks(ids: List<String>, last: Int, reach: Int, more: Boolean, reloading: Boolean, fetching: Boolean): Boolean {
        if (ids != shown || (reloaded && !reloading)) { shown = ids; askedAt = null }
        reloaded = reloading
        // What stands below the titles does not count: placeholders and "Erneut versuchen" take turns there, and each change would ask
        // a silent server again, without end.
        val at = minOf(last, ids.size - 1)
        if (!more || fetching || at < 0 || at < ids.size - reach || at == askedAt) return false
        askedAt = at
        return true
    }
}

private data class EndLook(val last: Int, val items: List<GridTile>, val more: Boolean, val reloading: Boolean, val fetching: Boolean)

/** Asks for the next page of [list] from the third-to-last row on ([ListEnd]); [before]: full rows above the first tile. */
@Composable
internal fun AsksAtTheEnd(grid: LazyGridState, columns: Int, list: PagedTiles, before: Int = 0, loadMore: suspend () -> Unit) {
    val ask by rememberUpdatedState(loadMore)
    LaunchedEffect(grid, columns, list) {
        val end = ListEnd()
        snapshotFlow {
            EndLook((grid.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1) - before, list.items, list.stillMorePresent, list.reloading, list.fetching)
        }.collect { if (end.asks(it.items.map(GridTile::id), it.last, columns * 3, it.more, it.reloading, it.fetching)) ask() }
    }
}
