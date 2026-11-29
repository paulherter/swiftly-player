package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.SecretException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

// DRAFT (rg1, not committed): goes to Android/rustcore/src/test/kotlin/de/paulherter/swiftly/rustcore/host/.
// Run: cd Android && ./gradlew -q --offline :rustcore:testDirectDebugUnitTest --tests "*U7H1KeystoreWriteTest"
// Not run through gradle: the :rustcore unit-test source set does not compile on beta-2711 (OldDataCompatTest.kt:46)
// and fable-u7 (pool-7) was busy. The same body was run against the verbatim store code with a plain Kotlin
// compiler on the Linux build machine (source-level check); result on beta-2711:
//   1 set threw into the caller: java.security.ProviderException: Keystore busy
//   2 same process reads: anna+ben
//   3 fresh process reads: anna

private class U7H1Prefs : StringPrefs {
    val map = HashMap<String, String>()
    override fun get(key: String) = map[key]
    override fun put(key: String, value: String) { map[key] = value }
    override fun remove(key: String) { map.remove(key) }
}

/**
 * u7-H1: the core saves the accounts through `AndroidSecretStore.set`, a UniFFI callback without an error type.
 * An exception there is a panic in the core ("Callback interface failure") in the middle of a sign-in.
 */
class U7H1KeystoreWriteTest {
    private val key = SecretKeySpec(ByteArray(32) { it.toByte() }, "AES")

    /** The user signs in a second account while the Keystore fails for one call: no crash, and no half-saved state. */
    @Test fun aKeystoreErrorWhileSavingTheAccountsDoesNotThrowIntoTheCore() {
        var failing = false
        val sealer = GcmSealer { if (failing) throw java.security.ProviderException("Keystore busy") else key as SecretKey }
        val prefs = U7H1Prefs()
        val store = AndroidSecretStore(prefs, sealer)
        store.set("konten", "anna")

        failing = true
        val write = runCatching { store.set("konten", "anna+ben") }
        failing = false

        // The typed error is what the core handles; any other exception would be a panic in the callback.
        assertTrue("saving threw ${write.exceptionOrNull()}", write.exceptionOrNull() is SecretException.Unwritable)
    }

    /** What the running app shows and what the next app start shows must be the same accounts. */
    @Test fun afterAFailedSaveTheRunningAppAndTheNextStartSeeTheSameAccounts() {
        var failing = false
        val sealer = GcmSealer { if (failing) throw java.security.ProviderException("Keystore busy") else key as SecretKey }
        val prefs = U7H1Prefs()
        val store = AndroidSecretStore(prefs, sealer)
        store.set("konten", "anna")

        failing = true
        runCatching { store.set("konten", "anna+ben") }
        failing = false

        val now = store.get("konten")
        val nextStart = AndroidSecretStore(prefs, sealer).get("konten")
        assertEquals("the running app shows accounts the next start does not have", nextStart, now)
    }
}
