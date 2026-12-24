package de.paulherter.swiftly

import de.paulherter.swiftly.tv.tvPreviewCenter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** u9b-2: a trickplay sheet is decoded at display size and the sheets in memory stay under a byte budget. */
class TrickplayBudgetTest {
    @Test fun coldTrickplaySheetKeepsTimeAlignedAtBothEdges() {
        for ((target, expected) in listOf(65 to 100, 500 to 500, 935 to 900)) {
            assertEquals(expected, tvPreviewCenter(target, 1000, 80, 200))
            assertEquals(expected, tvPreviewCenter(target, 1000, 200, 200))
            assertEquals(target, tvPreviewCenter(target, 1000, 80, 0))
        }
    }

    // A common server sheet: 10 x 10 tiles of 320 x 180, 3200 x 1800 px; 23 MB as an ARGB bitmap.
    private val detail = TrickplayDetail(320, 180, 10, 10, 400, 10_000)
    private val originalBytes = 3200L * 1800 * 4

    @Test fun decodedSheetIsAtMostThirtyPercentOfTheOriginalBitmap() {
        val (w, h) = trickplaySheetTarget(detail)
        assertTrue("decoded $w x $h = ${trickplayBytes(w, h)} bytes", trickplayBytes(w, h) * 10 <= originalBytes * 3)
    }

    @Test fun aSmallSheetIsNeverScaledUp() {
        val small = TrickplayDetail(160, 90, 5, 5, 25, 10_000)
        assertEquals(800 to 450, trickplaySheetTarget(small))
    }

    @Test fun tileRectFollowsTheDecodedScale() {
        val tile = detail.tile(25.0)!!       // n = 2, column 2, row 0
        val r = detail.tileRect(tile, 1600, 900)
        assertEquals(TileRect(320, 0, 160, 90), r)
    }

    @Test fun tileRectStaysInsideTheDecodedSheet() {
        val tile = detail.tile(1e9)!!        // the last tile
        val r = detail.tileRect(tile, 1601, 901)
        assertTrue(r.x + r.width <= 1601 && r.y + r.height <= 901)
    }

    @Test fun cacheKeepsTheNewestSheetsUnderTheBudget() {
        val cache = ByteBudgetCache<Int, Long>(limit = 25L) { it }
        cache[1] = 10; cache[2] = 10; cache[3] = 10
        assertNull(cache[1])
        assertEquals(10L, cache[2]); assertEquals(10L, cache[3])
        assertTrue(cache.bytes <= 25L)
    }

    @Test fun cacheAlwaysKeepsTheNewestEvenWhenItAloneIsOverTheBudget() {
        val cache = ByteBudgetCache<Int, Long>(limit = 5L) { it }
        cache[1] = 10
        assertEquals(10L, cache[1])
    }

    @Test fun clearReleasesEverything() {
        val cache = ByteBudgetCache<Int, Long>(limit = 100L) { it }
        cache[1] = 10; cache.clear()
        assertEquals(0L, cache.bytes); assertNull(cache[1])
    }
}
