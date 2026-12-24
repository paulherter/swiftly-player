package de.paulherter.swiftly

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.security.KeyStore
import java.util.concurrent.TimeUnit

/**
 * **Custom certificate authorities reach the core.** On Android the core's requests go out through
 * `HttpURLConnection` (`AndroidHttpClient`, the `HostHttp` seam), as do pictures and the player, so the network security
 * configuration (`network_trust.xml`: system and user store) decides, without any bundle of the app.
 *
 * Runs on an emulator/device: `./gradlew :phone:connectedDebugAndroidTest`.
 * The test needs its own test CA in the user store and an https server with a certificate from that CA; its address
 * comes as an instrumentation argument
 * `-Pandroid.testInstrumentationRunnerArguments.zertifikatServer=https://10.0.2.2:8443`.
 * Without the argument it is skipped.
 */
@RunWith(AndroidJUnit4::class)
class CertificatesTest {
    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwiftlyApplication

    private fun ownCertificates(): List<ByteArray> {
        val cache = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
        return cache.aliases().toList().filter { it.startsWith("user:") }.map { cache.getCertificate(it).encoded }
    }

    @Test
    fun coreTrustsOwnCertificateAuthority() {
        val address = InstrumentationRegistry.getArguments().getString("zertifikatServer")
        assumeTrue("kein Testserver angegeben", address != null)
        assumeTrue("keine eigene Zertifizierungsstelle eingetragen", ownCertificates().isNotEmpty())
        val answer = app.rk.linkUp(address!!, "[]").get(30, TimeUnit.SECONDS)
        assertTrue(answer, answer.contains("Zertifikatstest"))
    }
}
