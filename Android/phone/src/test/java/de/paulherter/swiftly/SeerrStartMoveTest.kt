package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.HttpFailure
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.SeerrLinkStart
import de.paulherter.swiftly.rustcore.SeerrMode
import de.paulherter.swiftly.rustcore.SeerrPasswordSource
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.spec.SecretKeySpec

/**
 * The start with a Seerr session an earlier search left on http, next to a media server on https: the move ([SeerrHttpsMove])
 * and the gate the first Seerr requests wait at ([SeerrStartGate]). The real core over a scripted network, no server.
 * Not covered: that every page asks through `app.seerr.ready()`.
 *
 * Green (host core from `Werkzeuge/rust-kern-android.sh host direct` and `bindings direct`), in `Android/`:
 * `./gradlew :phone:testDirectDebugUnitTest --tests '*SeerrStartMoveTest*'`
 * Red: the same command after one of these, each undone with `git checkout -- <file>`; <file> is
 * `phone/src/main/java/de/paulherter/swiftly/SeerrStartMove.kt`:
 * - no move, the `move...` tests fail: `perl -pi -e 's/if \(!needed\(\)\) return/if (true) return/' <file>`
 * - no gate, `theFirstRequestWaitsForTheMove` fails: `perl -pi -e 's/\{ decided\?\.await\(\) \}/{ }/' <file>`
 * - a refused session stays, `aRefusedSessionAndAccountAreGivenUp` fails: `perl -pi -e 's/-> state\.drop\(\)/-> Unit/' <file>`
 * - no look back, `anotherProfileASignInOrADisconnectMeanwhileKeepsWhatIsStored` fails:
 *   `perl -pi -e 's/if \(state.server != media.*$/if (false) return/' <file>`
 * - no look back on the page, `thePageKeepsNothingOfAnAnswerAboutAnotherSession` fails:
 *   `perl -pi -e 's/if \(now == read\) return answer/return answer/' <file>`
 * - the page's move told to the sync, `thePageMovesTheSessionLikeTheStart` fails:
 *   `perl -pi -e 's/if \(!now\.moved\) return false/if (true) return false/' <file>`
 * - the sync's session is stored without a decision, `aSessionTheSyncBringsMovesBeforeTheFirstRequest` fails:
 *   `perl -pi -e 's/if \(!move\.needed\(access\)\) return keep\(\)/return keep()/' <file>`
 * - only the first move is waited for, `whoWaitsForTheStartsMoveWaitsForTheSyncsToo` fails:
 *   `perl -pi -e 's/if \(gate === decided\) return/return/' <file>`
 */
class SeerrStartMoveTest {
    private val old = """{"adresse":"$HTTP","keks":"connect.sid=alt"}"""
    private val found = """{"address":"$HTTP","source":"found"}"""
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun end() = scope.cancel()

    @Test fun movesWhenSeerrIsOnHttpsAndTakesTheAccount() = runBlocking {
        val net = Net()
        val state = State()
        withTimeout(20_000) { move(net, state).run() }
        val now = JSONObject(state.session!!)
        assertEquals(HTTPS, now.getString("adresse"))
        assertEquals("connect.sid=s%3Aneu", now.getString("keks"))
        assertEquals(HTTPS, JSONObject(state.config!!).getString("address"))
        assertEquals(emptyList<String>(), net.overHttp())
    }

    @Test fun moveChangesNothingWhenSeerrIsOnlyOnHttp() = runBlocking {
        val net = Net(onHttps = false)
        val state = State()
        withTimeout(20_000) { move(net, state).run() }
        assertTrue("Seerr was looked for on https", net.seen.any { it.endsWith("/status") })
        assertEquals(emptyList<String>(), net.signIns())
        assertEquals(old, state.session)
        assertEquals(found, state.config)
        assertEquals(emptyList<String>(), net.overHttp())
    }

    /** The same server takes its own session on https: nobody notices, no password is needed. */
    @Test fun movesWithTheOldSessionAlone() = runBlocking {
        val net = Net(takesOld = true)
        val state = State(null)
        withTimeout(20_000) { move(net, state).run() }
        val now = JSONObject(state.session!!)
        assertEquals(HTTPS, now.getString("adresse"))
        assertEquals("connect.sid=alt", now.getString("keks"))
        assertEquals(HTTPS, JSONObject(state.config!!).getString("address"))
        assertEquals(emptyList<String>(), net.signIns())
        assertEquals(emptyList<String>(), net.overHttp())
    }

