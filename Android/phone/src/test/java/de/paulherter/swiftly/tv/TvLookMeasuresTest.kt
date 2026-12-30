package de.paulherter.swiftly.tv

import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyTvLook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The pages' measures against the Apple TV's points (half of them in dp). */
class TvLookMeasuresTest {
    @Test fun whoIsWatchingStandsWhereTheAppleTvHasIt() {
        assertEquals(150.dp, TvTheme.pickerTop)
        assertEquals(209.dp, TvTheme.pickerTop + TvTheme.pickerPictures)
        assertEquals(111.dp, SwiftlyTvLook.dp(SwiftlyTvLook.person))
    }

    @Test fun aRowInsideABoxKeepsTheBoxsRoundness() {
        assertEquals(SwiftlyTvLook.group, SwiftlyTvLook.row + SwiftlyTvLook.groupEdge, 0f)
        assertEquals(SwiftlyTvLook.card, SwiftlyTvLook.menuRow + SwiftlyTvLook.menuInset, 0f)
    }

    @Test fun smallerThingsAreLessRound() {
        assertTrue(listOf(SwiftlyTvLook.fact, SwiftlyTvLook.button, SwiftlyTvLook.play, SwiftlyTvLook.poster, SwiftlyTvLook.tile, SwiftlyTvLook.card).zipWithNext().all { (a, b) -> a < b })
        assertEquals(9.dp, TvTheme.cornerFact)
    }
}
