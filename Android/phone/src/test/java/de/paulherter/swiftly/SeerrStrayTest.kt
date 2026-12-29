package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.HttpFailure
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.spec.SecretKeySpec

/**
 * The Seerr passwords stored under names of nobody signed in here, and which password the Seerr form keeps.
 * The real core and the real secret store over preferences in memory and a made-up key.
 *
 * Green (host core from `Werkzeuge/rust-kern-android.sh host direct` and `bindings direct`), in `Android/`:
 * `./gradlew :phone:testDirectDebugUnitTest --tests '*SeerrStrayTest*'`
 * Red: the same after one of these, each undone with `git checkout -- <file>`, in `phone/src/main/java/de/paulherter/swiftly/`:
 * - `aLockedAccountListRemovesNothing`, in `StoredAccounts.kt`: `list.takeIf { ... }` in `whole` becomes `list`
 * - `anotherNamesPasswordIsNotKept`, in `SeerrStray.kt`: without `seerrIsAccountName(...)`
 */
class SeerrStrayTest {
    private val own = seerrPasswordSlot(SERVER, "Anna")
    private val stray = seerrPasswordSlot(SERVER, "somebody")
    private val session = seerrSessionSlot(SERVER, "somebody")
    private val prefs = Prefs()
    private val settings = Prefs()
    private var locked = false
    private val sealer = GcmSealer { if (locked) throw java.security.KeyStoreException("locked") else SecretKeySpec(ByteArray(32) { 9 }, "AES") }

    /** A new start of the app: nothing is decrypted yet. */
    private fun clear(): Boolean {
        val secrets = AndroidSecretStore(prefs, sealer)
        val core = Core(AndroidPlatform("Test", null) { }, secrets, AndroidKeyValueStore(settings), Offline)
        return clearStraySeerrPasswords(core, secrets, StoredAccounts(secrets))
    }

    private fun fill(account: Boolean = true) {
        val secrets = AndroidSecretStore(prefs, sealer)
        if (account) StoredAccounts(secrets).write(KernRules.bundleRecord(ANNA, ""))
        for (name in listOf(own, stray, session, "other|$SERVER|somebody|passwort")) secrets.set(name, "x")
    }

    @Test fun onlyTheStrangersPasswordGoesAndOnlyOnce() {
        fill()
        // What was set aside of it, and of the own one.
        prefs.put("$stray.tresor.defekt", "old")
        prefs.put("$own.tresor.defekt", "old")
        val before = prefs.keys()
        assertTrue(clear())
        assertEquals(before - "$stray.tresor" - "$stray.tresor.defekt", prefs.keys())
        AndroidSecretStore(prefs, sealer).set(stray, "x")
        assertTrue(clear())
        assertTrue("done: nothing is looked through again", "$stray.tresor" in prefs.keys())
    }

    @Test fun withoutAnAccountNothingGoes() {
        fill(account = false)
        val before = prefs.keys()
        assertFalse(clear())
        assertEquals(before, prefs.keys())
    }

    @Test fun aLockedAccountListRemovesNothing() {
        fill()
        val before = prefs.keys()
        locked = true
        assertFalse(clear())
        assertEquals(before, prefs.keys())
        locked = false
        // The list can be read, an account signed in meanwhile cannot.
        prefs.put("kontenGesamt.neu.tresor", "broken")
        assertFalse(clear())
        assertTrue("$stray.tresor" in prefs.keys())
        prefs.remove("kontenGesamt.neu.tresor")
        assertTrue(clear())
        assertFalse("$stray.tresor" in prefs.keys())
    }

    @Test fun aListThatCannotBeReadOrAFullDiskIsNotDone() {
        fill()
        prefs.listFails = true
        assertFalse(clear())
        prefs.listFails = false
        assertTrue("$stray.tresor" in prefs.keys())
        prefs.full = true
        assertFalse(clear())
        prefs.full = false
        assertTrue(clear())
        assertFalse("$stray.tresor" in prefs.keys())
    }

    @Test fun theAccountsOwnPasswordIsKept() {
        assertTrue(seerrKeepsPassword(true, SignInMethod.JELLYFIN, "Anna", " anna "))
        assertTrue(seerrKeepsPassword(true, null, "Anna", "Anna"))
    }

    @Test fun anotherNamesPasswordIsNotKept() {
        assertFalse(seerrKeepsPassword(true, SignInMethod.JELLYFIN, "Anna", "somebody"))
        assertFalse(seerrKeepsPassword(true, SignInMethod.JELLYFIN, null, "somebody"))
        assertFalse(seerrKeepsPassword(true, SignInMethod.JELLYFIN, null, ""))
    }

    @Test fun aRefusedALocalAndAPlexSignInKeepNoPassword() {
        assertFalse(seerrKeepsPassword(false, SignInMethod.JELLYFIN, "Anna", "Anna"))
        assertFalse(seerrKeepsPassword(true, SignInMethod.LOCAL, "Anna", "Anna"))
        assertFalse(seerrKeepsPassword(true, SignInMethod.PLEX, "Anna", "Anna"))
    }

    private class Prefs : StringPrefs {
        private val map = HashMap<String, String>()
        var listFails = false
        var full = false
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun keys(): Set<String> = if (listFails) error("no list") else map.keys.toSet()
        override fun flush() = !full
    }

    private object Offline : HttpClient {
        override suspend fun send(request: NetRequest): NetResponse = throw HttpFailure.Network(-1009)
    }

    /** The answers of whoever is not here go, those of an account and of a waiting session stay; unread lists keep everything. */
    @Test fun seerrAnswersStayWhileTheAccountsCannotBeReadAndGoWithNobodyLeft() {
        fun keep(): Boolean {
            val secrets = AndroidSecretStore(prefs, sealer)
            return keepSeerrAnswers(Core(AndroidPlatform("Test", null) { }, secrets, AndroidKeyValueStore(settings), Offline), secrets, StoredAccounts(secrets))
        }
        fill()
        assertTrue(keep())
        locked = true
        assertFalse(keep())
        locked = false
        prefs.listFails = true
        assertFalse(keep())
        prefs.listFails = false
        AndroidSecretStore(prefs, sealer).let { StoredAccounts(it).write(null) }
        assertTrue("nobody is an answer", keep())
    }

    private companion object {
        const val SERVER = "https://media.example"
        const val ANNA = """{"accessToken":"t","userID":"1","userName":"Anna","serverURL":"$SERVER"}"""
    }
}
