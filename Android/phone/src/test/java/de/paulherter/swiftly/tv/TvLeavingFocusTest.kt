package de.paulherter.swiftly.tv

import android.app.Application
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * F-550: opening a title locks the page. Locked tile by tile, the focus ran over the tiles still open, and the page took the last stop
 * for the tile the user had left. [TvFocusLock] shuts all of them at once. Rows of real focus surfaces and the real lock.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvLeavingFocusTest {
    @get:Rule val rule = createAndroidComposeRule<androidx.activity.ComponentActivity>()
    private var locked by mutableStateOf(false)
    private var rowsThere by mutableStateOf(true)
    private var last: String? = null
    /** Every tile the focus came to, in order. */
    private val stops = ArrayList<String>()
    private val tiles = HashMap<String, FocusRequester>()

    @Before fun noTouch() { InstrumentationRegistry.getInstrumentation().setInTouchMode(false) }

    private fun show() {
        rule.setContent { TvFocusLock(locked) { Rows() } }
        rule.waitForIdle()
    }

    @androidx.compose.runtime.Composable
    private fun Rows() {
        Column { for (row in 0..2) LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items((0..11).toList()) { n ->
                val mark = "$row|$n"
                FocusArea(Modifier.testTag(mark).focusRequester(tiles.getOrPut(mark) { FocusRequester() }),
                          focusChanged = { if (it) { stops += mark; last = mark } }, perform = {}) { Box(Modifier.size(104.dp, 150.dp)) }
            }
        } }
    }

    private fun leaveFrom(mark: String) {
        show()
        rule.runOnIdle { tiles.getValue(mark).requestFocus() }
        rule.onNodeWithTag(mark).assertIsFocused()
        assertEquals(mark, last)
        val before = stops.size
        rule.runOnIdle { locked = true }
        rule.waitForIdle()
        assertEquals("the focus ran over other tiles", emptyList<String>(), stops.drop(before))
        assertEquals(mark, last)
        rule.onAllNodes(isFocused()).assertCountEquals(0)
    }

    @Test fun theFirstTileStaysTheLastOne() = leaveFrom("0|0")

    @Test fun aTileInTheMiddleOfTheFirstRowStaysTheLastOne() = leaveFrom("0|3")

    @Test fun aTileInADeeperRowStaysTheLastOne() = leaveFrom("2|2")

    /**
     * A window stands over the page before its first picture ("What's new" at the start): no tile has had the focus. The rows arrive
     * late, under the lock, and none may count as the last one; after the window the tile that is asked for has it.
     */
    @Test fun underAWindowOpenFromTheStartNoTileCounts() {
        locked = true
        rowsThere = false
        val button = FocusRequester()
        rule.setContent {
            Box {
                TvFocusLock(locked) { if (rowsThere) Rows() }
                if (locked) TvButton("window", modifier = Modifier.testTag("window").focusRequester(button)) {}
            }
        }
        rule.runOnIdle { button.requestFocus() }
        rule.onNodeWithTag("window").assertIsFocused()
        rule.runOnIdle { rowsThere = true }
        rule.waitForIdle()
        // As Start does when its rows are there; the lock refuses it.
        rule.runOnIdle { runCatching { tiles.getValue("0|0").requestFocus() } }
        rule.waitForIdle()
        rule.onNodeWithTag("window").assertIsFocused()
        assertEquals("the focus came to a tile under the window", emptyList<String>(), stops)
        assertEquals(null, last)
        rule.runOnIdle { locked = false }
        rule.waitForIdle()
        rule.runOnIdle { tiles.getValue("0|0").requestFocus() }
        rule.waitForIdle()
        rule.onNodeWithTag("0|0").assertIsFocused()
        assertEquals("0|0", last)
    }

    /** Back under the user's hand, the page counts the tiles again. */
    @Test fun afterTheLockTheNextTileCounts() {
        leaveFrom("1|1")
        rule.runOnIdle { locked = false }
        rule.waitForIdle()
        rule.runOnIdle { tiles.getValue("1|2").requestFocus() }
        rule.waitForIdle()
        assertEquals("1|2", last)
    }
}