    @Test fun aRefusedSessionAndAccountAreGivenUp() = runBlocking {
        for (password in listOf("made-up", null)) {
            val net = Net(signIn = 401)
            val state = State(password)
            val core = core(net)
            withTimeout(20_000) { move(net, state, core).run() }
            assertEquals(if (password == null) 0 else 1, net.signIns().size)
            assertEquals(null, state.session)
            assertEquals(found, state.config)
            assertFalse("the stored password stays", state.forgotten)
            // A screen that was built before.
            runCatching { withTimeout(10_000) { ask(core, old) } }
            assertEquals(emptyList<String>(), net.overHttp())
        }
    }

    /** The core's note is in its store, so a later start of the app (another core over the same store) knows it too. */
    @Test fun moveIsNotTriedAgainAfterARefusalButAfterNoAnswer() = runBlocking {
        val refusing = Net(signIn = 401)
        val state = State()
        val store = Prefs()
        // Every start has the old session again: the account is known to be refused all the same.
        suspend fun twice() = withTimeout(20_000) { repeat(2) { state.session = old; move(refusing, state, core(refusing, store)).run() } }
        twice()
        assertEquals("one attempt in two starts", 1, refusing.signIns().size)
        core(refusing, store).seerrMoveRetry(state.server, state.user)
        twice()
        assertEquals("one more after the password was saved or the page opened", 2, refusing.signIns().size)

        val silent = Net(signIn = null)
        val other = core(silent)
        state.session = old
        withTimeout(20_000) { repeat(2) { move(silent, state, other).run() } }
        assertEquals("no answer is no refusal", 2, silent.signIns().size)
        assertEquals(old, state.session)
        // Until then the session is asked about on https only.
        withTimeout(10_000) { ask(other, state) }
        assertEquals("$HTTPS/api/v1/auth/me", silent.seen.last())
        assertEquals(emptyList<String>(), silent.overHttp())
        assertFalse(state.forgotten)
    }

    @Test fun anotherProfileASignInOrADisconnectMeanwhileKeepsWhatIsStored() = runBlocking {
        val byHand = """{"adresse":"https://typed.example.de","keks":"connect.sid=hand"}"""
        val changes = listOf<(State) -> Unit>(
            // The same session text on purpose: the profile alone has to be enough.
            { it.user = "other" }, { it.server = "https://other.example.de" }, { it.session = byHand }, { it.session = null },
        )
        for (change in changes) {
            val held = CompletableDeferred<Unit>()
            val net = Net(held = held)
            val state = State()
            val core = core(net)
            val moving = scope.async { move(net, state, core).run() }
            withTimeout(20_000) { while (net.seen.isEmpty()) delay(10) }
            change(state)
            val session = state.session
            held.complete(Unit)
            withTimeout(20_000) { moving.await() }
            assertEquals(session, state.session)
            assertEquals(found, state.config)
            assertFalse(state.forgotten)
            assertEquals(emptyList<String>(), net.overHttp())
        }
    }

    @Test fun thePageKeepsNothingOfAnAnswerAboutAnotherSession() = runBlocking {
        var stored: Pair<String, String?> = "a" to old
        val asked = mutableListOf<String?>()
        // Nothing changed: the answer counts.
        assertEquals("ok", forStoredSession({ stored }) { asked += it; "ok" })
        // Another session came in: asked again about that one.
        assertEquals("new", forStoredSession({ stored }) { asked += it; stored = "a" to "new"; it.orEmpty() })
        // A disconnect counts as a change as well.
        stored = "a" to old
        assertEquals("none", forStoredSession({ stored }) { asked += it; stored = "a" to null; it ?: "none" })
        assertEquals(listOf(old, old, "new", old, null), asked)
        // Another profile: nothing is kept, and it is not asked with that profile's session here.
        stored = "a" to old
        asked.clear()
        assertEquals(null, forStoredSession({ stored }) { asked += it; stored = "b" to old; "ok" })
        assertEquals(listOf<String?>(old), asked)
    }

    /** The page keeps a moved session through the start's own [SeerrMoveState.take]; a screen built before asks over https. */
    @Test fun thePageMovesTheSessionLikeTheStart() = runBlocking {
        val net = Net(takesOld = true)
        val state = State()
        val core = core(net)
        val before = core.seerrModel(SeerrScreens.connectionOf(old)!!, null)
        val page = core.seerrSetup("de", null)
        withTimeout(20_000) {
            page.startLinked(SeerrLinkStart(SeerrMode.AUTO, state.server, false, state.config, SeerrScreens.connectionOf(old), state.user, null), state.password)
        }
        assertTrue(state.takeMoved(page))
        assertEquals(HTTPS, JSONObject(state.session!!).getString("adresse"))
        assertEquals(HTTPS, JSONObject(state.config!!).getString("address"))
        assertFalse(state.forgotten)
        withTimeout(10_000) { before.applies() }
        assertEquals(emptyList<String>(), net.overHttp())
        // Signed in by hand afterwards: that is for the sync, not the start's way.
        page.disconnect()
        withTimeout(20_000) { page.signInJellyfin("", emptyList(), "tester", "made-up") }
        assertFalse(state.takeMoved(page))
    }

