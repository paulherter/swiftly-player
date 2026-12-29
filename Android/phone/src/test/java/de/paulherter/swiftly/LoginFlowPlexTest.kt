package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.LoginPinInput
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import de.paulherter.swiftly.tv.tvPageIsEngine
import de.paulherter.swiftly.tv.tvPageKind
import de.paulherter.swiftly.tv.tvPinError
import de.paulherter.swiftly.tv.tvProblemCard
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Plex in the core's sign-in flow: code, profiles, PIN, servers, connected, over a plex.tv that answers from here. */
class LoginFlowPlexTest {
    private class FakePlex : PlexCalls {
        val calls = mutableListOf<String>()
        var polls = ArrayDeque(listOf("""{"step":"waiting","secondsLeft":800}""", PROFILES))
        var picked: suspend (String, String) -> String = { _, pin -> if (pin == "" || pin == "1234") SERVERS else """{"step":"pinWrong"}""" }
        var connect: suspend (String) -> String = { """{"step":"done","session":"{\"userName\":\"Profil 1\",\"serverURL\":\"https://plex.example\"}"}""" }
        override suspend fun start() = """{"step":"waiting","secondsLeft":900,"url":"https://plex.tv/link","code":"AB12"}""".also { calls += "start" }
        override suspend fun poll() = polls.removeFirst().also { calls += "poll" }
        override suspend fun pickProfile(id: String, pin: String): String { calls += "profile $id $pin"; return picked(id, pin) }
        override suspend fun servers() = SERVERS.also { calls += "servers" }
        override suspend fun pickServer(id: String): String { calls += "server $id"; return connect(id) }
        override fun back() { calls += "back" }
        override fun reset() { calls += "reset" }
    }

    private fun flow(fake: FakePlex, startKind: CoreKind? = CoreKind.PLEX): LoginFlowRun {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        return LoginFlowRun(app, LoginFlowEntry.AddServer, CoroutineScope(Dispatchers.Unconfined), {}, startKind).apply {
            plex = fake; plexPause = 0; setPinInput(LoginPinInput.ANDROID_TV_REMOTE); begin()
        }
    }

    /** Per server row: being tried, did not answer. */
    private fun LoginFlowRun.marks() = state.servers.map { it.connecting to it.unreachable }

    private fun LoginFlowRun.type(pin: String) = pin.forEach { send(LoginFlowIntent.PlexPinDigit(it.toString())) }

    @Test fun theConfirmedCodeLeadsToTheProfiles() {
        val fake = FakePlex()
        val run = flow(fake)
        assertEquals(listOf("start", "poll", "poll"), fake.calls)
        assertEquals(LoginFlowStep.PLEX_PROFILES, run.state.step)
        assertEquals(listOf("Profil 1", "Profil 2"), run.state.profiles.map { it.name })
        assertEquals("Konto", run.state.account)
    }

    /** The phone closes its sign-in tab once, when the code is done with, not while it is still waited for. */
    @Test fun theTabIsClosedOnceWhenTheCodeIsConfirmed() {
        val fake = FakePlex()
        val next = CompletableDeferred<String>()
        var ended = 0
        val run = flow(fake, null)
        run.plex = object : PlexCalls by fake { override suspend fun poll() = next.await() }
        run.plexLinkEnded = { ended += 1 }
        run.send(LoginFlowIntent.PickKind(CoreKind.PLEX))
        assertEquals(LoginFlowStep.PLEX_LINK, run.state.step)
        assertEquals(0, ended)
        next.complete(PROFILES)
        assertEquals(LoginFlowStep.PLEX_PROFILES, run.state.step)
        assertEquals(1, ended)
    }

    @Test fun anOpenProfileIsSwitchedToAndItsServersShow() {
        val fake = FakePlex()
        val run = flow(fake)
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
        assertEquals("profile p2 ", fake.calls.last())
        assertEquals(listOf("Server 1", "Server 2"), run.state.servers.map { it.name })
    }

