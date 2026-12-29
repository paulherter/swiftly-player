package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import javax.crypto.spec.SecretKeySpec

/** The profile's switch "Anfragen (Bereich)" stood only once someone was signed in to Seerr; the iPhone shows it wherever the server offers requests. */
class RequestsOfferedTest {
    private class Mem : StringPrefs {
        val m = HashMap<String, String>()
        override fun get(key: String) = m[key]
        override fun put(key: String, value: String) { m[key] = value }
        override fun remove(key: String) { m.remove(key) }
    }

    private object NoNet : HttpClient {
        override suspend fun send(request: NetRequest): NetResponse = error("the answer must not need the network")
    }

    private val core = Core(AndroidPlatform("Test", null) {}, AndroidSecretStore(Mem(), GcmSealer { SecretKeySpec(ByteArray(32), "AES") }),
        AndroidKeyValueStore(Mem()), NoNet)

    /** Nobody is signed in to Seerr here: a fresh store. */
    @Test fun aJellyfinServerOffersRequestsWithoutASeerrSignIn() {
        assertTrue(requestsOffered(core, AccountRef("http://phone.example.test", "u1", "TOKEN", ServerKind.JELLYFIN, "device")))
    }

    @Test fun aServerKindWithoutSeerrOffersNone() {
        for (kind in ServerKind.entries - ServerKind.SWIFTLY)
            assertEquals("$kind", core.legacyCan(kind, "seerr"), requestsOffered(core, AccountRef("http://$kind.example.test", "u1", "TOKEN", kind, "device")))
    }

    /** Red with `it.requestsEnabled` alone in `requestsOffered`. */
    @Test fun anEngineThatHasNotAnsweredOffersOnlyASeerrOfOnesOwn() {
        val engine = AccountRef("http://engine.example.test", "u1", "TOKEN", ServerKind.SWIFTLY, "device")
        assertFalse(requestsOffered(core, engine))
        assertTrue(requestsOffered(core, engine) { true })
    }
}
