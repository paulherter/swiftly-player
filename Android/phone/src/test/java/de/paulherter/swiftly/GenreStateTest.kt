package de.paulherter.swiftly

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The genre page showed one answer and never more (iOS `GenreView.loadMore` pages through the whole genre). */
class GenreStateTest {
    /** A server with [size] titles in the genre; [twice]: this entry repeats the one before it (one work in two libraries). */
    private class Server(val size: Int, val twice: Int = -1) {
        val asked = ArrayList<Pair<Long, Long>>(); var down = false
        fun page(since: Long, count: Long): String {
            asked += since to count
            if (down) throw IllegalStateException("down")
            val ids = (since until minOf(since + count, size.toLong())).filter { it != twice.toLong() }
            return ids.joinToString(",", """{"titel":[""", """],"gesamt":$size}""") { """{"id":"t$it","row_key":"t$it","titel":"T$it","typ":"Movie","markenzahl":0}""" }
        }
    }

    @Test fun everyTitleOfALargeGenreArrives() = runBlocking {
        val server = Server(250); val state = GenreState(server::page)
        state.load()
        assertEquals(60, state.items.size); assertEquals(250, state.total)
        repeat(10) { state.loadMore() }
        assertEquals((0 until 250).map { "t$it" }, state.items.map { it.id })
        assertEquals(listOf(0L to 60L, 60L to 60L, 120L to 60L, 180L to 60L, 240L to 60L), server.asked)
    }

    /** The next page starts at the server's count, not at the number of tiles, or the last title of a page came twice. */
    @Test fun aWorkInTwoLibrariesDoesNotShiftThePages() = runBlocking {
        val server = Server(100, twice = 10); val state = GenreState(server::page)
        state.load(); state.loadMore(); state.loadMore()
        assertEquals(99, state.items.size); assertEquals(listOf(0L to 60L, 60L to 60L), server.asked)
    }

    /** A server whose entries in [hidden] are counted but not shown (series without episodes, F-598). */
    private fun hiding(size: Int, hidden: LongRange, asked: MutableList<Pair<Long, Long>>) = GenreState { since, count ->
        asked += since to count
        (since until minOf(since + count, size.toLong())).filter { it !in hidden }
            .joinToString(",", """{"titel":[""", """],"gesamt":$size}""") { """{"id":"t$it","row_key":"t$it","titel":"T$it","typ":"Series","markenzahl":0}""" }
    }

    @Test fun aHiddenFirstPageBringsTheNextOneAlong() = runBlocking {
        val asked = ArrayList<Pair<Long, Long>>(); val state = hiding(200, 0L..59L, asked)
        state.load()
        assertEquals(60, state.items.size); assertTrue(state.stillMorePresent)
        assertEquals(listOf(0L to 60L, 60L to 60L), asked)
    }

    @Test fun aHiddenPageInTheMiddleIsPassedOver() = runBlocking {
        val asked = ArrayList<Pair<Long, Long>>(); val state = hiding(200, 60L..119L, asked)
        state.load(); state.loadMore()
        assertEquals(120, state.items.size)
    }

    @Test fun aGenreOfHiddenTitlesOnlyEnds() = runBlocking {
        val asked = ArrayList<Pair<Long, Long>>(); val state = hiding(200, 0L..199L, asked)
        state.load()
        assertTrue(state.items.isEmpty()); assertFalse(state.stillMorePresent); assertFalse(state.loads)
        assertEquals(listOf(0L to 60L, 60L to 60L, 120L to 60L, 180L to 300L), asked)
    }

    @Test fun tryingAgainLoadsAfterAFailure() = runBlocking {
        val server = Server(5).apply { down = true }; val state = GenreState(server::page)
        state.load(); assertTrue(state.disrupted); assertFalse(state.loads)
        server.down = false; state.load()
        assertFalse(state.disrupted); assertEquals(5, state.items.size)
    }

    /** While the retry runs the page says "loading"; the old failure and the placeholder tiles stood on top of each other. */
    @Test fun tryingAgainShowsLoadingNotTheOldFailure() = runBlocking {
        val answer = CompletableDeferred<String>(); var asked = 0
        val state = GenreState { _, _ -> if (asked++ == 0) throw IllegalStateException("down") else answer.await() }
        state.load(); assertTrue(state.disrupted)
        val retry = launch(start = CoroutineStart.UNDISPATCHED) { state.load() }
        assertTrue(state.loads); assertFalse(state.disrupted)
        answer.complete("""{"titel":[],"gesamt":0}"""); retry.join()
        assertFalse(state.loads); assertFalse(state.disrupted)
    }

    /** The quiet reload after a watched mark keeps what was already paged in, and a failing one keeps the list. */
    @Test fun theQuietReloadKeepsThePagesAlreadyThere() = runBlocking {
        val server = Server(250); val state = GenreState(server::page)
        state.load(); state.loadMore(); state.load()
        assertEquals(120, state.items.size); assertEquals(0L to 120L, server.asked.last())
        server.down = true; state.load()
        assertFalse(state.disrupted); assertEquals(120, state.items.size)
    }

    /** Beyond three hundred titles the quiet reload cut the list back to three hundred. */
    @Test fun theQuietReloadKeepsALongList() = runBlocking {
        val server = Server(900); val state = GenreState(server::page)
        state.load(); repeat(10) { state.loadMore() }
        assertEquals(660, state.items.size)
        server.asked.clear(); state.load()
        assertEquals((0 until 660).map { "t$it" }, state.items.map { it.id })
        assertEquals(listOf(0L to 300L, 300L to 300L, 600L to 60L), server.asked)
    }

    /** A list that became shorter on the server ends there; nothing is asked beyond its end. */
    @Test fun readingUpToStopsAtTheEnd() = runBlocking {
        val server = Server(320); val state = GenreState(server::page)
        repeat(6) { if (it == 0) state.load() else state.loadMore() }
        assertEquals(320, state.items.size)
        server.asked.clear(); state.load()
        assertEquals(320, state.items.size); assertEquals(listOf(0L to 300L, 300L to 60L), server.asked)
    }
}
