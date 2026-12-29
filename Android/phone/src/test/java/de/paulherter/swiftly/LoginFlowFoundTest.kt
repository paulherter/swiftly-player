package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** "Server gefunden" waits in the core for the user list, which this host always sends, over a server that answers from here. */
class LoginFlowFoundTest {
    private val scope = CoroutineScope(Dispatchers.Unconfined)
    private var stored = 0

    private fun flow(answers: suspend (String) -> String = { """{"name":"Server A","version":"10.11.0"}""" },
                     entry: LoginFlowEntry = LoginFlowEntry.AddAccount("http://192.0.2.10:8096", CoreKind.JELLYFIN), users: suspend () -> String): LoginFlowRun {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        return LoginFlowRun(app, entry, scope, {}).apply {
            connect = answers
            publicUsers = users
            storeHeaders = { stored++ }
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

    private fun answer(from: String, to: String, ask: Boolean = false, own: Boolean = false) = """{"name":"Server A","version":"10.11.0","adresse":"${if (ask) from else to}",
        "moved":{"from":"$from","to":"$to","ask":$ask,"ownHeaders":$own}}"""

    private fun LoginFlowRun.withHeader() = apply {
        send(LoginFlowIntent.PickKind(CoreKind.JELLYFIN))
        send(LoginFlowIntent.EditAddress("http://192.0.2.10:8096"))
        syncHeaders(listOf(HeaderRow("X-Gate", "made-up")))
        send(LoginFlowIntent.Connect)
    }

    @Test fun aServerOnAnotherPortIsUsedThere() {
        val run = flow({ if ("8920" in it) error("asked twice") else answer(it, "https://192.0.2.10:8920", own = true) }) { "[]" }
        assertEquals(LoginFlowStep.FOUND, run.state.step)
        assertNull(run.state.moved)
        assertEquals("https://192.0.2.10:8920", run.server)
    }

    /** Nothing goes to the new name, and the typed address and headers stay for the next try. */
    @Test fun aServerUnderAnotherNameEndsTheCheck() {
        var lists = 0
        val asked = mutableListOf<String>()
        val run = flow({ asked += it; answer(it, "http://192.0.2.77:8096", ask = true) }, LoginFlowEntry.FirstRun) { lists++; "[]" }
        run.withHeader()
        assertEquals(LoginFlowStep.UNREACHABLE, run.state.step)
        assertNull(run.state.moved)
        assertEquals("nobody is asked for", 0, lists)
        assertEquals(listOf("http://192.0.2.10:8096"), asked)
        assertEquals(0, stored)
        assertEquals(0, run.headersLeft)
        run.send(LoginFlowIntent.OtherAddress)
        assertEquals(LoginFlowStep.ADDRESS, run.state.step)
        assertEquals("http://192.0.2.10:8096", run.state.address)
    }

    @Test fun headersTypedForTheOldAddressStayBehindWhenItIsAnotherServer() {
        for (own in listOf(false, true)) {
            stored = 0
            val run = flow({ answer(it, if (own) "https://192.0.2.10:8920" else "http://192.0.2.10:8097", own = own) }, LoginFlowEntry.FirstRun) { "[]" }
            run.withHeader()
            assertEquals(LoginFlowStep.FOUND, run.state.step)
            assertEquals(own, "X-Gate" in run.headers)
            assertEquals(if (own) 1 else 0, stored)
            assertEquals(if (own) 0 else 1, run.headersLeft)
        }
    }
}