    /** The idle line and the empty boxes, a wrong PIN stays until the shake is over, then the next try works and asks plex.tv no second time. */
    @Test fun aWrongPinStaysUntilTheShakeIsOverAndTheNextTryWorks() {
        val fake = FakePlex()
        val run = flow(fake)
        run.send(LoginFlowIntent.PlexPickProfile("p1"))
        val idle = run.state.pin!!.hint
        assertTrue(idle.isNotEmpty())
        run.type("0000")
        assertTrue("wrong flag stays", run.state.pin!!.wrong)
        assertEquals(1u, run.state.pin!!.shake)
        assertTrue(run.state.pin!!.hint.let { it.isNotEmpty() && it != idle })
        run.send(LoginFlowIntent.PlexPinSettled)
        assertEquals(0u, run.state.pin!!.filled)
        assertTrue("the sentence stays with the empty boxes", run.state.pin!!.wrong && run.state.pin!!.hint != idle)
        assertEquals("the TV says it above the boxes", run.state.pin!!.hint, tvPinError(run.state.pin!!))
        run.send(LoginFlowIntent.PlexPinDigit("1"))
        assertEquals("gone with the next digit", idle, run.state.pin!!.hint)
        assertEquals("the TV line above the boxes too", null, tvPinError(run.state.pin!!))
        run.type("234")
        assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
        assertEquals(listOf("profile p1 0000", "profile p1 1234"), fake.calls.takeLast(2))
    }

    /** The connection drops during the check: the page about plex.tv, no wrong PIN and no servers; trying again asks for the PIN. */
    @Test fun aPinThatCouldNotBeCheckedIsNotWrong() {
        val drops = listOf<suspend (String, String) -> String>({ _, _ -> """{"step":"plexUnreachable"}""" }, { _, _ -> """{"step":"failed","message":"Der Server meldet einen Fehler."}""" })
        for (drop in drops) {
            val fake = FakePlex()
            val good = fake.picked
            val run = flow(fake)
            run.send(LoginFlowIntent.PlexPickProfile("p1"))
            fake.picked = drop
            run.type("1234")
            assertEquals(LoginFlowStep.PLEX_FAILED, run.state.step)
            run.send(LoginFlowIntent.PlexSearchAgain)
            assertEquals(LoginFlowStep.PLEX_PIN, run.state.step)
            assertTrue(!run.state.pin!!.wrong)
            fake.picked = good
            run.type("1234")
            assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
            assertTrue("servers" !in fake.calls)
        }
    }

    @Test fun aServerThatDoesNotAnswerIsMarkedAndTheOtherSignsIn() {
        val fake = FakePlex()
        val run = flow(fake)
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        val good = fake.connect
        fake.connect = { """{"step":"unreachable"}""" }
        run.send(LoginFlowIntent.PlexTapServer(0u))
        assertEquals(listOf(false to true, false to false), run.marks())
        assertEquals("Antwortet gerade nicht. Versuch es noch mal.", plexServerLine(run.state.servers[0]))
        assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
        fake.connect = good
        run.send(LoginFlowIntent.PlexTapServer(1u))
        assertEquals("server s2", fake.calls.last())
        assertEquals(LoginFlowStep.WELCOME_IN, run.state.step)
    }

    /** A tapped row is tried visibly, a second tap elsewhere waits for it; without an answer the wait ends on the row's mark, and a tap tries again. */
    @Test fun aServerRowShowsThatItIsTriedAndATapTriesAgain() {
        val fake = FakePlex()
        val run = flow(fake)
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        val over = CompletableDeferred<Unit>()
        run.plexPatience = { over.await() }
        fake.connect = { CompletableDeferred<String>().await() }
        run.send(LoginFlowIntent.PlexTapServer(0u))
        assertEquals(listOf(true to false, false to false), run.marks())
        assertEquals("Verbinden…", plexServerLine(run.state.servers[0]))
        run.send(LoginFlowIntent.PlexTapServer(1u))
        assertEquals("server s1", fake.calls.last())
        over.complete(Unit)
        assertEquals(listOf(false to true, false to false), run.marks())
        run.plexPatience = { CompletableDeferred<Unit>().await() }
        run.send(LoginFlowIntent.PlexTapServer(0u))
        assertEquals(listOf(true to false, false to false), run.marks())
        assertEquals(2, fake.calls.count { it == "server s1" })
    }

