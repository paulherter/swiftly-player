package de.paulherter.swiftly.tv

import de.paulherter.swiftly.LiveViewport
import de.paulherter.swiftly.rustcore.LiveGuideRow
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The TV guide reads programmes only near the rows on screen; every row keeps its place and its channel. */
class GuideRowsNearTest {
    private val ids = (0 until 200).map { "k$it" }
    private val asked = mutableListOf<IntRange>()
    /** The core's rows: `loaded` tells them from the empty ones. */
    private fun core(first: Int, count: Int): List<LiveGuideRow> {
        asked += first until first + count
        return (first until minOf(200, first + count)).map { LiveGuideRow(ids[it], it.toUInt(), emptyList(), true) }
    }

    @Test fun aLongListReadsOnlyTheRowsAroundTheScreen() {
        val rows = guideRowsNear(LiveViewport(144, 45), 200, ids, ::core)
        assertEquals(listOf(144 until 189), asked)
        assertEquals(ids, rows.map { it.channelId })
        assertEquals((0u until 200u).toList(), rows.map { it.index })
        assertEquals((144 until 189).toList(), rows.indices.filter { rows[it].loaded })
    }

    @Test fun aListShorterThanBeforeStillReadsItsEnd() {
        assertEquals(3, guideRowsNear(LiveViewport(144, 45), 3, ids.take(3), ::core).size)
        assertTrue(guideRowsNear(LiveViewport(0, 40), 0, emptyList(), ::core).isEmpty())
        assertTrue(guideRowsNear(LiveViewport(0, 40), 3, ids.take(3)) { a, b -> core(a, b) }.all { it.loaded })
    }
}
