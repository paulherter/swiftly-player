package de.paulherter.swiftly.tv

import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import de.paulherter.swiftly.PLAY_ON_PREFIX
import de.paulherter.swiftly.shared.Glyph
import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a TV menu opens and what stands in it, in what order (tvOS: at the tile or button, `TitleActionRank`, one "Abspielen auf …"). */
class TvPanelPlaceTest {
    private val window = IntSize(1920, 1080)
    private fun spot(place: TvPanelPlace, trigger: IntRect, panel: IntSize = IntSize(620, 300)) = tvPanelSpot(place, trigger, panel, window, edge = 80, air = 48, gap = 16)

    @Test fun underTheButtonAtItsLeftEdge() = assertEquals(IntOffset(200, 516), spot(TvPanelPlace.Under, IntRect(200, 400, 400, 500)))

    @Test fun underTheButtonAtItsRightEdgeWhereItWouldRunOff() = assertEquals(IntOffset(1180, 516), spot(TvPanelPlace.Under, IntRect(1600, 400, 1800, 500)))

    @Test fun besideTheTileOnTheRight() = assertEquals(IntOffset(424, 300), spot(TvPanelPlace.Beside, IntRect(200, 300, 408, 612)))

    @Test fun besideTheLastTileOnTheLeft() = assertEquals(IntOffset(964, 300), spot(TvPanelPlace.Beside, IntRect(1600, 300, 1808, 612)))

    @Test fun neverBelowTheScreen() = assertEquals(IntOffset(424, 732), spot(TvPanelPlace.Beside, IntRect(200, 900, 408, 1080)))

    @Test fun theSideAndTheMiddle() {
        assertEquals(IntOffset(1220, 390), spot(TvPanelPlace.Side, IntRect.Zero))
        assertEquals(IntOffset(650, 390), spot(TvPanelPlace.Center, IntRect.Zero))
    }

    @Test fun theDevicesAreOneEntryAtTheirPlace() {
        val rows = listOf("abspielen", PLAY_ON_PREFIX + "1", PLAY_ON_PREFIX + "2", "gemeinsam").map { Triple(it, it, Glyph.Tv) }
        assertEquals(listOf("abspielen", PLAY_ON_GROUP, "gemeinsam"), foldPlayOn(rows) { "x" }.map { it.first })
        assertEquals(listOf("abspielen"), foldPlayOn(rows.take(1)) { "x" }.map { it.first })
    }

    @Test fun moreFollowsTheAppleRank() {
        val came = listOf(PLAY_ON_GROUP, TV_MORE_FROM_START, TV_MORE_NEXT, TV_MORE_TOGETHER, TV_MORE_SHUFFLE, TV_MORE_METADATA, TV_MORE_RESET,
                          TV_MORE_WATCHED, TV_MORE_DESCRIPTION, TV_MORE_TRAILER)
        assertEquals(listOf(TV_MORE_TRAILER, TV_MORE_DESCRIPTION, TV_MORE_FROM_START, TV_MORE_NEXT, TV_MORE_RESET, TV_MORE_WATCHED, TV_MORE_SHUFFLE,
                            TV_MORE_TOGETHER, PLAY_ON_GROUP, TV_MORE_METADATA), tvMoreRanked(came) { it })
    }
}