    /** A Seerr account of its own: the session itself may move, the media server account does not take its place. */
    @Test fun theAccountDoesNotTakeThePlaceOfASeerrAccount() = runBlocking {
        val net = Net()
        val state = State().apply { ownAccount = true }
        withTimeout(20_000) { move(net, state).run() }
        assertEquals(emptyList<String>(), net.signIns())
        assertEquals("the page asks", null, state.session)
        assertFalse(state.forgotten)
        // The Engine answers with the account itself.
        val engine = Net(engine = true)
        val there = State().apply { this.engine = true; ownAccount = true }
        withTimeout(20_000) { move(engine, there).run() }
        assertEquals("https://media.example.de", JSONObject(there.session!!).getString("adresse"))
    }

    /** Next to a Swiftly Engine the session of a found Seerr gives way to the Engine; nobody else is asked. */
    @Test fun aFoundSessionGivesWayToTheEngine() = runBlocking {
        val net = Net(engine = true)
        val state = State().apply { engine = true }
        withTimeout(20_000) { move(net, state).run() }
        assertEquals("https://media.example.de", JSONObject(state.session!!).getString("adresse"))
        assertEquals("https://media.example.de", JSONObject(state.config!!).getString("address"))
        assertEquals(listOf("https://media.example.de/api/v1/auth/jellyfin"), net.seen.toList())
        assertFalse("nothing is left to do", move(net, state).needed())
    }

    @Test fun onlyAFoundSessionInAutomaticModeGivesWayToTheEngine() {
        val net = Net(engine = true)
        fun state(change: State.() -> Unit) = State().apply { engine = true; change() }
        assertTrue(move(net, state { }).needed())
        assertTrue(move(net, state { config = found.replace(HTTP, server) }).needed())
        assertFalse(move(net, state { config = found.replace("found", "typed") }).needed())
        assertFalse(move(net, state { config = null }).needed())
        assertFalse(move(net, state { mode = SeerrMode.MANUAL }).needed())
        assertFalse(move(net, state { session = old.replace(HTTP, server) }).needed())
    }

    @Test fun onlyAFoundHttpSessionInAutomaticModeNeedsTheMove() {
        val net = Net()
        assertTrue(move(net, State()).needed())
        // Another device moved first, and the sync brought its address.
        assertTrue(move(net, State().apply { config = found.replace(HTTP, HTTPS) }).needed())
        assertFalse(move(net, State().apply { config = found.replace("found", "typed") }).needed())
        assertFalse(move(net, State().apply { config = """{"address":"$HTTP"}""" }).needed())
        assertFalse(move(net, State().apply { config = null }).needed())
        assertFalse(move(net, State().apply { mode = SeerrMode.MANUAL }).needed())
        assertFalse(move(net, State().apply { server = "http://media.example.de" }).needed())
        assertFalse(move(net, State().apply { session = null }).needed())
    }

    @Test fun theFirstRequestWaitsForTheMove() = runBlocking {
        val held = CompletableDeferred<Unit>()
        val net = Net(held = held)
        val state = State()
        val core = core(net)
        val gate = SeerrStartGate()
        gate.begin(scope) { move(net, state, core).run() }
        val first = scope.async { gate.await(); ask(core, state) }
        withTimeout(20_000) { while (net.seen.isEmpty()) delay(10) }
        // Longer than the three seconds after which it once went out over http.
        delay(3_500)
        assertFalse("the request waits while Seerr on https has not answered", first.isCompleted)
        assertEquals(emptyList<String>(), net.overHttp())
        held.complete(Unit)
        withTimeout(20_000) { first.await() }
        assertEquals("$HTTPS/api/v1/auth/me", net.seen.last())
        assertEquals("nothing went to the old address", emptyList<String>(), net.overHttp())
    }

