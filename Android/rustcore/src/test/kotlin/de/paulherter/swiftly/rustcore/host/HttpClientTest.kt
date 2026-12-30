package de.paulherter.swiftly.rustcore.host

import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import de.paulherter.swiftly.rustcore.HttpFailure
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.NetMethod
import de.paulherter.swiftly.rustcore.NetRequest
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.net.URL

class HttpClientTest {
    private companion object { const val FILM = 3 * 1024 * 1024 + 7 }

    private val seen = java.util.concurrent.CopyOnWriteArrayList<Pair<String, Map<String, String>>>()
    private val server = MockWebServer().apply {
        dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                seen += (request.method + " " + request.path) to request.headers.toMultimap().mapValues { it.value.first() }
                return when (request.path?.substringBefore('?')) {
                    "/hop" -> MockResponse().setResponseCode(302).addHeader("Location", "/final")
                    "/post303" -> MockResponse().setResponseCode(303).addHeader("Location", "/final")
                    "/post307" -> MockResponse().setResponseCode(307).addHeader("Location", "/final")
                    "/slow" -> MockResponse().setBodyDelay(1500, java.util.concurrent.TimeUnit.MILLISECONDS).setBody("late")
                    // A server that ignores `Range` and sends the whole film; the second one names no length.
                    "/film" -> MockResponse().setBody(okio.Buffer().write(ByteArray(FILM)))
                    "/film-chunked" -> MockResponse().setChunkedBody(okio.Buffer().write(ByteArray(FILM)), 64 * 1024)
                    "/404" -> MockResponse().setResponseCode(404).setBody("nope")
                    else -> MockResponse().addHeader("X-Test", "1").setBody("ok")
                }
            }
        }
        start()
    }
    private val base = server.url("/").toString().trimEnd('/')
    private val client = AndroidHttpClient()

    @After fun stop() { runCatching { server.shutdown() } }

    private fun req(
        path: String,
        method: NetMethod = NetMethod.GET,
        body: ByteArray? = null,
        timeout: ULong? = null,
    ) = NetRequest(method, base + path, listOf(NetHeader("X-Emby-Token", "geheim"), NetHeader("Accept", "application/json")), body, timeout)

    /** The core leads the way (`swiftly_net::follow`): whatever the request says, every 3xx is the answer and nothing goes out twice. */
    @Test fun aRedirectIsTheAnswerAndIsNeverFollowed() = runBlocking {
        for ((path, method, status) in listOf(Triple("/hop", NetMethod.GET, 302), Triple("/post303", NetMethod.POST, 303), Triple("/post307", NetMethod.POST, 307),
            Triple("/post307", NetMethod.PUT, 307), Triple("/post307", NetMethod.PATCH, 307))) {
            for (told in listOf(false, true)) {
                seen.clear()
                val r = client.send(req(path, method, if (method == NetMethod.GET) null else "{}".toByteArray()).copy(noRedirects = told))
                assertEquals(status.toUShort(), r.status)
                assertEquals(base + path, r.url)
                assertTrue(r.headers.any { it.name.equals("Location", true) && it.value == "/final" })
                assertEquals(1, seen.size)
            }
        }
    }

    @Test fun anAnswerNamesItsAddressAndHeaders() = runBlocking {
        val r = client.send(req("/final"))
        assertEquals("ok", String(r.body))
        assertEquals("$base/final", r.url)
        assertTrue(r.headers.any { it.name == "X-Test" && it.value == "1" })
        assertEquals("geheim", seen.last().second["x-emby-token"])
    }

    /** The own headers go to the own server only, and to nobody once the way led over another one. */
    @Test fun afterAnotherServerNothingOfTheUsersOwnIsAdded() = runBlocking {
        val gate = AndroidHttpClient(prepare = { _, headers -> headers += NetHeader("X-Gate", "made-up") })
        gate.send(req("/final"))
        assertEquals("made-up", seen.last().second["x-gate"])
        for (method in listOf(NetMethod.GET, NetMethod.PATCH)) {
            gate.send(req("/final", method).copy(noOwnHeaders = true))
            assertNull(seen.last().second["x-gate"])
        }
    }

    @Test fun theLogLineLeavesTheSignInOut() {
        val address = "http://192.0.2.1/in?api_key=made-up-token"
        val line = AndroidHttpClient.failed(NetMethod.GET, address, java.io.IOException("no answer from $address"))
        assertEquals("[Http] GET http://192.0.2.1/in failed: java.io.IOException: no answer from http://192.0.2.1/in", line)
    }

    @Test fun patchGoesOutAsRealPatchWithBodyAndHeaders() = runBlocking {
        val r = client.send(req("/patch-me", NetMethod.PATCH, """{"a":1}""".toByteArray()))
        assertEquals(200.toUShort(), r.status)
        assertEquals("PATCH /patch-me", seen.last().first)
        assertEquals("geheim", seen.last().second["x-emby-token"])
        assertEquals("""{"a":1}""", server.takeRequest().body.readUtf8())
    }

    @Test fun errorStatusIsAnAnswerNotAFailure() = runBlocking {
        val r = client.send(req("/404"))
        assertEquals(404.toUShort(), r.status)
        assertEquals("nope", String(r.body))
    }

    @Test fun requestTimeoutIsReportedAsNsUrlTimeout() = runBlocking {
        try { client.send(req("/slow", timeout = 200UL)); fail() } catch (e: HttpFailure.Network) { assertEquals(-1001, e.code) }
    }

    /** The start of the next episode is asked for with `Range`: more than that never lands in memory. */
    @Test fun aWholeFilmInsteadOfItsStartIsAFailedAnswer() = runBlocking {
        for (path in listOf("/film", "/film-chunked")) {
            val start = req(path).let { it.copy(headers = it.headers + NetHeader("Range", "bytes=0-1048575")) }
            try { client.send(start); fail(path) } catch (e: HttpFailure.Network) { assertEquals(path, -1017, e.code) }
            assertEquals(path, FILM, client.send(req(path)).body.size)
        }
    }

    @Test fun refusedConnectionIsMinus1004() = runBlocking {
        server.shutdown()
        try { client.send(req("/")); fail() } catch (e: HttpFailure.Network) { assertEquals(-1004, e.code) }
    }

    @Test fun originRule() {
        assertTrue(RedirectWay.sameServer(URL("https://a.de/x"), URL("https://a.de:443/y")))
        assertTrue(!RedirectWay.sameServer(URL("https://a.de/x"), URL("http://a.de/x")))
        assertTrue(!RedirectWay.sameServer(URL("https://a.de/x"), URL("https://b.de/x")))
    }

    @Test fun certificateErrorsCarryAReasonCode() {
        val e = javax.net.ssl.SSLHandshakeException("x").apply {
            initCause(java.security.cert.CertPathValidatorException("Trust anchor for certification path not found."))
        }
        assertEquals(-1202, (AndroidHttpClient.failure(e) as HttpFailure.Certificate).code)
        assertNull(AndroidHttpClient.failure(java.io.IOException("x")) as? HttpFailure.Certificate)
    }
}
