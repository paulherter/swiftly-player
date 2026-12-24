package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** A Jellyfin server that answers on the local network stands as a card on the first page of the sign-in, over a network that answers from here. */
class LoginFlowNetworkSearchTest {
    private val first = """{"id":"a","name":"Server A","adresse":"http://192.0.2.10:8096","kurz":"192.0.2.10:8096"}"""
    private val second = """{"id":"b","name":"Server B","adresse":"http://192.0.2.11:8096","kurz":"192.0.2.11:8096"}"""
    private val scope = CoroutineScope(Dispatchers.Unconfined)
    private val asked = mutableListOf<String>()

    /** Each round answers with the next of [rounds]; after the last one the search waits. */
    private fun flow(vararg rounds: suspend () -> String): LoginFlowRun {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        val left = ArrayDeque(rounds.toList())
        return LoginFlowRun(app, LoginFlowEntry.FirstRun, scope, {}).apply {
            searchPause = { 0 }
            searchRound = { known, _ -> asked += known; left.removeFirstOrNull()?.invoke() ?: awaitCancellation() }
        }
    }

    @Test fun aFoundServerStandsAsACard() {
        val run = flow({ "[$first]" })
        assertTrue(run.state.found.isEmpty())
        val search = scope.launch { run.searchNetwork() }
        assertEquals(LoginFlowStep.WELCOME, run.state.step)
        val card = run.state.found.single()
        assertEquals("Server A", card.name)
        assertEquals("http://192.0.2.10:8096", card.address)
        assertEquals(CoreKind.JELLYFIN, card.kind)
        search.cancel()
    }

    @Test fun laterRoundsAddServersAndAFailedOneEndsNothing() {
        val run = flow({ "[]" }, { throw java.io.IOException("no network") }, { "[$first]" }, { "[$first,$second]" }, { "[$first,$second]" })
        val search = scope.launch { run.searchNetwork() }
        assertEquals(listOf("Server A", "Server B"), run.state.found.map { it.name })
        assertEquals("every round goes on from what is known", listOf("[]", "[]", "[]", "[$first]", "[$first,$second]", "[$first,$second]"), asked)
        search.cancel()
    }

    @Test fun nothingArrivesAfterTheSearchIsOver() {
        val answer = CompletableDeferred<String>()
        val run = flow({ answer.await() })
        scope.launch { run.searchNetwork() }.cancel()
        answer.complete("[$first]")
        assertTrue(run.state.found.isEmpty())
    }

    @Test fun theCardsAreStillThereAfterGoingBack() {
        val run = flow({ "[$first]" })
        scope.launch { run.searchNetwork() }.cancel()
        run.send(LoginFlowIntent.PickKind(CoreKind.JELLYFIN))
        assertEquals(LoginFlowStep.ADDRESS, run.state.step)
        run.back {}
        assertEquals(listOf("Server A"), run.state.found.map { it.name })
    }
}
