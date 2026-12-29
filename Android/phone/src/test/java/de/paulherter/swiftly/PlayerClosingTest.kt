package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerClosingTest {
    @Test fun aTitleThatPlaysReportsWhereItIs() {
        assertEquals(5_900.0, closingPoint(5_900.0, 6_000.0, broken = false, seen = 5_899.0), 0.0)
    }

    @Test fun aJumpNearTheEndWithoutAPictureReportsWhereItLastPlayed() {
        assertEquals(1_200.0, closingPoint(5_900.0, 6_000.0, broken = true, seen = 1_200.0), 0.0)
    }

    @Test fun aBreakBeforeTheEndKeepsItsPlace() {
        assertEquals(3_000.0, closingPoint(3_000.0, 6_000.0, broken = true, seen = 1_200.0), 0.0)
        assertEquals(3_000.0, closingPoint(3_000.0, 0.0, broken = true, seen = 1_200.0), 0.0)
    }

    @Test fun theTimeLimitDoesNotUncoverAFailedStart() {
        assertFalse(veilLifts(answered = true, owed = false, failed = true, plays = false))
        // Tried again: the old answer alone is no picture either.
        assertFalse(veilLifts(answered = false, owed = true, failed = false, plays = false))
        assertFalse(veilLifts(answered = true, owed = true, failed = false, plays = false))
        assertTrue(veilLifts(answered = false, owed = true, failed = false, plays = true))
    }

    @Test fun aPictureUncoversAsBefore() {
        assertTrue(veilLifts(answered = true, owed = false, failed = false, plays = false))
        assertTrue(veilLifts(answered = true, owed = false, failed = true, plays = true))
        assertFalse(veilLifts(answered = false, owed = false, failed = true, plays = true))
    }
}
