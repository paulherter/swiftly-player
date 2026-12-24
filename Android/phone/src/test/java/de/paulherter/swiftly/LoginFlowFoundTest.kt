package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Test

/** "Server gefunden" waits in the core for the user list, which this host always sends, over a server that answers from here. */
class LoginFlowFoundTest {
    private val scope = CoroutineScope(Dispatchers.Unconfined)

    private fun flow(users: suspend () -> String): LoginFlowRun {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        return LoginFlowRun(app, LoginFlowEntry.AddAccount("http://192.0.2.10:8096", CoreKind.JELLYFIN), scope, {}).apply {
            connect = { """{"name":"Server A","version":"10.11.0"}""" }
            publicUsers = users
            begin()
        }
    }

    @Test fun aLateUserListStillLeadsToThePeople() {
        val answer = CompletableDeferred<String>()
        val run = flow { answer.await() }
        assertEquals(LoginFlowStep.FOUND, run.state.step)
        run.send(LoginFlowIntent.FoundShown)
        assertEquals("the page waits while the list is on its way", LoginFlowStep.FOUND, run.state.step)
        answer.complete("""[{"kennung":"1","name":"Anna"},{"kennung":"2","name":"Ben"}]""")
        assertEquals(LoginFlowStep.WHO, run.state.step)
        assertEquals(listOf("Anna", "Ben"), run.state.publicUsers.map { it.name })
    }

    @Test fun aFailedUserListAsksForTheName() {
        val answer = CompletableDeferred<String>()
        val run = flow { answer.await() }
        run.send(LoginFlowIntent.FoundShown)
        answer.completeExceptionally(java.io.IOException("no answer"))
        assertEquals(LoginFlowStep.PASSWORD, run.state.step)
    }
}
