package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** F-442: after a switch took a list over in place, its end showed placeholders for good, because nothing had scrolled. */
class ListEndTest {
    private val end = ListEnd()
    private fun ids(count: Int, of: String = "a") = List(count) { "$of$it" }
    private fun asks(ids: List<String>, last: Int, more: Boolean = true, reloading: Boolean = false, fetching: Boolean = false) =
        end.asks(ids, last, 9, more, reloading, fetching)

    @Test fun scrollingIntoTheLastRowsAsks() {
        assertFalse(asks(ids(60), 50))
        assertTrue(asks(ids(60), 51))
        assertFalse(asks(ids(60), 51, fetching = true))
        assertFalse(asks(ids(120), 51))
    }

    @Test fun anotherListOfTheSameLengthAsksWithoutScrolling() {
        assertTrue(asks(ids(60), 59))
        assertTrue(asks(ids(60, "b"), 59))
    }

    @Test fun aReloadWithTheSameTitlesAsksOnceMore() {
        assertTrue(asks(ids(60), 59))
        assertFalse(asks(ids(60), 59, reloading = true))
        assertTrue(asks(ids(60), 59))
        assertFalse(asks(ids(60), 59))
    }

    /** The request may be dropped while the list is being read again, so the end of the reload asks once more. */
    @Test fun reachingTheEndDuringAReloadAsksAgainWhenItIsDone() {
        assertFalse(asks(ids(60), 20, reloading = true))
        assertTrue(asks(ids(60), 59, reloading = true))
        assertFalse(asks(ids(60), 59, reloading = true))
        assertTrue(asks(ids(60), 59))
        assertFalse(asks(ids(60), 59))
    }

    @Test fun askingThatBringsNothingEndsIt() {
        assertTrue(asks(ids(60), 55))
        assertFalse(asks(ids(60), 55, fetching = true))
        assertFalse(asks(ids(60), 55))
        assertTrue("scrolling asks again", asks(ids(60), 59))
    }

    /** Three placeholders below the titles (60 to 62), then one retry row (60): a failed page must not ask by itself again and again. */
    @Test fun placeholdersAndTheRetryRowTakingTurnsDoNotAsk() {
        assertTrue(asks(ids(60), 62))
        assertFalse(asks(ids(60), 62, fetching = true))
        assertFalse(asks(ids(60), 62))
        assertFalse(asks(ids(60), 60))
        assertFalse(asks(ids(60), 62))
    }

    @Test fun aListThatGotShorterUnderTheEndAsks() {
        assertFalse(asks(ids(120), 100))
        assertTrue(asks(ids(60), 100))
    }

    @Test fun aCompleteOrEmptyListNeverAsks() {
        assertFalse(asks(ids(60), 59, more = false))
        assertFalse(asks(emptyList(), -1))
    }

    @Test fun everyPagedGridAsksThisWay() {
        val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly").map(::File).first { it.isDirectory }
        val calls = folder.walk().filter { it.extension == "kt" && it.name != "ListEnd.kt" && "AsksAtTheEnd(" in it.readText() }.map { it.name }.toSortedSet()
        assertEquals(sortedSetOf("CollectionPage.kt", "GenrePage.kt", "LibraryPage.kt", "TvPages.kt", "WatchlistPage.kt"), calls)
        // Every TV grid that fetches more hands its list over.
        val tv = folder.walk().filter { it.extension == "kt" }.flatMap { it.readLines() }.filter { "TvGrid(" in it && ".loadMore(" in it }.toList()
        assertEquals(4, tv.size)
        assertTrue(tv.all { "paged = state" in it })
    }
}
