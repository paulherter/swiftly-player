package de.paulherter.swiftly.tv

import de.paulherter.swiftly.Episode
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The TV's series page said "Keine Folgen in dieser Staffel" when the server did not answer; tvOS shows the failure with "Erneut versuchen". */
class SeasonEpisodesTest {
    private val one = listOf(Episode("e1", "Folge 1", null, null, null, false))
    private val two = listOf(Episode("e2", "Folge 2", null, null, null, false))
    private fun down(): Nothing = throw IllegalStateException("down")

    @Test fun aSeasonThatDoesNotLoadIsAFailureNotAnEmptySeason() = runBlocking {
        val e = SeasonEpisodes(emptyList())
        e.load({ true }) { down() }
        assertTrue(e.disrupted); assertFalse(e.loads); assertTrue(e.list.isEmpty())
    }

    @Test fun anEmptyAnswerIsAnEmptySeason() = runBlocking {
        val e = SeasonEpisodes(emptyList())
        e.load({ true }) { emptyList() }
        assertFalse(e.disrupted); assertFalse(e.loads)
    }

    @Test fun tryingAgainLoadsAndThenShowsTheEpisodes() = runBlocking {
        val answer = CompletableDeferred<List<Episode>>()
        val e = SeasonEpisodes(emptyList())
        e.load({ true }) { down() }
        val retry = launch(start = CoroutineStart.UNDISPATCHED) { e.load({ true }) { answer.await() } }
        assertTrue(e.loads); assertFalse(e.disrupted)
        answer.complete(one); retry.join()
        assertEquals(one, e.list); assertFalse(e.loads); assertFalse(e.disrupted)
    }

    @Test fun aFailingQuietReloadKeepsTheEpisodes() = runBlocking {
        val e = SeasonEpisodes(one)
        e.load({ true }) { down() }
        assertEquals(one, e.list); assertFalse(e.disrupted); assertFalse(e.loads)
    }

    /** F-433: the page asks again by the cause, also under episodes from memory; an answer without a season ends it. */
    @Test fun theCauseStandsUntilTheServerAnswers() = runBlocking {
        val e = SeasonEpisodes(one)
        e.load({ true }) { throw IllegalStateException("server: down") }
        assertEquals("server", e.cause); assertFalse(e.disrupted)
        e.load({ true }) { one }
        assertEquals(null, e.cause)
        e.show(emptyList())
        e.failed(IllegalStateException("offline: down"))
        assertTrue(e.disrupted)
        e.none()
        assertEquals(null, e.cause); assertFalse(e.disrupted)
    }

    /** The old strip stayed under the new season's name, also when that season never came. */
    @Test fun anotherSeasonNeverShowsThePreviousOnesEpisodes() = runBlocking {
        val e = SeasonEpisodes(one)
        e.show(emptyList())
        assertTrue(e.list.isEmpty()); assertTrue(e.loads)
        e.load({ true }) { down() }
        assertTrue(e.disrupted)
    }

    @Test fun aLateAnswerForASeasonNoLongerChosenChangesNothing() = runBlocking {
        val e = SeasonEpisodes(emptyList())
        e.show(two)
        e.load({ false }) { one }
        assertEquals(two, e.list)
        e.show(emptyList())
        e.load({ false }) { down() }
        assertFalse(e.disrupted); assertTrue(e.loads)
    }
}
