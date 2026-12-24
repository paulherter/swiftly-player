package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyRowEndsRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The width rules of a setting row's two ends (Row.swift `SwiftlyRowEnds.shares` and the `ViewThatFits` around it). */
class RowEndsTest {
    @Test fun aValueStandsOnlyWhenBothEndsFit() {
        assertTrue(SwiftlyRowEndsRules.fits(200, 100, 300))
        assertFalse(SwiftlyRowEndsRules.fits(200, 101, 300))
    }

    @Test fun theEndKeepsAThirdWhenTheTitleIsLong() {
        assertEquals(200 to 100, SwiftlyRowEndsRules.shares(500, 400, 300))
        assertEquals(260 to 40, SwiftlyRowEndsRules.shares(500, 40, 300))
        assertEquals(100 to 200, SwiftlyRowEndsRules.shares(100, 400, 300))
    }
}