    /** The first sign-in: nothing is stored at the start, then the settings sync brings a session on http. */
    @Test fun aSessionTheSyncBringsMovesBeforeTheFirstRequest() = runBlocking {
        for (password in listOf("made-up", null)) {
            val held = CompletableDeferred<Unit>()
            val net = Net(held = held, signIn = if (password == null) 401 else 200)
            val state = State(password).apply { session = null }
            val core = core(net)
            val gate = SeerrStartGate()
            assertFalse("the start has nothing to move", move(net, state, core).needed())
            gate.adopt(scope, move(net, state, core), old) { state.session = old; state.time = "2000" }
            // What the page does as soon as the session is there.
            val first = scope.async { gate.await(); state.session?.let { ask(core, it) } }
            withTimeout(20_000) { while (net.seen.isEmpty()) delay(10) }
            delay(300)
            val early = first.isCompleted
            held.complete(Unit)
            withTimeout(20_000) { first.await() }
            // Counted first, so a red run says how much went out open and not only that nobody waited.
            assertEquals("http with access", 0, net.openAccess(if (password == null) "sync, no password" else "sync, password"))
            assertEquals("nothing went to the old address", emptyList<String>(), net.overHttp())
            assertFalse("the request waits for the move", early)
            assertEquals(if (password == null) null else HTTPS, state.session?.let { JSONObject(it).getString("adresse") })
            assertEquals("the sync is not told", "-2000", state.time)
        }
    }

    @Test fun aSessionTheSyncBringsWithoutNeedOfAMoveIsThereAtOnce() = runBlocking {
        val changes = listOf<(State) -> Unit>(
            { it.config = found.replace("found", "typed") }, { it.server = "http://media.example.de" }, { it.mode = SeerrMode.MANUAL }, { it.config = null },
        )
        for (change in changes) {
            val net = Net()
            val state = State().apply { session = null }.also(change)
            val gate = SeerrStartGate()
            gate.adopt(scope, move(net, state), old) { state.session = old; state.time = "2000" }
            withTimeout(2_000) { gate.await() }
            assertFalse(gate.used)
            assertEquals(old, state.session)
            assertEquals("2000", state.time)
            assertEquals(emptyList<String>(), net.seen.toList())
        }
        // A disconnect the sync brings.
        val state = State()
        val gate = SeerrStartGate()
        gate.adopt(scope, move(Net(), state), "") { state.session = null }
        withTimeout(2_000) { gate.await() }
        assertEquals(null, state.session)
    }

    /**
     * The core holds requests back itself once a move runs in it, so only the time before that shows whether the gate does:
     * here the sync's move reaches the core late.
     */
    @Test fun whoWaitsForTheStartsMoveWaitsForTheSyncsToo() = runBlocking {
        val start = CompletableDeferred<Unit>()
        val reaches = CountDownLatch(1)
        val net = Net()
        val state = State().apply { session = null }
        val core = core(net)
        val gate = SeerrStartGate()
        gate.begin(scope) { start.await() }
        val first = scope.async(start = CoroutineStart.UNDISPATCHED) { gate.await(); ask(core, state) }
        gate.adopt(scope, SeerrHttpsMove(state) { reaches.await(20, TimeUnit.SECONDS); core }, old) { state.session = old }
        start.complete(Unit)
        delay(500)
        val early = first.isCompleted
        reaches.countDown()
        withTimeout(20_000) { first.await() }
        assertEquals("http with access", 0, net.openAccess("start, then sync"))
        assertFalse("the start's move ended, the sync's has not", early)
        assertEquals(emptyList<String>(), net.overHttp())
        assertEquals(HTTPS, JSONObject(state.session!!).getString("adresse"))
    }

    /** When storing fails the gate opens all the same. */
    @Test fun theGateOpensWhenTheSyncsSessionCannotBeStored() = runBlocking {
        val state = State().apply { session = null }
        val gate = SeerrStartGate()
        assertTrue(runCatching { gate.adopt(scope, move(Net(), state), old) { error("vault") } }.isFailure)
        withTimeout(10_000) { gate.await() }
    }

    @Test fun theGateIsOpenWithoutAMoveAndOpensWhenItFailsOrThePageGoes() = runBlocking {
        withTimeout(2_000) { SeerrStartGate().await() }

        val failed = SeerrStartGate()
        failed.begin(scope) { error("offline") }
        withTimeout(10_000) { failed.await() }

        val page = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val left = SeerrStartGate()
        left.begin(page) { awaitCancellation() }
        page.cancel()
        withTimeout(10_000) { left.await() }
        // Gone before it could run at all.
        val never = SeerrStartGate()
        never.begin(page) { }
        withTimeout(10_000) { never.await() }
    }

    private suspend fun ask(core: Core, state: State) = ask(core, state.session!!)

    private suspend fun ask(core: Core, session: String) {
        core.seerrModel(SeerrScreens.connectionOf(session)!!, null).applies()
    }

    private fun move(net: Net, state: State, core: Core = core(net)) = SeerrHttpsMove(state) { core }

