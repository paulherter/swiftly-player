package de.paulherter.swiftly

import androidx.compose.ui.unit.Dp
import org.junit.Assert.assertEquals
import org.junit.Test

/** F-102: the loading row of Home has the size of the row that comes, and the wide arrival card ends with its second tile. */
class HomeTileSizeTest {
    private fun size(landscape: Boolean, wide: Boolean) = homeTileSize(landscape, wide).let { it.width.value to it.height.value }

    private fun near(width: Float, height: Float, got: Pair<Float, Float>) {
        assertEquals(width, got.first, 0.1f)
        assertEquals(height, got.second, 0.1f)
    }

    @Test fun thePhoneUsesTheTokens() {
        near(300f, 169f, size(landscape = true, wide = false))
        near(116f, 174f, size(landscape = false, wide = false))
    }

    @Test fun theTabletUsesTheLargerTiles() {
        near(341.4f, 192.3f, size(landscape = true, wide = true))
        near(172f, 258f, size(landscape = false, wide = true))
    }

    /** iOS `Theme.railBlockHeight` (Style.swift:520): 28 + 12 + picture + 8 + 34. */
    @Test fun aRowIsAsTallWhileLoadingAsLoaded() {
        assertEquals(251f, homeRailHeight(landscape = true, wide = false).value, 0.1f)
        assertEquals(256f, homeRailHeight(landscape = false, wide = false).value, 0.1f)
        assertEquals(340f, homeRailHeight(landscape = false, wide = true).value, 0.1f)
    }

    @Test fun theArrivalCardIsTwoTilesAndTheirGapOnTheTablet() {
        assertEquals(694.8f, arrivalWidth(wide = true).value, 0.1f)
        assertEquals(Dp.Unspecified, arrivalWidth(wide = false))
    }
}