    /** At rest the row says whose the server is and where it is reached. */
    @Test fun aServerRowSaysWhoseItIsAndWhere() {
        val run = flow(FakePlex())
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        val (own, shared) = run.state.servers
        assertEquals("Dein Server · im WLAN", plexServerLine(own))
        assertEquals("Von Server 2 freigegeben · über das Internet", plexServerLine(shared))
        assertEquals("Dein Server · laut Plex offline", plexServerLine(own.copy(online = false)))
    }

    /** An account without a server: the core's own title and sentence, no list; searching again finds the new one, another account starts over. */
    @Test fun anAccountWithoutAServerSaysSoAndGoesOnBothWays() {
        fun empty() = FakePlex().apply {
            polls = ArrayDeque(listOf(PROFILES, PROFILES))
            picked = { _, _ -> """{"step":"servers","account":"Konto","servers":[]}""" }
        }
        val run = flow(empty())
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
        assertTrue(run.state.servers.isEmpty())
        val title = run.state.title
        assertTrue(title.isNotEmpty() && !run.state.line.isNullOrEmpty())
        assertEquals("Konto", run.state.account)
        assertTrue("the TV's card holds the sentence", tvProblemCard(run.state))
        run.send(LoginFlowIntent.PlexSearchAgain)
        assertTrue(!tvProblemCard(run.state))
        assertEquals(listOf("Server 1", "Server 2"), run.state.servers.map { it.name })
        assertTrue("a list has another title", run.state.title != title)

        val fake = empty()
        val other = flow(fake)
        other.send(LoginFlowIntent.PlexPickProfile("p2"))
        other.send(LoginFlowIntent.PlexOtherAccount)
        assertEquals(2, fake.calls.count { it == "start" })
        assertEquals(LoginFlowStep.PLEX_PROFILES, other.state.step)
    }

    /** The core says a failed sign-in's reason twice (`line` and `error`): phone and TV keep it to the card. */
    @Test fun aFailedSignInSaysItsReasonOnce() {
        val run = flow(FakePlex().apply { polls = ArrayDeque(listOf("""{"step":"plexUnreachable"}""")) })
        assertEquals(LoginFlowStep.PLEX_FAILED, run.state.step)
        assertTrue(!run.state.line.isNullOrEmpty())
        assertEquals(run.state.line, run.state.error)
        assertTrue(causeOnCard(run.state) && tvProblemCard(run.state))
    }

    /** Every Plex step is about Plex, though the core names no kind there. "Neuen Code holen" on the TV's code page starts over. */
    @Test fun thePlexStepsAreAboutPlexAndTheCodePageFetchesANewCode() {
        val fake = FakePlex()
        val run = flow(fake, null)
        run.plex = object : PlexCalls by fake { override suspend fun poll() = CompletableDeferred<String>().await() }
        run.send(LoginFlowIntent.PickKind(CoreKind.PLEX))
        assertEquals(LoginFlowStep.PLEX_LINK, run.state.step)
        assertEquals(ServerKind.Plex, tvPageKind(run.state))
        assertTrue(!tvProblemCard(run.state))
        run.send(LoginFlowIntent.PlexOtherAccount)
        assertEquals(LoginFlowStep.PLEX_LINK, run.state.step)
        assertEquals(2, fake.calls.count { it == "start" })
        val signedIn = flow(FakePlex())
        assertEquals(ServerKind.Plex, tvPageKind(signedIn.state))
        signedIn.send(LoginFlowIntent.PlexPickProfile("p2"))
        assertEquals(ServerKind.Plex, tvPageKind(signedIn.state))
    }

    /** The TV's header draws the Engine's mark on its address page, and no other kind's page takes it. */
    @Test fun theEnginesAddressPageIsAboutTheEngine() {
        for (kind in listOf(CoreKind.SWIFTLY, CoreKind.JELLYFIN, CoreKind.EMBY)) {
            val run = flow(FakePlex(), null)
            run.send(LoginFlowIntent.PickKind(kind))
            assertEquals(LoginFlowStep.ADDRESS, run.state.step)
            assertEquals(kind == CoreKind.SWIFTLY, tvPageIsEngine(run.state))
        }
    }

