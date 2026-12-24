package de.paulherter.swiftly

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

/** A person's titles past the first answer, on the phone and on the TV: the page used to end after sixty. */
class PersonLaterTest {
    private fun tile(id: String, title: String = id) = GridTile(id, title, "Movie", null, null, null, null, 0)
    private fun tiles(range: IntRange) = range.map { tile("t$it") }

    @Test fun theRowGoesOnAfterSixtyTitles() = runBlocking {
        var known = 60
        val later = PersonLater { known = minOf(known + 60, 130); tiles(1..known) }
        val first = tiles(1..60)
        assertEquals(60, later.row(first).size)
        later.next(); assertEquals(120, later.row(first).size)
        later.next(); assertEquals(tiles(1..130), later.row(first))
        later.next(); assertEquals(130, later.row(first).size)
    }

    /** Fifty-nine titles are a full first page when one film stands in two libraries. */
    @Test fun aShortFirstPageGoesOnToo() = runBlocking {
        val later = PersonLater { tiles(1..119) }
        later.next()
        assertEquals(119, later.row(tiles(1..59)).size)
    }

    @Test fun thePagesOwnTilesStayAndNoneStandsTwice() = runBlocking {
        val later = PersonLater { listOf(tile("a", "old"), tile("b"), tile("c")) }
        later.next()
        assertEquals(listOf("new", "b", "c"), later.row(listOf(tile("a", "new"), tile("b"))).map { it.title })
    }

    @Test fun oneQuestionAtATime() = runBlocking {
        val answer = CompletableDeferred<List<GridTile>?>()
        var asked = 0
        val later = PersonLater { asked++; answer.await() }
        val running = launch(start = CoroutineStart.UNDISPATCHED) { later.next() }
        later.next()
        assertEquals(1, asked)
        answer.complete(tiles(1..61)); running.join()
        assertEquals(61, later.row(tiles(1..60)).size)
    }

    /** A title from the second page was watched: the page loads again and the later titles bring their new marks. */
    @Test fun aReloadReadsTheLaterTitlesAgain() = runBlocking {
        var reloads = 0
        val later = PersonLater(reload = { reloads++; tiles(1..60) + tile("t61", "watched") }) { tiles(1..61) }
        later.again()
        assertEquals("nothing later is there yet", 0, reloads)
        later.next()
        later.again()
        assertEquals("watched", later.row(tiles(1..60)).last().title)
    }

    @Test fun aFailedReloadKeepsTheRow() = runBlocking {
        val later = PersonLater(reload = { throw IllegalStateException("down") }) { tiles(1..61) }
        later.next(); later.again()
        assertEquals(61, later.row(tiles(1..60)).size)
    }

    @Test fun aFailureKeepsTheRowAndIsAskedAgain() = runBlocking {
        var asked = 0
        val later = PersonLater { if (++asked == 1) throw IllegalStateException("down") else tiles(1..61) }
        later.next(); assertEquals(60, later.row(tiles(1..60)).size)
        later.next(); assertEquals(61, later.row(tiles(1..60)).size)
    }
}
