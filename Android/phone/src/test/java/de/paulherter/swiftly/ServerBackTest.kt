package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-341: a page whose server is silent asks again by itself at the core's pace, and stops with the answer. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ServerBackTest {
    @get:Rule val rule = createComposeRule()
    private var asked = 0

    private fun pass(seconds: Double): Int {
        // The page's effects wait by the rule's clock; the looper's clock never reaches them.
        rule.mainClock.advanceTimeBy((seconds * 1000).toLong())
        rule.waitForIdle()
        return asked
    }

    @Test fun itAsksAfterThreeSixTwelveAndThenEveryThirtySeconds() {
        var waits by mutableStateOf(true)
        rule.setContent { AsksWhileSilent(waits) { asked++ } }
        rule.waitForIdle()
        assertEquals("not at once", 0, pass(2.5))
        assertEquals(1, pass(1.0))
        assertEquals(1, pass(5.0))
        assertEquals(2, pass(1.5))
        assertEquals(3, pass(12.0))
        assertEquals(4, pass(24.0))
        assertEquals(5, pass(30.0))
        assertEquals(6, pass(30.0))
        waits = false
        rule.waitForIdle()
        assertEquals("the answer ends it", 6, pass(120.0))
        waits = true
        rule.waitForIdle()
        assertEquals("it starts over", 7, pass(3.5))
    }

    @Test fun anAccountSwitchHoldsIt() {
        var switching = true
        rule.setContent { AsksWhileSilent(true, { switching }) { asked++ } }
        rule.waitForIdle()
        assertEquals(0, pass(10.0))
        switching = false
        assertEquals(1, pass(3.0))
    }

    /** F-355: titles are there, the server goes away, the next page does not come: it is asked for at the same pace until it does. */
    @Test fun theNextPageIsAskedForAtTheSamePace() {
        var silent by mutableStateOf(nextPageSilent(before = false, loading = false, failed = true))
        rule.setContent { AsksWhileSilent(silent) { asked++; silent = nextPageSilent(silent, loading = true, failed = false) } }
        rule.waitForIdle()
        assertEquals(1, pass(3.5))
        // That try failed too: 6 s to the next one, not 3 again.
        silent = nextPageSilent(silent, loading = false, failed = true)
        assertEquals(1, pass(4.5))
        assertEquals(2, pass(2.0))
        silent = nextPageSilent(silent, loading = false, failed = false)
        // The page takes the answer in first, as in the tests above; a jump of the clock right after the write would still run the old effect.
        rule.waitForIdle()
        assertEquals("the page came", 2, pass(60.0))
    }

    @Test fun aRefusalIsNotAskedAgain() {
        assertEquals(listOf(true, true, false, false, false, false),
                     listOf("offline", "server", "abgelehnt", "verwehrt", "unlesbar", null).map(::homeSilent))
    }
}
