package de.paulherter.swiftly

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** F-628: a title the server does not hand out left the player on its loader for good. */
class TitleOpeningTest {
    private val opening = TitleOpening()
    private var failures = 0
    private fun open(what: suspend () -> Unit) = runBlocking { opening.run({ failures++ }, what) }

    @Test fun aRefusedTitleReportsTheFailureAndCanBeOpenedAgain() {
        assertFalse(open { throw java.io.IOException("404") })
        assertEquals("no failure page", 1, failures)
        assertTrue("retry does not open again", opening.again())
        assertEquals(1, opening.tries)
        assertTrue(open {})
        assertEquals(1, failures)
    }

    @Test fun oneRetryIsOneOpen() {
        open { throw java.io.IOException("404") }
        assertTrue(opening.again())
        assertFalse(opening.again())
        assertEquals(1, opening.tries)
    }

    @Test fun aSlowAnswerIsNoFailureAndNeedsNoNewOpen() {
        assertTrue(open { delay(300) })
        assertEquals(0, failures)
        assertFalse(opening.again())
        assertEquals(0, opening.tries)
    }

    @Test fun leavingThePlayerIsNoFailure() {
        val left = runCatching { open { throw CancellationException("left") } }.exceptionOrNull()
        assertTrue(left is CancellationException)
        assertEquals(0, failures)
        assertFalse(opening.again())
    }
}
