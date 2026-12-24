package de.paulherter.swiftly

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow

/** The rows a Live TV list or guide shows, as the core counts them: the first row and how many from there. */
data class LiveViewport(val first: Int, val count: Int) {
    companion object {
        /** Rows told ahead of the last one on screen, so the next ones are there when they scroll in. */
        const val AHEAD = 4

        /**
         * The rows that hold every channel in [shown]; [order] is the core's row order. A list with a favourites section on top
         * shows its rows in another order, so its own positions say nothing: the channel does. `null` when none of them is a row.
         */
        fun of(shown: Collection<String>, order: List<String>): LiveViewport? {
            val wanted = shown.toSet()
            val first = order.indexOfFirst { it in wanted }
            if (first < 0) return null
            val last = order.indexOfLast { it in wanted }
            return LiveViewport(first, minOf(last + AHEAD, order.lastIndex) - first + 1)
        }
    }

    private val end get() = first + count

    fun holds(other: LiveViewport) = other.first >= first && other.end <= end

    /** The same rows with some more on both sides, inside a list of [size] rows. */
    fun widened(size: Int): LiveViewport {
        val from = maxOf(0, first - SLACK)
        return LiveViewport(from, minOf(size, end + SLACK) - from)
    }
}

/** Rows told beyond the ones on screen: every report makes the page read all rows anew, so one per scrolled row makes a long list stutter. */
private const val SLACK = 16

/**
 * Tells the core which rows [list] shows, again when others scroll in and with every [group]. The core fetches programmes only for the rows it
 * is told: without this the guide stays empty below the first screens. [order] is the core's row order.
 */
@Composable
internal fun ReportVisibleRows(list: LazyListState, group: Any?, order: () -> List<String>, channelOf: (Any) -> String? = { it as? String },
                               tell: (LiveViewport) -> Unit) {
    LaunchedEffect(list, group) {
        var told: LiveViewport? = null
        var toldOrder: List<String>? = null
        snapshotFlow { order() to LiveViewport.of(list.layoutInfo.visibleItemsInfo.mapNotNull { channelOf(it.key) }, order()) }
            .collect { (rows, shown) ->
                if (shown == null || (rows == toldOrder && told?.holds(shown) == true)) return@collect
                told = shown.widened(rows.size).also(tell); toldOrder = rows
            }
    }
}

/**
 * Another [group] begins at its first channel, as on iPhone and iPad. A LazyColumn holds on to its first visible key: "Alle Sender" after
 * "Nachrichten" began at the first news channel, with the channels before it above the screen (F-376). Stand it beside the list's state,
 * not inside a branch that leaves while the group loads. The time a guide is scrolled to stays.
 */
@Composable
internal fun TopWithEveryGroup(list: LazyListState, group: String) {
    val seen = remember(list) { arrayOf(group) }
    if (seen[0] == group) return
    // The store's first answer names the group the page already stands on.
    if (seen[0].isNotEmpty()) list.requestScrollToItem(0)
    seen[0] = group
}
