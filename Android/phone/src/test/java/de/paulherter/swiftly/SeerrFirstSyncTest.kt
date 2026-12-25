package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import android.os.Looper
import android.os.SystemClock
import de.paulherter.swiftly.SeerrStartMoveTest.Companion.HTTP
import de.paulherter.swiftly.SeerrStartMoveTest.Companion.HTTPS
import de.paulherter.swiftly.SeerrStartMoveTest.Net
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.NetMethod
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.cancel
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.spec.SecretKeySpec

/**
 * The app's own settings sync over the real core: a fresh device signs in, the server's copy holds a Seerr session on http, the
 * media server is on https. What goes over http with access is counted.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class SeerrFirstSyncTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private lateinit var app: SwiftlyApplication

    @After fun end() = scope.cancel()

    private fun copy(source: String, mode: String) = JSONObject().put("CustomPrefs", JSONObject()
        .put("swiftly.tonSprache", "deu").put("swiftly.changed", "1000000")
        .put("swiftly.seerrServer", """{"address":"$HTTP","source":"$source"}""").put("swiftly.seerrModus", mode)
        .put("swiftly.seerr", """{"adresse":"$HTTP","keks":"connect.sid=alt"}""").put("swiftly.seerrChanged", "2000000")).toString()

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    /** The app as it starts, without `onCreate`; what an earlier start stored is still there. */
    private fun start(net: Net) {
        // An earlier app of this test shares the stores: its waiting runs end first. The copy's times are only old on a real clock.
        if (::app.isInitialized) app.applicationRun.cancel()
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
        app.store.accounts = KernRules.bundleRecord(JSONObject().put("accessToken", "made-up").put("userID", "u1").put("userName", "tester")
            .put("serverURL", "https://media.example.de").put("kind", "jellyfin").toString(), app.store.accounts.orEmpty())
        app.settingsSync.scopeProfileSlots(); app.settingsSync.attach()
        assertTrue(app.sessionAgainFromSet())
        app.seerrLoad()
    }

    /** The real clock: Robolectric replaces the app's. */
    private fun realMs() = java.time.Instant.now().toEpochMilli()

    private fun until(what: String, done: () -> Boolean) {
        val end = realMs() + 20_000
        while (!done()) { assertTrue("never: $what", realMs() < end); shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(5)); Thread.sleep(5) }
    }

    private fun syncField(name: String): Any? = SettingsSyncRun::class.java.getDeclaredField(name).apply { isAccessible = true }.get(app.settingsSync)

    private fun configHere() = app.store.rememberValue("seerrServer|https://media.example.de")
    private fun addressHere() = JSONObject(app.seerrStored()!!).getString("adresse")

    /** What a page does as soon as the session is there: past the gate, then ask Seerr. */
    private fun pageAsks() {
        until("the session arrives") { app.seerrStored() != null }
        val asked = scope.async {
            app.seerrStart.await()
            app.seerrStored()?.let { app.rk.core().seerrModel(SeerrScreens.connectionOf(it)!!, null).applies() }
        }
        until("the page has its answer") { asked.isCompleted }
    }

    /** A first sync; [changed]: the user sets the language while the first answer is on its way. */
    private fun firstSync(changed: Boolean, onHttps: Boolean = true, source: String = "found", mode: String = "auto"): Net {
        RuntimeEnvironment.getApplication().run {
            for (name in listOf("swiftly", "swiftly-core")) getSharedPreferences(name, Context.MODE_PRIVATE).edit().clear().commit()
        }
        val asked = CompletableDeferred<Unit>(); val answer = CompletableDeferred<Unit>()
        val net = Net(onHttps = onHttps, takesOld = true, prefs = { asked.complete(Unit); answer.await(); copy(source, mode) })
        start(net)
        assertEquals("a fresh device", null, configHere())
        app.settingsSync.request(null)
        until("the sync asks") { asked.isCompleted }
        if (changed) app.settings.audioLanguage = "spa"
        answer.complete(Unit)
        pageAsks()
        assertEquals(if (changed) "spa" else "deu", app.settings.audioLanguage)
        return net
    }

    private fun moved(net: Net, case: String) {
        assertEquals("http with access", 0, net.openAccess(case))
        assertEquals(HTTPS, addressHere())
        assertEquals(HTTPS, JSONObject(configHere()!!).getString("address"))
        assertTrue(app.seerrConnected.value)
    }

    @Test fun theFirstSyncsSessionGoesOverHttpsOnly() = moved(firstSync(changed = false), "first sync")

    @Test fun alsoWhenASettingChangedMeanwhile() = moved(firstSync(changed = true), "first sync, setting changed")

    /** Seerr on http only, an address typed by hand and the manual way go on as they are. */
    @Test fun whatBelongsOnHttpStaysThere() {
        for (net in listOf({ firstSync(false, onHttps = false) }, { firstSync(true, onHttps = false) }, { firstSync(false, source = "typed") },
            { firstSync(true, source = "typed") }, { firstSync(false, mode = "manual") }, { firstSync(true, mode = "manual") })) {
            val asked = net()
            assertEquals(HTTP, addressHere())
            assertTrue(app.seerrConnected.value)
            assertTrue("Seerr is not asked any more: ${asked.seen}", asked.seen.any { it == "$HTTP/api/v1/auth/me" })
        }
    }

    /** A first sync whose second reading, the one of Seerr's address, has no answer until [there]. */
    private fun withoutTheAddress(calls: AtomicInteger, there: () -> Boolean = { false }): Net {
        val net = Net(takesOld = true, prefs = { _: NetRequest -> if (calls.incrementAndGet() == 1 || there()) copy("found", "auto") else null })
        start(net)
        app.settingsSync.request(null)
        until("the first run is through") { calls.get() >= 1 && syncField("running") == false && app.settings.audioLanguage == "deu" }
        return net
    }

    private fun pass(ms: Long) = repeat((ms / 100).toInt()) { shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100)); Thread.sleep(1) }

    /** The address cannot be read: the session is not taken yet and nothing goes out; the next start takes it, over https. */
    @Test fun withoutAnAnswerTheNextStartTakesTheSession() {
        val net = withoutTheAddress(AtomicInteger())
        if (app.seerrStored() != null) pageAsks()
        assertEquals("http with access", 0, net.openAccess("no answer"))
        assertEquals(null, app.seerrStored())
        assertFalse(app.seerrConnected.value)

        val later = Net(takesOld = true, prefs = { copy("found", "auto") })
        start(later)
        app.settingsSync.request(null)
        pageAsks()
        moved(later, "next start")
    }

    /** The app stays open: a minute later it asks again by itself. */
    @Test fun withoutAnAnswerTheAppAsksAgainByItself() {
        val calls = AtomicInteger(); val there = AtomicBoolean()
        val net = withoutTheAddress(calls, there::get)
        assertEquals(null, app.seerrStored())
        there.set(true)
        pass(61_000)
        pageAsks()
        moved(net, "a minute later")
    }

    /** The user hides a row while Seerr's address is still on its way: the one the server's copy hides stays hidden, here and there. */
    @Test fun aChangeWhileTheAddressIsReadKeepsTheServersValues() {
        val calls = AtomicInteger(); val asked = CompletableDeferred<Unit>(); val answer = CompletableDeferred<Unit>()
        val written = CopyOnWriteArrayList<String>()
        val copy = JSONObject(copy("found", "auto")).apply { getJSONObject("CustomPrefs").put("swiftly.startAus", """["one"]""") }.toString()
        val net = Net(takesOld = true, prefs = { request: NetRequest ->
            if (request.method != NetMethod.GET) request.body?.let { written += String(it) }
            else if (calls.incrementAndGet() == 2) { asked.complete(Unit); answer.await() }
            copy
        })
        start(net)
        app.settingsSync.request(null)
        until("the address is asked for") { asked.isCompleted }
        app.settings.startOut = app.settings.startOut + "two"
        answer.complete(Unit)
        until("the change is written") { written.isNotEmpty() }
        assertEquals("the server's hidden row is lost", listOf("one", "two"), app.settings.startOut)
        val sent = org.json.JSONArray(JSONObject(written.last()).getJSONObject("CustomPrefs").getString("swiftly.startAus"))
        assertEquals("the server's hidden row is lost there", listOf("one", "two"), (0 until sent.length()).map { sent.getString(it) })
    }

    /** Signed out while the next try waits: it is not made, and nothing of the account comes back. */
    @Test fun afterSigningOutNothingAsksAgain() {
        val calls = AtomicInteger(); val there = AtomicBoolean()
        withoutTheAddress(calls, there::get)
        val slot = app.seerrKey()
        there.set(true)
        app.store.accounts = null
        app.settingsSync.scopeProfileSlots()
        val before = calls.get()
        pass(130_000)
        assertEquals("asked after the sign-out", before, calls.get())
        assertEquals(null, app.store.vaultRead(slot))
    }

    /** Another profile in front while the next try waits: it is not made for the one that was left. */
    @Test fun afterASwitchTheOtherProfileGetsNothingOfIt() {
        val calls = AtomicInteger(); val there = AtomicBoolean()
        withoutTheAddress(calls, there::get)
        val slot = app.seerrKey()
        there.set(true)
        app.store.accounts = KernRules.bundleRecord(JSONObject().put("accessToken", "made-up-2").put("userID", "u2").put("userName", "other")
            .put("serverURL", "https://media.example.de").put("kind", "jellyfin").toString(), app.store.accounts.orEmpty())
        app.settingsSync.scopeProfileSlots()
        assertEquals("u2", app.accountId())
        val before = calls.get()
        pass(130_000)
        assertEquals("asked for the profile that was left", before, calls.get())
        for (one in listOf(slot, app.seerrKey())) assertEquals(null, app.store.vaultRead(one))
    }
}