    private fun core(net: HttpClient, store: StringPrefs = Prefs()) = Core(
        AndroidPlatform("Test", null) { },
        AndroidSecretStore(Prefs(), GcmSealer { SecretKeySpec(ByteArray(32) { 9 }, "AES") }),
        AndroidKeyValueStore(store),
        net,
    )

    private inner class State(stored: String? = "made-up") : SeerrMoveState {
        override var server = "https://media.example.de"
        @Volatile override var session: String? = old
        @Volatile override var config: String? = found
        override var mode = SeerrMode.AUTO
        override var user = "tester"
        override val plexToken: String? = null
        override var engine = false
        override var ownAccount = false
        override val password: SeerrPasswordSource = object : SeerrPasswordSource {
            override fun password(): String? = stored
            override fun remember(password: String) {}
            override fun forget() { forgotten = true }
        }
        @Volatile var forgotten = false
        /** The session's change time, as the app keeps it for the settings sync. */
        @Volatile var time: String? = null
        override fun take(session: String, config: String) {
            this.config = config
            this.session = session
            time = ownDoing(time)
        }
        override fun drop() { session = null; time = ownDoing(time) }
    }

    private class Prefs : StringPrefs {
        private val map = HashMap<String, String>()
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
    }

    /** Seerr next to the media server: always on http, on https as told; [held] keeps the search on https waiting. */
    internal class Net(
        private val onHttps: Boolean = true,
        /** The status of the sign-in; `null`: no answer. */
        private val signIn: Int? = 200,
        /** Whether it knows the old session on https; the one it gives out itself always. */
        private val takesOld: Boolean = false,
        private val held: CompletableDeferred<Unit>? = null,
        /** The media server is a Swiftly Engine and answers requests itself. */
        private val engine: Boolean = false,
        /** The media server's display preferences; `null`: no answer. */
        private val prefs: suspend (NetRequest) -> String? = { null },
    ) : HttpClient {
        val seen = CopyOnWriteArrayList<String>()
        fun signIns() = seen.filter { it.contains("/auth/jellyfin") }
        fun overHttp() = seen.filter { !it.startsWith("https://") }
        private val open = AtomicInteger()

        /** Requests over http that carried the session, a key or a password; printed for the test report, without any of them. */
        fun openAccess(case: String) = open.get().also { println("[$case] http with access: $it of ${seen.size} requests") }

        override suspend fun send(request: NetRequest): NetResponse {
            val url = request.url
            if (url.contains("/DisplayPreferences/"))
                return NetResponse(200.toUShort(), emptyList(), (prefs(request) ?: throw HttpFailure.Network(-1001)).toByteArray(), url)
            seen += url
            if (!url.startsWith("https://") && (url.contains("/auth/jellyfin") ||
                    request.headers.any { h -> listOf("Cookie", "Authorization", "X-Api-Key").any { it.equals(h.name, true) } })) open.incrementAndGet()
            fun answer(status: Int, body: String, headers: List<NetHeader> = emptyList()) =
                NetResponse(status.toUShort(), headers, body.toByteArray(), url)
            if (url.endsWith("/status")) held?.await()
            val there = engine && url.startsWith("https://media.example.de/") || url.startsWith("$HTTP/") || onHttps && url.startsWith("$HTTPS/")
            if (!there) throw HttpFailure.Network(-1004)
            return when {
                url.endsWith("/status") -> answer(200, """{"version":"2.0.0"}""")
                url.startsWith(HTTPS) && url.endsWith("/auth/me") && !takesOld &&
                    request.headers.any { it.name.equals("Cookie", true) && it.value == "connect.sid=alt" } -> answer(401, "{}")
                !url.contains("/auth/jellyfin") -> answer(200, """{"id":1,"displayName":"Tester"}""")
                signIn == 200 -> answer(200, "{}", listOf(NetHeader("Set-Cookie", "connect.sid=s%3Aneu; Path=/")))
                signIn == null -> throw HttpFailure.Network(-1001)
                else -> answer(signIn, "{}")
            }
        }
    }

    /** What the app does with the session by itself (a move, giving it up) keeps the time below zero, however often. */
    @Test fun theAppsOwnDoingKeepsTheTimeBelowZero() {
        assertEquals("-2000", ownDoing("2000"))
        assertEquals("-2000", ownDoing("-2000"))
        assertEquals(null, ownDoing(null))
        assertEquals(null, ownDoing("0"))
    }

    internal companion object {
        const val HTTP = "http://media.example.de:5055"
        const val HTTPS = "https://media.example.de:5055"
    }
}
