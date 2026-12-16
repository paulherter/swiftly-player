package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * Prüfer runde8 cell 1: on a cold start with cached rows, the Seerr arrival card answers later and lands above „Weiterschauen“.
 * The LazyColumn kept „Weiterschauen“ as its first row, so Start opened scrolled down by the card's height. iOS stays at the top.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StartStaysAtTopTest {
    @get:Rule val rule = createComposeRule()

    private fun page(rows: MutableList<String>, keepTop: Boolean): () -> LazyListState {
        lateinit var list: LazyListState
        rule.setContent {
            list = rememberLazyListState()
            if (keepTop) KeepTopWhenHeadChanges(list, rows.firstOrNull())
            Box(Modifier.size(400.dp, 800.dp)) {
                LazyColumn(state = list) { items(rows, key = { it }) { Box(Modifier.fillMaxWidth().height(200.dp)) } }
            }
        }
        return { list }
    }

    @Test fun aRowArrivingAboveKeepsThePageAtTheTop() {
        val rows = mutableStateListOf("weiterschauen", "naechste", "mediathek")
        val list = page(rows, keepTop = true)
        rule.waitForIdle()
        rows.add(0, "seerr-Arrival")
        rule.waitForIdle()
        assertEquals(0, list().firstVisibleItemIndex)
        assertEquals(0, list().firstVisibleItemScrollOffset)
    }

    @Test fun withoutTheGuardTheListAnchorsOnTheOldFirstRow() {
        // The bug as it was: proves the test sees the anchoring at all.
        val rows = mutableStateListOf("weiterschauen", "naechste", "mediathek")
        val list = page(rows, keepTop = false)
        rule.waitForIdle()
        rows.add(0, "seerr-Arrival")
        rule.waitForIdle()
        assertEquals(1, list().firstVisibleItemIndex)
    }

    @Test fun aScrolledPageIsLeftWhereItIs() {
        val rows = mutableStateListOf("weiterschauen", "naechste", "mediathek", "filme", "serien")
        val list = page(rows, keepTop = true)
        rule.waitForIdle()
        rule.runOnIdle { runBlocking { list().scrollToItem(2) } }
        rule.waitForIdle()
        rows.add(0, "seerr-Arrival")
        rule.waitForIdle()
        assertEquals(3, list().firstVisibleItemIndex)
    }
}
