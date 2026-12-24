package de.paulherter.swiftly

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The playlist page's load states, on the phone and on the TV. */
class PlaylistStateTest {
    private val page = """{"titel":[{"id":"t1","row_key":"t1","titel":"T1","typ":"Movie","markenzahl":0}]}"""

    /**
     * "Erneut versuchen" never said "loading" again: the page stood still on the old failure, and on the TV the focus sat on a button
     * that vanished with the answer, because the first focus is only set when a load ends.
     */
    @Test fun tryingAgainShowsLoadingNotTheOldFailure() = runBlocking {
        val answer = CompletableDeferred<String>()
        val state = PlaylistState("p1", "movies")
        state.load { throw IllegalStateException("down") }
        assertTrue(state.disrupted); assertFalse(state.loads)
        val retry = launch(start = CoroutineStart.UNDISPATCHED) { state.load { answer.await() } }
        assertTrue(state.loads); assertFalse(state.disrupted)
        answer.complete(page); retry.join()
        assertFalse(state.loads); assertFalse(state.disrupted); assertEquals(1, state.items.size)
    }

    @Test fun aFailingQuietReloadKeepsTheList() = runBlocking {
        val state = PlaylistState("p1", "movies")
        state.load { page }
        state.load { throw IllegalStateException("down") }
        assertFalse(state.disrupted); assertFalse(state.loads); assertEquals(1, state.items.size)
    }
}
