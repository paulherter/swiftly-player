package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import android.os.Looper
import android.os.SystemClock
import android.widget.FrameLayout
import androidx.compose.ui.graphics.GraphicsContext
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import de.paulherter.swiftly.rustcore.SettingsFacts
import de.paulherter.swiftly.rustcore.SettingsIntent
import de.paulherter.swiftly.rustcore.SettingsPlatform
import de.paulherter.swiftly.rustcore.SyncKind
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.rustcore.settingsSyncEntries
import de.paulherter.swiftly.rustcore.SyncEntry
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okhttp3.mockwebserver.SocketPolicy
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * F-405: what the settings sync writes belongs to the profile it was set in. The app's own switch and sign-out run over the real
 * core against a server that keeps one document per account; every write is checked for whose values it carries.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class ProfileSwitchSyncTest {
    private class Write(val user: String, val token: String, val prefs: JSONObject)

    private val docs = ConcurrentHashMap<String, String>()
    private val writes = CopyOnWriteArrayList<Write>()
    /** Every audio language each account ever had: seeded on the server or chosen on the device while it was in front. */
    private val chosen = mapOf("anna" to mutableSetOf("deu"), "ben" to mutableSetOf("fra"), "carla" to mutableSetOf("ita"))
    @Volatile private var away = false
    /** Holds the answers this matches until [release]. */
    @Volatile private var held: ((RecordedRequest) -> Boolean)? = null
    private val gate = CountDownLatch(1)
    private val reached = CountDownLatch(1)
    private val calls = java.util.concurrent.atomic.AtomicInteger()
    private val log = CopyOnWriteArrayList<String>()

    private val server = MockWebServer()
    private lateinit var app: SwiftlyApplication

    private fun doc(language: String) =
        """{"CustomPrefs":{"swiftly.tonSprache":"$language","swiftly.changed":"1000000"}}"""

    @Before fun start() {
        docs["anna"] = doc("deu"); docs["ben"] = doc("fra"); docs["carla"] = doc("ita")
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                calls.incrementAndGet(); log += "${request.method} ${request.path} front=${runCatching { app.accountId() }.getOrNull()} away=$away"
                if (away) return MockResponse().setSocketPolicy(SocketPolicy.DISCONNECT_AT_START)
                if (held?.invoke(request) == true) { reached.countDown(); gate.await(20, TimeUnit.SECONDS) }
                val path = request.path.orEmpty()
                if (path.startsWith("/DisplayPreferences/swiftly")) {
                    val user = request.requestUrl!!.queryParameter("userId")!!
                    if (request.method != "POST") return MockResponse().setBody(docs.getValue(user))
                    val body = request.body.readUtf8()
                    val token = Regex("Token=\"([^\"]*)\"").find(request.getHeader("Authorization").orEmpty())?.groupValues?.get(1).orEmpty()
                    writes += Write(user, token, JSONObject(body).getJSONObject("CustomPrefs"))
                    docs[user] = body
                    return MockResponse().setResponseCode(204)
                }
                if (path.startsWith("/System/Info")) return MockResponse().setBody("""{"ServerName":"Test","Version":"10.11.0","Id":"s1"}""")
                if (path.startsWith("/Sessions/Logout")) return MockResponse().setResponseCode(204)
                return MockResponse().setResponseCode(404)
            }
        }
        server.start()
        SystemClock.setCurrentTimeMillis(java.time.Instant.now().toEpochMilli())

        boot(context = RuntimeEnvironment.getApplication())
        app.store.accounts = KernRules.bundleRecord(session("anna"), KernRules.bundleRecord(session("ben"), ""))
        opened()
        app.settingsSync.request(null)
        settle()
        assertEquals("anna", app.accountId())
        assertEquals("deu", app.settings.audioLanguage)
    }

    /** The app without `onCreate`: no Keystore, billing or guide here, but its own store, settings, core and account switch. */
    private fun boot(context: Context) {
        app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        val store = Store(context)
        val secrets = AndroidSecretStore(SharedStringPrefs(context.getSharedPreferences("swiftly", Context.MODE_PRIVATE)),
            GcmSealer { SecretKeySpec(ByteArray(32), "AES") })
        store.put("secrets", secrets); store.put("stored", StoredAccounts(secrets) { true })
        app.put("store", store)
        app.put("settings", Settings(store))
        app.settings.serverKey = { app.activeServer().orEmpty().lowercase().trimEnd('/') }
        app.put("rk", RustKern(app))
        app.settings.coreSwitchesChanged = { told = stored() }
        told = stored()
    }

    /** As `onCreate` does with the accounts it finds. */
    private fun opened() {
        app.settingsSync.scopeProfileSlots(); app.settingsSync.attach()
        assertTrue(app.sessionAgainFromSet())
    }

    /** What the store held when the core was last told to take its own switches from it. */
    private var told: Map<String, String?> = emptyMap()

    @After fun stop() {
        println(log.joinToString("\n", "== calls\n")); writes.forEach { println("write ${it.user} ${it.token} ${it.prefs}") }
        gate.countDown(); AccountSwitchTransition.screen = null; server.shutdown() }

    private fun Any.put(field: String, value: Any) =
        javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    private fun session(user: String) = JSONObject().put("accessToken", "token-$user").put("userID", user).put("userName", user)
        .put("serverURL", server.url("/").toString().trimEnd('/')).put("kind", "jellyfin").toString()

    private fun pump(ms: Long) { shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(ms)); Thread.sleep(10) }

    private fun syncField(name: String): Any? =
        SettingsSyncRun::class.java.getDeclaredField(name).apply { isAccessible = true }.get(app.settingsSync)

    /**
     * Lets [ms] pass on the app's clock, then waits (real time) until nothing is under way: no run, none waiting, and the server
     * was not asked for half a second. While a call is held ([calls] stands still with a run open) only the time passes.
     */
    private fun settle(ms: Long = 6000) {
        pass(ms)
        if (held != null) return
        var quiet = realNanos(); var seen = calls.get(); val end = quiet + 15_000_000_000L
        while (realNanos() - quiet < 500_000_000L) {
            check(realNanos() < end) { "the sync never came to rest" }
            pump(20)
            if (calls.get() != seen || syncField("running") == true || syncField("waiting") != null) { seen = calls.get(); quiet = realNanos() }
        }
    }

    /** Only lets [ms] pass on the app's clock; a write that waits longer than that is still waiting. */
    private fun pass(ms: Long) = repeat((ms / 100).toInt()) { pump(100) }

    /** The real clock: Robolectric replaces `System.nanoTime` with the app's. */
    private fun realNanos(): Long = java.time.Instant.now().let { it.epochSecond * 1_000_000_000L + it.nano }

    private fun identifier(user: String): String {
        val servers = org.json.JSONArray(KernRules.bundleOverview(app.store.accounts!!))
        for (i in 0 until servers.length()) servers.getJSONObject(i).getJSONArray("konten").let { all ->
            for (k in 0 until all.length()) if (all.getJSONObject(k).getString("name") == user) return all.getJSONObject(k).getString("kennung")
        }
        error("no account $user")
    }

    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    private fun switchTo(user: String) {
        val done: Deferred<Boolean> = app.applicationRun.async { app.switchAccountNow(identifier(user)) }
        var rounds = 0
        while (!done.isCompleted && rounds++ < 500) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(5) }
        assertTrue("switch to $user", done.isCompleted && done.getCompleted())
        assertEquals(user, app.accountId())
        connect()
    }

    /** What the main view does once the server of the account in front has answered (`postConnect`), without the downloads. */
    private fun connect() {
        app.applicationRun.launch {
            app.serverNameLoad()
            if (app.serverName.value == null) return@launch
            app.settingsSync.rebind(); app.settingsSync.request(null)
        }
    }

    private fun choose(language: String) {
        chosen.getValue(app.accountId()) += language
        app.settings.audioLanguage = language
    }

    private fun onServer(user: String): JSONObject = JSONObject(docs.getValue(user)).getJSONObject("CustomPrefs")

    /** Red as soon as one account's values reach the other account's document, on the way or at the end. */
    private fun everyWriteCarriesItsOwnProfile() {
        for ((n, w) in writes.withIndex()) {
            assertEquals("write $n went out with another account's sign-in", "token-${w.user}", w.token)
            val language = w.prefs.optString("swiftly.tonSprache")
            assertTrue("write $n for ${w.user} carries $language", language in chosen.getValue(w.user))
        }
        for (user in docs.keys) assertTrue("$user holds ${onServer(user)}", onServer(user).getString("swiftly.tonSprache") in chosen.getValue(user))
    }

    private fun hold(match: (RecordedRequest) -> Boolean) { held = match }
    private fun waitUntilHeld() {
        var rounds = 0
        while (reached.count > 0 && rounds++ < 400) { shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(20)); Thread.sleep(5) }
        assertEquals("the call that is held was never made", 0, reached.count)
    }
    private fun release() { held = null; gate.countDown() }
    private fun settingsCall(user: String, method: String): (RecordedRequest) -> Boolean =
        { it.method == method && it.path.orEmpty().startsWith("/DisplayPreferences/swiftly?userId=$user") }

    @Test fun thereAndBackKeepsBothProfiles() {
        choose("spa"); app.settings.endTimeInPlayer = true
        settle()
        assertEquals("spa", onServer("anna").getString("swiftly.tonSprache"))
        for (user in listOf("ben", "anna", "ben")) {
            switchTo(user); settle()
            assertEquals(if (user == "anna") "spa" else "fra", app.settings.audioLanguage)
        }
        assertEquals("true", onServer("anna").getString("swiftly.endzeitImPlayer"))
        everyWriteCarriesItsOwnProfile()
        assertTrue("ben never touched the end time: ${onServer("ben")}", onServer("ben").optString("swiftly.endzeitImPlayer", "false") == "false")
        assertEquals(false, app.settings.endTimeInPlayer)
    }

    /** The core holds some switches itself, the delete lock among them: they are the new profile's as soon as it is in front. */
    @Test fun theCoresOwnSwitchesFollowTheProfile() {
        val taken = mutableListOf<String?>()
        app.settings.coreSwitchesChanged = { taken += app.store.rememberValue("loeschenSperren") }
        app.store.remember("loeschenSperren", "1"); settle()
        taken.clear(); away = true
        switchTo("ben")
        assertTrue("the core was not told: $taken", taken.isNotEmpty())
        assertTrue("ben has no lock: $taken", taken.last() != "1")
        taken.clear()
        switchTo("anna")
        assertEquals("anna's lock is back in the core", "1", taken.lastOrNull())
    }

    /** Switched on at another device while this app runs, the settings page never opened: the lock counts here at once. */
    @Test fun aLockFromAnotherDeviceCountsAtOnce() {
        val taken = mutableListOf<String?>()
        app.settings.coreSwitchesChanged = { taken += app.store.rememberValue("loeschenSperren") }
        docs["anna"] = """{"CustomPrefs":{"swiftly.tonSprache":"deu","swiftly.loeschenSperren":"true","swiftly.changed":"2000000"}}"""
        val asked = app.settings.coreSwitchesTaken()
        app.settingsSync.request(null); settle()
        assertEquals("the core was not told: $taken", "1", taken.lastOrNull())
        assertTrue("an open title page is not told to ask for its delete entry again", app.settings.coreSwitchesTaken() > asked)
    }

    // MARK: Every setting of a profile, also the ones to come

    /** Synced keys this list cannot carry, each with the test that does. */
    private val elsewhere = mapOf("seerrServer" to "the access lives in the vault, not in the settings: theSeerrAccessStaysInTheVault")
    /** Never copied to a second profile at an update: they name the way to a person's own service (`NEVER_INHERITED` in the core). */
    private val ownOnly = setOf("seerrModus", "droppedneedleServer")
    private val entries by lazy { settingsSyncEntries().filter { it.name !in elsewhere } }

    /** Two valid values of every synced key, as they travel. A new key gets its values by its kind; one that needs a special form is red until it has it here. */
    private fun travels(e: SyncEntry, second: Boolean): String {
        val n = if (second) 72 else 71
        return when (e.name) {
            "utAussehen" -> KernRules.subtitleLookNormalise(if (second) """{"background":true,"shadow":true}""" else """{"background":true,"shadow":false}""")
            "startBibliotheken" -> """[{"id":"$n","sammlung":$second}]"""
            else -> when (e.kind) {
                SyncKind.BOOL -> (!second).toString()
                SyncKind.INT -> "$n"
                SyncKind.TEXT -> "t$n"
                SyncKind.LIST -> """["$n"]"""
                SyncKind.JSON -> """{"a":"$n"}"""
            }
        }
    }

    private fun key(e: SyncEntry) = if (e.perServer) e.name + "|" + app.settings.serverKey() else e.name
    private fun kept(e: SyncEntry, second: Boolean) =
        travels(e, second).let { if (e.kind == SyncKind.BOOL) (if (it == "true") "1" else "0") else it }
    private fun stored(): Map<String, String?> = entries.associate { it.name to app.store.rememberValue(key(it)) }

    /** Another device of [user] set every key. */
    private fun setElsewhere(user: String, second: Boolean, changed: Long) {
        val prefs = JSONObject().put("swiftly.changed", "$changed")
        entries.forEach { prefs.put("swiftly.${it.name}", travels(it, second)) }
        docs[user] = JSONObject().put("CustomPrefs", prefs).toString()
    }

    /** The server's answer about the account (`accountPreGiftFetch`): never stored, emptied and asked again at every switch and start. */
    private val answers = setOf("getNextAutomaticAccount", "getDownloadRightAccount", "getConvertAllowedAccount", "getDownloadQualityAccount")

    /** Everything a page can read from the settings: every getter, found by reflection. */
    private fun Settings.shown(): Map<String, Any?> = Settings::class.java.methods
        .filter { it.declaringClass == Settings::class.java && it.parameterCount == 0 && (it.name.startsWith("get") || it.name.startsWith("is")) }
        .filter { it.name != "getServerKey" && it.name != "getCoreSwitchesChanged" } // set by the app, no values
        .filter { it.name !in answers }
        .associate { it.name to it.invoke(this) }
        .also { assertTrue("only ${it.size} settings found", it.size > 30) }

    /**
     * The store holds exactly these values, and nothing the app works with is older than the store: the running settings are the ones
     * a start would read (a switch is a restart), the core was told its own switches, and the Live TV pages hide the same channels.
     */
    private fun holds(where: String, wanted: (SyncEntry) -> String?) {
        val wrong = entries.mapNotNull { e ->
            val here = app.store.rememberValue(key(e))
            if (here == wanted(e)) null else "${e.name} (${e.kind}): wanted ${wanted(e)}, here $here"
        }
        assertTrue("$where, the store:\n" + wrong.joinToString("\n"), wrong.isEmpty())
        val fresh = Settings(app.store).also { it.serverKey = app.settings.serverKey }.shown()
        val old = app.settings.shown().filter { (name, value) -> fresh[name] != value }.map { "${it.key}: ${it.value}, a start reads ${fresh[it.key]}" }
        assertTrue("$where, the running app:\n" + old.joinToString("\n"), old.isEmpty())
        val untold = stored().filter { told[it.key] != it.value }.map { "${it.key}: told ${told[it.key]}, stored ${it.value}" }
        assertTrue("$where, the core's switches:\n" + untold.joinToString("\n"), untold.isEmpty())
        val hidden = org.json.JSONArray(app.store.rememberValue("liveVersteckt|" + app.settings.serverKey()) ?: "[]")
        assertEquals("$where, hidden channels", (0 until hidden.length()).map { hidden.getString(it) }, hiddenChannels().read())
    }

    /** A synced key without two different valid values proves nothing: it is red here, not silently left out. */
    @Test fun everySyncedSettingHasTwoValues() {
        assertEquals("an exception is gone from the core", elsewhere.keys, elsewhere.keys.intersect(settingsSyncEntries().map { it.name }.toSet()))
        for (e in entries) assertTrue("${e.name}: twice ${travels(e, true)}", travels(e, false) != travels(e, true))
    }

    /** Set on another device while this one runs, there and back: in the store and in what the pages read. */
    @Test fun everySyncedSettingReachesTheDevice() {
        for ((round, second) in listOf(false, true, false).withIndex()) {
            // Newer than anything this device wrote itself meanwhile (the joined dismissed messages go back to the server).
            setElsewhere("anna", second, System.currentTimeMillis() + 60_000L * (round + 1))
            connect(); settle()
            // The dismissed messages of two devices are joined, never replaced.
            holds("round $round") { if (it.name == "seerrArrivalDismissed" && round > 0) """["71","72"]""" else kept(it, second) }
        }
    }

    /**
     * F-417: Seerr's two Home switches and the cards dismissed elsewhere are read from the store, not from [Settings]. A page that
     * already stands ([derivedStateOf] reads again only when told, as a composition does) shows the other device's choice.
     */
    @Test fun anOpenPageFollowsTheSeerrChoicesOfAnotherDevice() {
        val page = androidx.compose.runtime.derivedStateOf {
            Triple(seerrArrivalOn(app), seerrRequestsOn(app), dismissedRead(app))
        }
        assertEquals("before", Triple(true, false, emptyList<Long>()), page.value)
        docs["anna"] = JSONObject().put("CustomPrefs", JSONObject().put("swiftly.changed", "${System.currentTimeMillis() + 60_000L}")
            .put("swiftly.seerrArrivalHint", "false").put("swiftly.seerrRequestsRail", "true").put("swiftly.seerrArrivalDismissed", "[\"71\"]")).toString()
        connect(); settle()
        assertEquals("the store took it", false to true, (app.store.rememberValue("seerrArrivalHint") != "0") to (app.store.rememberValue("seerrRequestsRail") == "1"))
        assertEquals("the open page", Triple(false, true, listOf(71L)), page.value)
    }

    /** F-418: a card closed here reaches the account, and one closed under an older version (ids with commas) is not lost to a pull. */
    @Test fun aClosedArrivalTravelsAndAnOldOneStays() {
        dismissedWrite(app, listOf(71L)); settle()
        assertEquals("""["71"]""", onServer("anna").opt("swiftly.seerrArrivalDismissed").toString())
        app.store.plain.put("seerrArrivalDismissed", "70,71")
        assertEquals(listOf(70L, 71L), dismissedRead(app))
        boot(app.baseContext); opened()
        docs["anna"] = JSONObject().put("CustomPrefs", JSONObject().put("swiftly.changed", "${System.currentTimeMillis() + 60_000L}")
            .put("swiftly.seerrArrivalDismissed", """["72"]""")).toString()
        connect(); settle()
        assertEquals(listOf(70L, 71L, 72L), dismissedRead(app))
    }

    /** F-418: the closed cards an older version left belong to the profile they lay under, through switches and starts, without the server's help. */
    @Test fun oldClosedArrivalsStayWithTheirProfile() {
        away = true
        app.store.plain.put("seerrArrivalDismissed", "70,71")
        boot(app.baseContext); opened()
        switchTo("ben"); assertEquals("ben has none of anna's", emptyList<Long>(), dismissedRead(app))
        app.store.plain.put("seerrArrivalDismissed", "80")
        repeat(2) {
            for ((user, ids) in listOf("anna" to listOf(70L, 71L), "ben" to listOf(80L))) {
                switchTo(user); assertEquals(user, ids, dismissedRead(app))
                boot(app.baseContext); opened()
                assertEquals("$user, after a start", ids, dismissedRead(app))
            }
        }
    }

    /** One profile, the other, and back, then a restart in each: always that profile's own values, without the server's help. */
    @Test fun everySettingStaysWithItsProfile() {
        setElsewhere("anna", false, 2_000_000); setElsewhere("ben", true, 2_000_000)
        connect(); settle()
        holds("anna") { kept(it, false) }
        switchTo("ben"); settle()
        holds("ben") { kept(it, true) }
        away = true
        for (user in listOf("anna", "ben", "anna", "ben")) {
            switchTo(user)
            holds("$user, right after the switch") { kept(it, user == "ben") }
            settle()
            holds("$user, later") { kept(it, user == "ben") }
            boot(app.baseContext); opened()
            assertEquals(user, app.accountId())
            holds("$user, after a restart") { kept(it, user == "ben") }
        }
        assertEquals("nobody changed anything", emptyList<String>(), writes.map { it.user })
    }

    /** From 1.1.0, where every setting belonged to the device: both profiles keep all of them, but one person's own services. */
    @Test fun everySettingOutlivesTheUpdateFromTheFirstVersion() {
        for (second in listOf(false, true)) {
            val plain = app.store.plain
            for (key in plain.keys()) if (key.startsWith("einstellungenSync") || key.startsWith("profileSlots") || "Parked" in key || "Kept" in key) plain.remove(key)
            entries.forEach { plain.put(key(it), kept(it, second)) }
            away = true
            val first = app.accountId()
            boot(app.baseContext); opened()
            holds("$first, first start") { kept(it, second) }
            for (user in listOf("ben", "anna", "ben", "anna")) {
                if (user == app.accountId()) continue
                switchTo(user)
                holds("$user after the update") { if (user != first && it.name in ownOnly) null else kept(it, second) }
            }
            if (second) return
            switchTo("ben")
        }
    }

    /** The settings pages write through the core; that is a change of the user's like any other. */
    @Test fun aSwitchOnTheSettingsPageReachesTheServerAndStays() {
        val facts = SettingsFacts(
            platform = SettingsPlatform.PHONE, seerr = false, settingsSync = true, downloads = false, server = app.settings.serverKey(),
            serverName = null, serverVersion = null, canConvert = false, watchersPlugin = false, landscapeLockPossible = true,
            seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
            accountNextAuto = null, libraries = emptyList())
        app.rk.core().settingsVmNative(app.store.forCore(), "de", facts).send(SettingsIntent.SetSwitch("introAbspannAuto", true))
        app.settings.reloadAll()
        assertEquals("the page's write is stored", true, app.settings.introOutroAutomatic)
        settle()
        assertEquals("one change, one write, to the account in front", listOf("anna"), writes.map { it.user })
        switchTo("ben"); settle()
        assertEquals("ben never touched it", false, app.settings.introOutroAutomatic)
        switchTo("anna"); settle()
        assertEquals("on the device", true, app.settings.introOutroAutomatic)
        assertEquals("on the server", "true", onServer("anna").optString("swiftly.introAbspannAuto"))
        everyWriteCarriesItsOwnProfile()
    }

    /** Another device wrote: taking that over, and moving the profiles' values at a switch, is no change of the user's. */
    @Test fun whatComesFromTheServerIsNotWrittenBack() {
        docs["anna"] = """{"CustomPrefs":{"swiftly.tonSprache":"por","swiftly.introAbspannAuto":"true","swiftly.changed":"2000000"}}"""
        chosen.getValue("anna") += "por"
        connect(); settle()
        assertEquals("por", app.settings.audioLanguage)
        assertEquals(true, app.settings.introOutroAutomatic)
        for (user in listOf("ben", "anna", "ben", "anna")) { switchTo(user); settle() }
        assertEquals("por", app.settings.audioLanguage)
        assertEquals("nobody changed anything", emptyList<String>(), writes.map { it.user })
    }

    @Test fun aSwitchWhileTheServerIsStillAsked() {
        hold(settingsCall("anna", "GET"))
        choose("spa")
        waitUntilHeld()
        switchTo("ben"); settle(1000)
        release(); settle()
        assertEquals("fra", app.settings.audioLanguage)
        switchTo("anna"); settle()
        assertEquals("spa", app.settings.audioLanguage)
        everyWriteCarriesItsOwnProfile()
        assertEquals("spa", onServer("anna").getString("swiftly.tonSprache"))
    }

    @Test fun aSwitchWhileTheChangeIsBeingWritten() {
        hold(settingsCall("anna", "POST"))
        choose("spa")
        waitUntilHeld()
        switchTo("ben"); settle(1000)
        release(); settle()
        assertEquals("fra", app.settings.audioLanguage)
        switchTo("anna"); settle()
        assertEquals("spa", app.settings.audioLanguage)
        everyWriteCarriesItsOwnProfile()
    }

    /** The write waits two seconds; the profile is left before that. */
    @Test fun aChangeRightBeforeTheSwitchIsKept() {
        choose("spa")
        pass(500)
        assertTrue("the write still waits", syncField("waiting") != null)
        switchTo("ben"); settle()
        assertEquals("fra", app.settings.audioLanguage)
        everyWriteCarriesItsOwnProfile()
        switchTo("anna"); settle()
        assertEquals("on the device", "spa", app.settings.audioLanguage)
        assertEquals("on the server", "spa", onServer("anna").getString("swiftly.tonSprache"))
        everyWriteCarriesItsOwnProfile()
    }

    /** A sign-out waits for the server while the next account is already the current one. */
    @Test fun aSignOutWithTheServerSlowToAnswer() {
        hold { it.path.orEmpty().startsWith("/Sessions/Logout") }
        choose("spa")
        app.signOff()
        waitUntilHeld()
        settle()
        release(); settle()
        assertEquals("ben", app.accountId())
        connect(); settle()
        assertEquals("fra", app.settings.audioLanguage)
        everyWriteCarriesItsOwnProfile()
    }

    /** A further account is stored at once, but taken in only when the picture has flown: the write falls into that gap. */
    @Test fun anAccountIsAddedWhileAChangeWaits() {
        AccountSwitchTransition.screen = GraphicsContext(FrameLayout(app)).createGraphicsLayer()
            .apply { record(Density(1f), LayoutDirection.Ltr, IntSize(400, 800)) { } }
        choose("spa")
        pass(1700)
        assertTrue("the write still waits", syncField("waiting") != null)
        app.applicationRun.launch { app.sessionRecord(session("carla")) }
        var rounds = 0
        while (app.accountId() != "carla" && rounds++ < 400) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(5) }
        assertEquals("carla", app.accountId())
        repeat(3) { pump(1) }
        assertEquals("the account is taken in before the gap: the motion did not play", false, AccountSwitchTransition.switched)
        settle(8000)
        assertTrue("the motion never took the account in", AccountSwitchTransition.switched)
        connect(); settle()
        everyWriteCarriesItsOwnProfile()
        assertEquals("ita", app.settings.audioLanguage)
    }

    /** The store as 1.1.1.1 left it: one change time for all profiles, [synced] synced last, [values] in the settings of [holder]. */
    private fun asOldVersionLeftIt(synced: String, holder: String, changed: Long, values: Map<String, String>) {
        val at = "|" + server.url("/").toString().trimEnd('/')
        val plain = app.store.plain
        for (key in plain.keys()) if (key.startsWith("einstellungenSync") || key.startsWith("profileSlots") || "Parked" in key || "Kept" in key) plain.remove(key)
        plain.put("einstellungenSyncZeit", changed.toString()); plain.put("einstellungenSyncServer", "1000000")
        plain.put("einstellungenSyncKonto", synced + at)
        for (group in listOf("", "|" + app.settings.serverKey())) {
            plain.put("profileSlotsOwner$group", holder + at); plain.put("profileSlotsKept$group", "1"); plain.put("profileSlotsBegun$group|$holder$at", "1")
        }
        for ((key, value) in values) plain.put(key, value)
        app.settings.reloadAll()
    }

    /** Updated from 1.1.0, where these settings belonged to the device: both profiles keep them, whichever is opened first (F-395). */
    @Test fun afterTheUpdateFromTheFirstVersionBothProfilesKeepTheSettings() {
        val plain = app.store.plain
        for (key in plain.keys()) if (key.startsWith("einstellungenSync") || key.startsWith("profileSlots") || "Parked" in key || "Kept" in key) plain.remove(key)
        for (key in listOf("endzeitImPlayer", "introAbspannAuto", "naechsteAuto")) plain.put(key, "1")
        app.settings.reloadAll()
        app.settingsSync.scopeProfileSlots(); connect(); settle()
        for (user in listOf("anna", "ben", "anna")) {
            if (app.accountId() != user) { switchTo(user); settle() }
            assertEquals("$user: end time", true, app.settings.endTimeInPlayer)
            assertEquals("$user: intro", true, app.settings.introOutroAutomatic)
            assertEquals("$user: next episode", true, app.settings.nextAutomatic)
        }
        everyWriteCarriesItsOwnProfile()
    }

    /** Updated from 1.1.1.1 with a change that had not reached the server yet. */
    @Test fun aChangeThatWaitedAtTheUpdateIsSent() {
        chosen.getValue("anna") += "spa"
        asOldVersionLeftIt(synced = "anna", holder = "anna", changed = System.currentTimeMillis() - 60_000, values = mapOf("tonSprache" to "spa", "endzeitImPlayer" to "1"))
        app.settingsSync.scopeProfileSlots(); connect(); settle()
        assertEquals("on the device", "spa", app.settings.audioLanguage)
        assertEquals("on the server", "spa", onServer("anna").getString("swiftly.tonSprache"))
        assertEquals("true", onServer("anna").getString("swiftly.endzeitImPlayer"))
        everyWriteCarriesItsOwnProfile()
    }

    /** Updated with [ben][asOldVersionLeftIt] in front and a time that may be anna's or his: nobody's newer server values are replaced. */
    @Test fun anOldTimeOfUnknownOwnerOverwritesNothing() {
        switchTo("ben"); settle()
        val now = System.currentTimeMillis()
        for (user in listOf("anna", "ben")) {
            chosen.getValue(user) += "por"
            docs[user] = """{"CustomPrefs":{"swiftly.tonSprache":"por","swiftly.changed":"${now - 120_000}"}}"""
        }
        val at = "|" + server.url("/").toString().trimEnd('/')
        asOldVersionLeftIt(synced = "anna", holder = "ben", changed = now - 60_000, values = mapOf("tonSprache" to "eng", "tonSpracheParked|anna$at" to "deu"))
        app.settingsSync.scopeProfileSlots(); connect(); settle()
        assertEquals("ben", "por", app.settings.audioLanguage)
        switchTo("anna"); settle()
        assertEquals("anna", "por", app.settings.audioLanguage)
        assertEquals("nothing old went out", emptyList<String>(), writes.map { it.user })
    }

    /** The Seerr session (address and cookie) lives in the vault only: not in the settings, not in the log, not at another profile. */
    @Test fun theSeerrAccessStaysInTheVault() {
        fun nowhereReadable(vararg secrets: String) {
            val plain = app.store.plain
            for (key in plain.keys()) for (secret in secrets) assertTrue("$key holds $secret", secret !in plain.get(key).orEmpty())
            for (line in org.robolectric.shadows.ShadowLog.getLogs()) for (secret in secrets) assertTrue("logged: ${line.tag}", secret !in line.msg.orEmpty())
        }
        app.seerrRemember("""{"adresse":"https://seerr-anna.example","keks":"connect.sid=annasecret"}""")
        settle()
        assertTrue(onServer("anna").getString("swiftly.seerr"), "seerr-anna.example" in onServer("anna").getString("swiftly.seerr"))
        nowhereReadable("annasecret", "seerr-anna.example")
        docs["ben"] = """{"CustomPrefs":{"swiftly.tonSprache":"fra","swiftly.changed":"1000000","swiftly.seerr":"{\"adresse\":\"https://seerr-ben.example\",\"keks\":\"\"}","swiftly.seerrChanged":"2000000"}}"""
        switchTo("ben"); settle()
        assertTrue("taken over", "seerr-ben.example" in app.seerrStored().orEmpty())
        assertTrue("connected", app.seerrConnected.value)
        nowhereReadable("annasecret", "seerr-anna.example", "seerr-ben.example")
        // Signed out of Seerr right before the switch: ben's other devices hear of it, anna's session stays.
        app.seerrDisconnect()
        switchTo("anna"); settle()
        assertEquals("", onServer("ben").getString("swiftly.seerr"))
        assertTrue("anna's own, with her cookie", "annasecret" in app.seerrStored().orEmpty())
        assertTrue("anna's on the server", "seerr-anna.example" in onServer("anna").getString("swiftly.seerr"))
        for (w in writes) assertTrue("the cookie went out", "annasecret" !in w.prefs.toString())
        nowhereReadable("annasecret", "seerr-anna.example", "seerr-ben.example")
        everyWriteCarriesItsOwnProfile()
    }

    /** The hidden Live TV channels as the Live TV pages keep them; [old] is what 1.1.1.1 left in the pages' own file. */
    private fun hiddenChannels(old: String = ""): HiddenChannels {
        val file = RuntimeEnvironment.getApplication().getSharedPreferences("swiftly-live", Context.MODE_PRIVATE)
        if (old.isNotEmpty()) file.edit().putString("liveVersteckt" + app.accountId(), old).commit()
        return HiddenChannels(app, file, "liveVersteckt" + app.accountId())
    }

    /** F-409: hidden here, hidden on the profile's other devices, and shown there again; the other profile sees every channel. */
    @Test fun hiddenChannelsFollowTheirProfile() {
        hiddenChannels().save(listOf("news", "sport"))
        settle()
        assertEquals("""["news","sport"]""", onServer("anna").optString("swiftly.liveVersteckt"))
        switchTo("ben"); settle()
        assertEquals("ben hid nothing", emptyList<String>(), hiddenChannels().read())
        assertTrue("nothing of anna's at ben", "news" !in onServer("ben").toString())
        // The second device: ben hides a channel there while the page is built here.
        val page = hiddenChannels()
        docs["ben"] = """{"CustomPrefs":{"swiftly.tonSprache":"fra","swiftly.liveVersteckt":"[\"kids\"]","swiftly.changed":"${System.currentTimeMillis() + 1000}"}}"""
        connect(); settle()
        assertEquals(mapOf("kids" to true), page.changes())
        assertEquals("told once", emptyMap<String, Boolean>(), page.changes())
        docs["ben"] = """{"CustomPrefs":{"swiftly.tonSprache":"fra","swiftly.liveVersteckt":"[]","swiftly.changed":"${System.currentTimeMillis() + 2000}"}}"""
        connect(); settle()
        assertEquals("shown again", mapOf("kids" to false), page.changes())
        switchTo("anna"); settle()
        assertEquals(listOf("news", "sport"), hiddenChannels().read())
        everyWriteCarriesItsOwnProfile()
    }

    /** What anna's Start page and Live TV still show takes a press when ben is in front already: nothing of it is ben's. */
    @Test fun aPressOnTheLastProfilesPageIsNotTheNextOnes() {
        val hidden = "liveVersteckt|" + app.settings.serverKey()
        val shape = "seerrHome-" + de.paulherter.swiftly.rustcore.seerrHomeMemoryKey(app.settings.serverKey())
        val expanded = "seerrArrivalsExpanded"
        switchTo("ben"); hiddenChannels().save(listOf("kids")); dismissedWrite(app, listOf(22L)); settle()
        switchTo("anna"); hiddenChannels().save(listOf("news")); dismissedWrite(app, listOf(11L)); settle()
        val block = SeerrHomeFlow(app); val page = hiddenChannels()

        switchTo("ben"); settle()
        val before = listOf(shape, expanded).map { app.store.rememberValue(it) }
        val sent = writes.size
        assertEquals("ben's list is no news for anna's page", emptyMap<String, Boolean>(), page.changes())
        block.dismiss(33); block.setExpanded(true); page.save(listOf("news", "sport"))
        assertEquals("the X on anna's block", listOf(22L), dismissedRead(app))
        assertEquals("the shape of anna's block", before, listOf(shape, expanded).map { app.store.rememberValue(it) })
        assertEquals("a channel hidden in anna's list", """["kids"]""", app.store.rememberValue(hidden))
        settle()
        assertEquals("nothing was sent", sent, writes.size)

        // Ben's own block and list count.
        SeerrHomeFlow(app).dismiss(44); hiddenChannels().save(listOf("kids", "sport")); settle()
        assertTrue("ben's own X", 44L in dismissedRead(app) && 33L !in dismissedRead(app))
        assertEquals("""["kids","sport"]""", onServer("ben").getString("swiftly.liveVersteckt"))
        switchTo("anna"); settle()
        assertEquals(listOf(11L), dismissedRead(app))
        assertEquals("""["news"]""", app.store.rememberValue(hidden))
        page.save(listOf("news", "sport"))
        assertEquals("anna is back: her page counts again", """["news","sport"]""", app.store.rememberValue(hidden))
        everyWriteCarriesItsOwnProfile()
    }

    /** The list from before the update stays, is no change of the user's, and goes with the next one. */
    @Test fun channelsHiddenBeforeTheUpdateStayHidden() {
        assertEquals(listOf("news", "sport"), hiddenChannels(old = "news\nsport").read())
        settle()
        assertEquals("nobody changed anything", emptyList<String>(), writes.map { it.user })
        switchTo("ben"); settle()
        assertEquals(emptyList<String>(), hiddenChannels().read())
        switchTo("anna"); settle()
        assertEquals(listOf("news", "sport"), hiddenChannels().read())
        choose("spa"); settle()
        assertEquals("""["news","sport"]""", onServer("anna").getString("swiftly.liveVersteckt"))
        everyWriteCarriesItsOwnProfile()
    }

    @Test fun aSwitchWhileTheServerIsAway() {
        // Both profiles met their server copy before: one that never did takes the server's values first (the core's rule).
        for (user in listOf("ben", "anna")) { switchTo(user); settle() }
        away = true
        choose("spa")
        settle()
        switchTo("ben"); settle()
        choose("ita")
        settle()
        away = false
        connect(); settle()
        assertEquals("ita", app.settings.audioLanguage)
        assertEquals("ita", onServer("ben").getString("swiftly.tonSprache"))
        everyWriteCarriesItsOwnProfile()
        switchTo("anna"); settle()
        assertEquals("on the device", "spa", app.settings.audioLanguage)
        assertEquals("on the server", "spa", onServer("anna").getString("swiftly.tonSprache"))
        everyWriteCarriesItsOwnProfile()
    }
}
