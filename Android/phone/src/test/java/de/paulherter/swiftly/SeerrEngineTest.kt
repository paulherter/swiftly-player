package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import android.os.Looper
import android.os.SystemClock
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.HttpFailure
import de.paulherter.swiftly.rustcore.LinkState
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.SeerrMode
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.SetupEntry
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList
import javax.crypto.spec.SecretKeySpec

/**
 * An account on a Swiftly Engine over the real core: the Engine's switch "Anfragen", the Engine as its own request server, and an
 * account stored as Jellyfin before the Engine was told apart. Everything goes through the app's own way after a connect.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class SeerrEngineTest {
    private lateinit var app: SwiftlyApplication

    /** The media server, and a Seerr of its own next to it. */
    private class Net : HttpClient {
        @Volatile var engine = true
        @Volatile var requests = true
        @Volatile var silent = false
        /** Every answer of the media server is a 503: as an Engine that is starting, or without a reason. */
        @Volatile var unavailable: Boolean? = null
        /** The Seerr next to the media server: gives no answer, or knows the session no more. */
        @Volatile var besideSilent = false
        @Volatile var besideRefuses = false
        /** Where it is. */
        @Volatile var beside = BESIDE
        /** Address and session of every question to a request server. */
        val asked = CopyOnWriteArrayList<Pair<String, String>>()
        /** Where the account's own access went. */
        val access = CopyOnWriteArrayList<String>()

        override suspend fun send(request: NetRequest): NetResponse {
            val url = request.url
            val headers = request.headers.map { it.value }
            if (headers.any { TOKEN in it } || TOKEN in url) access += url
            if (silent) throw HttpFailure.Network(-1004)
            fun answer(status: Int, body: String) = NetResponse(status.toUShort(), emptyList(), body.toByteArray(), url)
            val here = url.startsWith("$MEDIA/")
            unavailable?.let { return answer(503, if (!it) "" else if (url.endsWith("/swiftly/v1/system")) """{"code":"starting"}""" else "Migrating") }
            if (!here && (besideSilent || !url.startsWith("$beside/"))) throw HttpFailure.Network(-1004)
            if ("/api/v1/" in url) {
                val cookie = request.headers.firstOrNull { it.name.equals("Cookie", true) }?.value.orEmpty()
                asked += url to cookie
                return when {
                    here && !engine -> answer(404, "{}")
                    url.endsWith("/status") -> answer(200, """{"version":"2.0.0"}""")
                    url.endsWith("/auth/jellyfin") -> answer(403, "{}")
                    url.endsWith("/auth/local") -> NetResponse(200.toUShort(), listOf(NetHeader("Set-Cookie", "connect.sid=beside; Path=/")), "{}".toByteArray(), url)
                    !here && besideRefuses -> answer(401, "{}")
                    cookie == if (here) "connect.sid=$TOKEN" else "connect.sid=beside" -> answer(200, """{"id":1,"displayName":"Tester"}""")
                    else -> answer(401, "{}")
                }
            }
            return when {
                url.endsWith("/swiftly/v1/system") && engine -> answer(200, JSONObject().put("product", "swiftly-engine").put("apiVersion", "1")
                    .put("features", JSONArray(listOf("requests"))).put("requestsEnabled", requests).put("version", "1.0.0").toString())
                url.endsWith("/System/Info/Public") -> answer(200, """{"ServerName":"Media","Version":"10.11.0","Id":"s1","ProductName":"Jellyfin Server"}""")
                else -> answer(404, "{}")
            }
        }
    }

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    @Before fun empty() = RuntimeEnvironment.getApplication().run {
        for (name in listOf("swiftly", "swiftly-core")) getSharedPreferences(name, Context.MODE_PRIVATE).edit().clear().commit()
    }

    /** The flow's words come from the core, the table is not loaded here: in German both are the key. */
    private fun language(tag: String) { de.paulherter.swiftly.shared.Texts.put("language", tag); de.paulherter.swiftly.rustcore.setAppLanguage(tag) }

    @After fun languageBack() = language("en")

    @After fun end() { if (::app.isInitialized) app.applicationRun.coroutineContext[kotlinx.coroutines.Job]?.cancel() }

    /** The app as it starts, without `onCreate`; what an earlier start stored is still there. */
    private fun start(net: Net, kind: String = "swiftly") {
        end()
        SystemClock.setCurrentTimeMillis(realMs())
        val context = RuntimeEnvironment.getApplication()
        app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        fun prefs(name: String) = SharedStringPrefs(context.getSharedPreferences(name, Context.MODE_PRIVATE))
        val store = Store(context)
        val secrets = AndroidSecretStore(prefs("swiftly"), GcmSealer { SecretKeySpec(ByteArray(32), "AES") })
        store.put("secrets", secrets); store.put("stored", StoredAccounts(secrets) { true })
        app.put("store", store)
        app.put("settings", Settings(store))
        app.settings.serverKey = { app.activeServer().orEmpty().lowercase().trimEnd('/') }
        app.put("rk", RustKern(app))
        app.rk.put("core", Core(AndroidPlatform("Test", null) { }, secrets, AndroidKeyValueStore(prefs("swiftly-core")), net))
        app.store.accounts = KernRules.bundleRecord(JSONObject().put("accessToken", TOKEN).put("userID", "u1").put("userName", "tester")
            .put("serverURL", MEDIA).put("kind", kind).toString(), app.store.accounts.orEmpty())
        app.settingsSync.scopeProfileSlots(); app.settingsSync.attach()
        assertTrue(app.sessionAgainFromSet())
        app.serverName.value = "Media"
        app.seerrLoad()
    }

    /** A Seerr next to the media server is connected; [source]: who said where it is. */
    private fun beside(source: String, address: String = BESIDE): String {
        val session = STORED.replace(BESIDE, address)
        app.store.remember("seerrServer|$MEDIA", """{"address":"$address","source":"$source"}""")
        app.store.vaultWrite(app.seerrKey(), session)
        app.seerrLoad()
        return session
    }

    private fun realMs() = java.time.Instant.now().toEpochMilli()

    /** Runs what the app runs on its main thread. */
    private fun run(what: String, body: suspend () -> Unit) {
        val job = app.applicationRun.launch { body() }
        val end = realMs() + 20_000
        while (!job.isCompleted) { assertTrue("never: $what", realMs() < end); shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(5)); Thread.sleep(5) }
        assertFalse("$what failed", job.isCancelled)
    }

    private fun connect() = run("the connect") { app.postConnect(); app.seerrChecking?.join() }

    /** The check behind the profile page: it asks the request server with the session in use. */
    private fun check() = run("the check") { app.seerrLookUp() }

    /** The account's own access never went to another server than its own. */
    private fun staysHome(net: Net) = assertEquals("the account's access went elsewhere", emptyList<String>(), net.access.filter { !it.startsWith("$MEDIA/") })

    private fun answersItself(net: Net) {
        assertTrue("not connected", app.seerrConnected.value)
        assertEquals(MEDIA, app.seerrAddress())
        net.asked.clear()
        check()
        assertTrue("the Engine was not asked with the account's access: ${net.asked}", net.asked.any { (url, cookie) -> url.startsWith("$MEDIA/") && cookie == "connect.sid=$TOKEN" })
        assertTrue("the Engine's answer does not count", app.seerrCarries.value)
        assertEquals("the Engine's own session is stored", null, app.seerrStored())
        assertTrue("there is nothing to disconnect", app.seerrAnsweredByEngine)
        assertEquals("the Engine is stored as a found Seerr", null, app.store.rememberValue("seerrServer|$MEDIA"))
        staysHome(net)
    }

    @Test fun theEngineAnswersRequestsWithTheAccountItself() {
        val net = Net()
        start(net)
        connect()
        answersItself(net)
    }

    /** Signed in before the Engine was told apart: recognised at the connect, and still known at the next start without a network. */
    @Test fun anAccountStoredAsJellyfinIsRecognised() {
        val net = Net()
        start(net, kind = "jellyfin")
        assertFalse(app.seerrAtEngine())
        connect()
        assertTrue("not recognised", app.seerrAtEngine())
        answersItself(net)
        start(Net().apply { silent = true }, kind = "jellyfin")
        connect()
        assertTrue("forgotten at the next start", app.seerrAtEngine())
    }

    /** The address is a plain Jellyfin again: the note goes. */
    @Test fun aServerThatIsNoEngineAnyMoreIsAskedNothing() {
        val net = Net()
        start(net, kind = "jellyfin")
        connect()
        assertTrue(app.seerrAtEngine())
        net.engine = false
        connect()
        assertFalse(app.seerrAtEngine())
        assertFalse(app.seerrConnected.value)
    }

    /** "Server und Abgleich": an Engine answers the public question as "Jellyfin 10.11.0"; the page says what it is and its own version. */
    @Test fun anEngineIsNamedWithItsOwnVersion() {
        for (stored in listOf("swiftly", "jellyfin")) {
            empty()
            val net = Net()
            start(net, stored)
            var shown: ServerShown? = null
            run("the answer") { shown = app.serverShown() }
            assertEquals(stored, ServerShown("Media", "1.0.0", "Swiftly Engine", "Swiftly Engine"), shown)
            assertTrue(reachableLine(shown!!), reachableLine(shown!!).endsWith("Swiftly Engine 1.0.0"))
            staysHome(net)
        }
    }

    /** The Engine's own question gets no answer: still an Engine, with the version of the public answer, as on Apple. */
    @Test fun anEngineThatDoesNotSayItsVersionKeepsItsName() {
        start(Net().apply { engine = false })
        var shown: ServerShown? = null
        run("the answer") { shown = app.serverShown() }
        assertEquals(ServerShown("Media", "10.11.0", "Swiftly Engine", "Swiftly Engine"), shown)
    }

    /** "Konten" and "Konto wechseln": the stored kind of each account, or the note for one stored as Jellyfin; never the neighbour's. */
    @Test fun theAccountListsNameAnEngine() {
        start(Net())
        app.store.accounts = KernRules.bundleRecord(JSONObject().put("accessToken", "other").put("userID", "u2").put("userName", "second")
            .put("serverURL", "https://plain.example.de").put("kind", "jellyfin").toString(), app.store.accounts.orEmpty())
        fun lines() = accountPeople(app).associate { it.name to it.under.orEmpty().substringBefore(" \u00b7 ") }
        assertEquals(mapOf("tester" to "Swiftly Engine", "second" to "Jellyfin"), lines())

        empty()
        start(Net(), kind = "jellyfin")
        assertEquals(mapOf("tester" to "Jellyfin"), lines())
        connect()
        assertEquals("recognised at the connect", mapOf("tester" to "Swiftly Engine"), lines())
    }

    @Test fun aPlainJellyfinKeepsItsNameAndVersion() {
        start(Net().apply { engine = false }, kind = "jellyfin")
        var shown: ServerShown? = null
        run("the answer") { shown = app.serverShown() }
        assertEquals(ServerShown("Media", "10.11.0", "Jellyfin", "Jellyfin"), shown)
        assertEquals("Jellyfin", app.serverKindName())
    }

    @Test fun requestsSwitchedOffAtTheEngineAreGoneAndComeBack() {
        for (kind in listOf("swiftly", "jellyfin")) {
            empty()
            val net = Net().apply { requests = false }
            start(net, kind)
            beside("typed")
            assertTrue(app.seerrConnected.value)
            connect()
            assertFalse("$kind: still connected", app.seerrConnected.value)
            assertFalse("$kind: the switch still stands in the profile", app.rk.requestsOffered())
            assertEquals("$kind: the typed Seerr is lost", STORED, app.seerrStored())
            // No answer is not "on".
            net.silent = true
            connect()
            assertFalse("$kind: on again without an answer", app.seerrConnected.value)
            net.silent = false; net.requests = true
            connect()
            assertTrue("$kind: does not come back", app.seerrConnected.value)
            assertFalse("$kind: a typed Seerr can be disconnected", app.seerrAnsweredByEngine)
            assertTrue(app.rk.requestsOffered())
        }
    }

    /** The switch in the profile: not before the Engine answered, there with its yes, and then requests work without a sign-in. */
    @Test fun theSwitchComesWithTheEnginesYes() {
        val net = Net().apply { silent = true }
        start(net)
        assertFalse("before the first question", app.requestsOffered())
        connect()
        assertFalse("without an answer", app.requestsOffered())
        net.silent = false
        connect()
        assertTrue(app.requestsOffered())
        assertTrue("there, but it does nothing", app.seerrConnected.value)
        net.requests = false
        connect()
        assertFalse(app.requestsOffered())
    }

    /** Not reached at the start, the row of a Seerr of one's own stands; the Engine's late no takes it. A plain Jellyfin keeps it. */
    @Test fun aLateNoTakesTheRowOfOnesOwnSeerr() {
        for (engine in listOf(true, false)) {
            empty()
            val net = Net().apply { silent = true; requests = false; this.engine = engine }
            start(net, if (engine) "swiftly" else "jellyfin")
            beside("typed")
            connect()
            assertTrue("engine $engine: nobody answered yet", app.requestsOffered())
            net.silent = false
            connect()
            assertEquals("engine $engine", !engine, app.requestsOffered())
            assertEquals("the typed Seerr is lost", STORED, app.seerrStored())
        }
    }

    @Test fun aFoundSeerrGivesWayToTheEngine() {
        for (kind in listOf("swiftly", "jellyfin")) {
            empty()
            val net = Net()
            start(net, kind)
            beside("found")
            connect()
            assertEquals("$kind: the found session is still there", null, app.seerrStored())
            assertTrue("$kind: not connected", app.seerrConnected.value)
            assertEquals(MEDIA, app.seerrAddress())
            staysHome(net)
        }
    }

    @Test fun aTypedSeerrStaysAsItIs() {
        for (kind in listOf("swiftly", "jellyfin")) {
            empty()
            val net = Net()
            start(net, kind)
            beside("typed")
            connect()
            assertEquals(STORED, app.seerrStored())
            assertEquals(BESIDE, app.seerrAddress())
            assertTrue(app.seerrConnected.value)
            staysHome(net)
        }
    }

    /**
     * F-588. It says itself that the session is over: the Engine answers instead. What is stored stays, nothing is told to the sync, the
     * next start ends the same way, and a sign-in there makes it count again.
     */
    @Test fun aRefusedSeerrGivesWayToTheEngine() {
        for (kind in listOf("swiftly", "jellyfin")) {
            empty()
            val net = Net().apply { besideRefuses = true }
            start(net, kind)
            beside("typed")
            repeat(2) { round ->
                if (round > 0) start(net, kind)
                var told = 0
                app.seerrChanged = { told++ }
                connect()
                assertTrue("$kind, start $round: no requests", app.seerrConnected.value)
                assertTrue("$kind, start $round: not the Engine", app.seerrAnsweredByEngine)
                assertEquals(MEDIA, app.seerrAddress())
                assertEquals("$kind: the stored connection is lost", STORED, app.seerrStored())
                net.asked.clear()
                check()
                assertTrue("$kind: the Engine's answer does not count", app.seerrConnected.value && app.seerrCarries.value)
                assertEquals(0, told)
                staysHome(net)
                assertTrue("the Seerr session went to the Engine", net.asked.none { (url, cookie) -> url.startsWith("$MEDIA/") && "beside" in cookie })
            }
            app.seerrRemember("""{"adresse":"$BESIDE","keks":"connect.sid=new"}""")
            assertEquals("$kind: the sign-in does not count", BESIDE, app.seerrAddress())
            assertFalse(app.seerrAnsweredByEngine)
        }
    }

    /** No answer is no refusal. */
    @Test fun aSilentSeerrOfOnesOwnStays() {
        val net = Net().apply { besideSilent = true }
        start(net)
        beside("typed")
        connect(); check()
        assertEquals(BESIDE, app.seerrAddress())
        assertTrue(app.seerrConnected.value)
        assertFalse(app.seerrAnsweredByEngine)
        staysHome(net)
    }

    /** No answer at the start, a refusal later: the Engine answers without a new start; nothing is asked during a film. */
    @Test fun aSeerrThatWasSilentAtTheStartIsAskedAgain() {
        val net = Net().apply { besideSilent = true }
        start(net)
        beside("typed")
        connect()
        assertEquals(BESIDE, app.seerrAddress())
        net.besideSilent = false; net.besideRefuses = true
        app.play.value = PlayRequest("film", null)
        run("during a film") { app.requestsFollow(0) }
        assertFalse("asked during a film", app.seerrAnsweredByEngine)
        app.play.value = null
        run("the next question") { app.requestsFollow(0); app.seerrChecking?.join() }
        assertTrue("the Engine does not answer", app.seerrConnected.value && app.seerrAnsweredByEngine)
        assertEquals("the stored connection is lost", STORED, app.seerrStored())
        staysHome(net)
    }

    @Test fun aGoodSeerrIsNotAskedEveryMinute() {
        val net = Net()
        start(net)
        beside("typed")
        connect()
        run("the first question") { app.requestsFollow(0) }
        net.asked.clear()
        run("the next question") { app.requestsFollow(0) }
        assertEquals(emptyList<Pair<String, String>>(), net.asked.toList())
        assertEquals(BESIDE, app.seerrAddress())
    }

    /** Switched on or off at the Engine while the app is open: heard at the next question, a minute after the last one. */
    @Test fun requestsSwitchedWhileTheAppIsOpen() {
        for (own in listOf(false, true)) {
            empty()
            val net = Net().apply { requests = false; besideRefuses = true }
            start(net)
            if (own) beside("typed")
            connect()
            assertFalse(app.seerrConnected.value)
            net.requests = true
            run("a question too soon") { app.requestsFollow(60_000) }
            assertFalse("asked again at once", app.seerrConnected.value)
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofSeconds(61))
            run("the next question") { app.requestsFollow(60_000); app.seerrChecking?.join() }
            assertTrue("own Seerr $own: not heard", app.seerrConnected.value && app.seerrAnsweredByEngine)
            net.requests = false
            run("switched off") { app.requestsFollow(0) }
            assertFalse("own Seerr $own: still there", app.seerrConnected.value)
        }
    }

    @Test fun aPlainJellyfinIsNoRequestServer() {
        val net = Net().apply { engine = false }
        start(net, kind = "jellyfin")
        connect()
        assertFalse(app.seerrAtEngine())
        assertFalse(app.seerrConnected.value)
        assertEquals(emptyList<Pair<String, String>>(), net.asked.toList())
        beside("found")
        connect()
        assertEquals("the found Seerr of a Jellyfin server is lost", STORED, app.seerrStored())
        assertTrue(app.seerrConnected.value)
    }

    /** The requests side hides at Seerr's own no and at nothing else, and is back with the next yes. */
    @Test fun onlyAClearRefusalHidesTheRequests() {
        for ((source, address) in listOf("typed" to BESIDE, "typed" to BESIDE_TLS, "found" to BESIDE_TLS)) {
            empty()
            val net = Net().apply { engine = false; beside = address }
            start(net, kind = "jellyfin")
            val session = beside(source, address)
            connect()
            assertTrue("$source: not there", app.seerrConnected.value)
            net.besideSilent = true
            connect(); check()
            assertTrue("$source: gone without an answer", app.seerrConnected.value)
            net.besideSilent = false; net.besideRefuses = true
            connect()
            assertFalse("$source: still there although Seerr refused", app.seerrConnected.value)
            assertEquals("$source: the session is lost", session, app.seerrStored())
            app.seerrLoad()
            assertFalse("$source: back without a sign-in", app.seerrConnected.value)
            net.besideRefuses = false
            check()
            assertTrue("$source: does not come back", app.seerrConnected.value && app.seerrCarries.value)
        }
    }

    /**
     * One the search found on http next to a media server on https, refused: it is given up and the page asks by hand, since the
     * password never goes there by itself (the core's `an_ended_session_of_a_found_http_address_asks_by_hand`). No answer ends nothing.
     */
    @Test fun aRefusedSessionOfAFoundHttpAddressIsGivenUp() {
        val net = Net().apply { engine = false }
        start(net, kind = "jellyfin")
        beside("found")
        connect()
        assertTrue(app.seerrConnected.value)
        net.besideSilent = true
        connect(); check()
        assertTrue("gone without an answer", app.seerrConnected.value)
        assertEquals("the session is lost without an answer", STORED, app.seerrStored())
        net.besideSilent = false; net.besideRefuses = true
        connect()
        assertFalse("still there although Seerr refused", app.seerrConnected.value)
        assertEquals("kept although nothing can sign in there by itself", null, app.seerrStored())
        assertFalse("the app's own doing counts as a disconnect", app.seerrDisconnected())
    }

    /** Signed in again after a refusal: there at once. */
    @Test fun aSignInAfterARefusalBringsTheRequestsBack() {
        val net = Net().apply { engine = false; besideRefuses = true }
        start(net, kind = "jellyfin")
        beside("typed")
        connect()
        assertFalse(app.seerrConnected.value)
        app.seerrRemember("""{"adresse":"$BESIDE","keks":"connect.sid=new"}""")
        assertTrue("hidden although signed in again", app.seerrConnected.value)
    }

    /**
     * F-589. "Verbindung trennen" in the automatic mode lasts, on the phone's page and the television's: nothing signs in again, also after a
     * new start and with the media server's password back. A sign-in by the person ends that.
     */
    @Test fun aDisconnectInTheAutomaticModeLasts() {
        for (tv in listOf(false, true)) {
            empty()
            val net = Net().apply { engine = false }
            start(net, kind = "jellyfin")
            beside("typed")
            fun password() = VaultSeerrPassword(app.store, app.seerrServer(), "tester").remember("made-up")
            fun opened() = SeerrSetupHost(app, app.applicationRun).also { host -> run("the page") { host.openLinked(SeerrMode.AUTO) } }
            password()
            val host = opened()
            assertEquals("signed in, otherwise this proves nothing", LinkState.SIGNED_IN, host.link?.state)
            if (tv) host.disconnect {} else host.disconnectLinked {}
            run("the page after it") { while (host.working) delay(10) }
            assertEquals(null, app.seerrStored())
            assertTrue("the address is gone", app.store.rememberValue("seerrServer|$MEDIA") != null)
            net.asked.clear()
            password(); opened()
            start(net, kind = "jellyfin")
            password(); connect(); opened()
            assertTrue("signed in by itself: ${net.asked}", net.asked.none { (url, _) -> "/auth/" in url && !url.endsWith("/auth/me") })
            assertFalse(app.seerrConnected.value)
            assertEquals(null, app.seerrStored())
            app.seerrRemember(STORED)
            assertTrue("a sign-in by the person does not count", app.seerrConnected.value && !app.seerrDisconnected())
        }
    }

    /** F-590: the address page of the sign-in names the start of an Engine; any other 503 stays an error with its number. */
    @Test fun aStartingServerIsNamedAtTheSignIn() {
        language("de")
        // The core remembers a start for a while, and a bare 503 does not end it: that one goes first.
        for (starts in listOf(false, true)) {
            empty()
            val net = Net()
            start(net)
            net.unavailable = starts
            val flow = LoginFlowRun(app, LoginFlowEntry.FirstRun, app.applicationRun, {})
            flow.begin()
            flow.send(LoginFlowIntent.PickKind(ServerKind.JELLYFIN))
            flow.send(LoginFlowIntent.EditAddress(MEDIA))
            flow.send(LoginFlowIntent.Connect)
            run("the check") { while (flow.state.step == LoginFlowStep.CHECKING) delay(10) }
            assertEquals(LoginFlowStep.UNREACHABLE, flow.state.step)
            assertEquals(translated(if (starts) "Der Server startet gerade" else "Der Server hat die Anfrage abgelehnt"), flow.state.title)
            assertEquals(!starts, "503" in flow.state.line.orEmpty())
        }
    }

    /** The Seerr page on an Engine that answers the requests itself. */
    private fun page(): SeerrSetupHost {
        val host = SeerrSetupHost(app, app.applicationRun)
        run("the page") { host.openLinked(SeerrMode.MANUAL) }
        return host
    }

    private fun SeerrSetupHost.signsIn(way: SignInMethod) {
        method = way
        signIn(BESIDE, "", "tester", "a@example.de", "other") {}
        run("the sign-in") { while (working) delay(10) }
    }

    private fun engineAnswers(host: SeerrSetupHost) {
        assertTrue("not connected", app.seerrConnected.value && app.seerrAnsweredByEngine)
        assertTrue("the profile no longer says it is signed in", app.seerrCarries.value)
        assertEquals(MEDIA, app.seerrAddress())
        assertEquals(null, app.seerrStored())
        assertEquals(LinkState.SIGNED_IN, host.link?.state)
    }

    /** "Adresse ändern" opens the form and ends nothing: left again, or after a refused sign-in, the Engine still answers. */
    @Test fun anotherAddressNextToTheEngineEndsNothing() {
        val net = Net()
        start(net)
        connect()
        val host = page()
        assertTrue(host.connected)
        host.editAddress()
        assertFalse(host.connected)
        assertEquals(SetupEntry.ASK_ADDRESS, host.info?.entry)
        engineAnswers(host)
        host.signsIn(SignInMethod.JELLYFIN)
        assertTrue("no word about the refusal", host.info?.error != null)
        assertEquals(SetupEntry.ASK_ADDRESS, host.info?.entry)
        assertEquals(null, app.store.rememberValue("seerrServer|$MEDIA"))
        engineAnswers(host)
        val again = page()
        assertTrue(again.connected)
        engineAnswers(again)
        staysHome(net)
    }

    /** A sign-in that worked takes over; disconnected, on the phone's page or the television's, the Engine answers again. */
    @Test fun aSeerrOfOnesOwnTakesOverFromTheEngine() {
        for (tv in listOf(false, true)) {
            empty()
            val net = Net()
            start(net)
            connect()
            val host = page()
            host.editAddress()
            host.signsIn(SignInMethod.LOCAL)
            assertTrue(host.connected && app.seerrConnected.value && app.seerrCarries.value)
            assertFalse(app.seerrAnsweredByEngine)
            assertEquals(BESIDE, app.seerrAddress())
            assertTrue(app.seerrStored() != null)
            host.working = true
            // The television's button stands until the page has asked again: a second press changes nothing.
            if (tv) repeat(2) { host.disconnect {} } else host.disconnectLinked {}
            run("the page after it") { while (host.working) delay(10) }
            assertTrue(host.connected)
            engineAnswers(host)
            staysHome(net)
        }
    }

    private companion object {
        const val TOKEN = "made-up-token"
        const val MEDIA = "https://media.example.de"
        const val BESIDE = "http://media.example.de:5055"
        const val BESIDE_TLS = "https://media.example.de:5055"
        const val STORED = """{"adresse":"$BESIDE","keks":"connect.sid=beside"}"""
    }
}