    /** Back between two questions for the code: none comes after it (F-606). */
    @Test fun backFromTheCodeAsksNoMore() {
        val fake = FakePlex()
        val run = flow(fake, null)
        run.plexPause = 100
        run.send(LoginFlowIntent.PickKind(CoreKind.PLEX))
        assertEquals(LoginFlowStep.PLEX_LINK, run.state.step)
        run.back {}
        Thread.sleep(400)
        assertEquals(listOf("start", "back"), fake.calls)
    }

    /** Back while a server is being connected: the late answer signs nobody in. */
    @Test fun backDropsAnAnswerStillOnItsWay() {
        val fake = FakePlex()
        val run = flow(fake)
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        val late = CompletableDeferred<String>()
        val answer = """{"step":"done","session":"{}"}"""
        fake.connect = { late.await() }
        run.send(LoginFlowIntent.PlexTapServer(0u))
        assertEquals(listOf(true to false, false to false), run.marks())
        var left = false
        run.back { left = true }
        late.complete(answer)
        assertEquals(LoginFlowStep.PLEX_PROFILES, run.state.step)
        assertTrue(!left && "back" in fake.calls)
    }

    /** plex.tv never answers: the wait ends on the problem page, "Erneut versuchen" asks again and the late first answer counts for nothing. */
    @Test fun aSearchWithoutAnAnswerEndsOnTheProblemPage() {
        val fake = FakePlex()
        val run = flow(fake)
        val over = CompletableDeferred<Unit>()
        run.plexPatience = { over.await() }
        val late = CompletableDeferred<String>()
        fake.picked = { _, _ -> late.await() }
        run.send(LoginFlowIntent.PlexPickProfile("p2"))
        assertEquals(LoginFlowStep.PLEX_LOADING, run.state.step)
        over.complete(Unit)
        assertEquals(LoginFlowStep.PLEX_FAILED, run.state.step)
        run.plexPatience = { CompletableDeferred<Unit>().await() }
        val second = CompletableDeferred<String>()
        fake.picked = { _, _ -> second.await() }
        run.send(LoginFlowIntent.PlexSearchAgain)
        late.complete("""{"step":"plexUnreachable"}""")
        assertEquals(LoginFlowStep.PLEX_LOADING, run.state.step)
        second.complete(SERVERS)
        assertEquals(LoginFlowStep.PLEX_SERVERS, run.state.step)
    }

    /** After an expired code there is no account to search servers for: "Erneut versuchen" fetches a new code. */
    @Test fun anExpiredCodeIsReplacedByANewOne() {
        val fake = FakePlex().apply { polls = ArrayDeque(listOf("""{"step":"expired"}""", PROFILES)) }
        val run = flow(fake)
        assertEquals(LoginFlowStep.PLEX_FAILED, run.state.step)
        run.send(LoginFlowIntent.PlexSearchAgain)
        assertEquals(2, fake.calls.count { it == "start" })
        assertEquals(LoginFlowStep.PLEX_PROFILES, run.state.step)
    }

    /** With the kind known before, Back on its first page leaves the flow instead of asking for a kind. */
    @Test fun backOnTheFirstPageOfAKnownKindLeaves() {
        for (kind in listOf(CoreKind.EMBY, CoreKind.JELLYFIN)) {
            val run = flow(FakePlex(), kind)
            assertEquals(LoginFlowStep.ADDRESS, run.state.step)
            var left = false
            run.back { left = true }
            assertTrue(left)
        }
        val run = flow(FakePlex(), null)
        run.send(LoginFlowIntent.PickKind(CoreKind.EMBY))
        run.back { error("the kinds were on screen before") }
        assertEquals(LoginFlowStep.WELCOME, run.state.step)
    }

    private companion object {
        const val PROFILES = """{"step":"profiles","account":"Konto","profiles":[{"id":"p1","name":"Profil 1","protected":true},{"id":"p2","name":"Profil 2","protected":false}]}"""
        const val SERVERS = """{"step":"servers","account":"Konto","servers":[{"id":"s1","name":"Server 1","local":true,"online":true},{"id":"s2","name":"Server 2","sharedBy":"Server 2","local":false,"online":true}]}"""
    }
}
