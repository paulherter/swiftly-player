package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** With 200 channels the guide only has programmes for row 160 when the page tells the core that row 160 is on screen. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReportVisibleRowsTest {
    @get:Rule val rule = createComposeRule()
    private val order = (0 until 200).map { "c$it" }
    private fun LiveViewport.holds(row: Int) = row in first until first + count

    @Test fun scrollingTellsTheRowsFarDown() {
        val told = mutableListOf<LiveViewport>(); val list = LazyListState()
        rule.setContent { Guide(list, "all", told) }
        rule.waitForIdle()
        assertTrue(told.last().holds(0) && !told.last().holds(160))
        rule.runOnIdle { list.requestScrollToItem(158) }
        rule.waitForIdle()
        assertTrue("told: ${told.last()}", told.last().holds(160))
    }

    /** Each report makes the page read all rows anew: one per scrolled row would make a long list stutter. */
    @Test fun scrollingRowByRowTellsOnlyNowAndThen() {
        val told = mutableListOf<LiveViewport>(); val list = LazyListState()
        rule.setContent { Guide(list, "all", told) }
        for (row in 1..60) {
            rule.runOnIdle { list.requestScrollToItem(row) }
            rule.waitForIdle()
            assertTrue("row $row, told: ${told.last()}", told.last().holds(row) && told.last().holds(row + 6))
        }
        assertTrue("told ${told.size} times", told.size <= 5)
    }

    /** A new group starts at the top in the core, so the rows are told again even if the page still stands where it stood. */
    @Test fun aNewGroupTellsTheRowsAgain() {
        val told = mutableListOf<LiveViewport>(); val list = LazyListState(); var group by mutableStateOf("all")
        rule.setContent { Guide(list, group, told) }
        rule.runOnIdle { list.requestScrollToItem(158) }
        rule.waitForIdle()
        val before = told.size
        rule.runOnIdle { group = "sport" }
        rule.waitForIdle()
        assertEquals(before + 1, told.size)
        assertTrue(told.last().holds(160))
    }

    /** F-376: "Alle Sender" after "Nachrichten" began at 103, the first news channel; 101 and 102 stood above the screen. */
    @Test fun anotherGroupBeginsAtItsFirstChannel() {
        val list = LazyListState(); var group by mutableStateOf("news"); var rows by mutableStateOf(listOf("c3", "c7"))
        rule.setContent { Groups(list, group, rows) }
        rule.runOnIdle { group = "all"; rows = order }
        rule.runOnIdle { assertEquals("c0", list.layoutInfo.visibleItemsInfo.first().key) }
        rule.runOnIdle { list.requestScrollToItem(120, 7) }
        rule.runOnIdle { group = "sport"; rows = order.drop(100) }
        rule.runOnIdle { assertEquals("c100" to 0, list.layoutInfo.visibleItemsInfo.first().key to list.firstVisibleItemScrollOffset) }
    }

    /** The first answer and new rows of the same group (a favourite, a refresh) leave the page where it stands. */
    @Test fun theSameGroupKeepsItsPlace() {
        val list = LazyListState(50); var group by mutableStateOf(""); var rows by mutableStateOf(order)
        rule.setContent { Groups(list, group, rows) }
        rule.runOnIdle { group = "all" }
        rule.runOnIdle { assertEquals(50, list.firstVisibleItemIndex); rows = order.drop(1) }
        rule.runOnIdle { assertEquals("c50", list.layoutInfo.visibleItemsInfo.first().key) }
    }

    @androidx.compose.runtime.Composable
    private fun Groups(list: LazyListState, group: String, rows: List<String>) {
        TopWithEveryGroup(list, group)
        LazyColumn(Modifier.height(400.dp), state = list) { items(rows.size, key = { rows[it] }) { Box(Modifier.height(56.dp)) } }
    }

    @androidx.compose.runtime.Composable
    private fun Guide(list: LazyListState, group: String, told: MutableList<LiveViewport>) {
        ReportVisibleRows(list, group, { order }) { told += it }
        LazyColumn(Modifier.height(400.dp), state = list) { items(200, key = { order[it] }) { Box(Modifier.height(56.dp)) } }
    }
}
