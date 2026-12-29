package de.paulherter.swiftly.rustcore.host

import java.io.ByteArrayInputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URL
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.ResponseBody.Companion.toResponseBody
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * The own server sends a request on: which headers and which address arrive where. Two local servers with made-up values; the steps
 * between http and https over a caller that answers itself.
 */
class RedirectWayTest {
    private val own = MockWebServer()
    private val foreign = MockWebServer()
    private val headers = listOf("Authorization" to "MediaBrowser Client=\"S\", Token=\"made-up-token\"", "Cookie" to "connect.sid=made-up-cookie",
        "X-Gate" to "made-up-gate", "Accept" to "*/*", "Range" to "bytes=5-")

    @Before fun open() { own.start(); foreign.start() }
    @After fun close() { own.shutdown(); foreign.shutdown() }

    private fun sentOn() {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location",
            foreign.url("/there?tag=1&ApiKey=made-up-token&back=http%3A%2F%2Fa%2F%3Fapi_key%3Dmade-up-token&sig=a%2Bb")))
        foreign.enqueue(MockResponse().setBody("ok"))
    }

    private fun nothingArrived(r: RecordedRequest) {
        assertEquals("/there?tag=1&sig=a%2Bb", r.path)
        assertEquals("*/*", r.getHeader("Accept"))
        assertEquals("bytes=5-", r.getHeader("Range"))
        val all = r.requestLine + r.headers
        assertFalse(all, "made-up" in all)
    }

    private fun address() = own.url("/here?ApiKey=made-up-token").toString()

    @Test fun aDownload() {
        sentOn()
        val c = RedirectWay.open(address(), headers.toMap())
        assertEquals("ok", c.inputStream.use { String(it.readBytes()) })
        assertEquals("made-up-gate", own.takeRequest().getHeader("X-Gate"))
        nothingArrived(foreign.takeRequest())
    }

    @Test fun aPicture() {
        sentOn()
        val request = Request.Builder().url(address()).apply { headers.forEach { (n, v) -> header(n, v) } }.build()
        OkHttpClient.Builder().withOwnRedirects().build().newCall(request).execute().use { assertEquals("ok", it.body!!.string()) }
        assertEquals("made-up-gate", own.takeRequest().getHeader("X-Gate"))
        nothingArrived(foreign.takeRequest())
    }

    /** A header of the user under a name the app uses, too: the own server keeps it, another one gets what the app says there. */
    @Test fun aHeaderOfTheUserUnderANameOfTheApp() {
        val gate = mapOf("user-agent" to "made-up-agent")
        fun agents(ask: () -> Unit): List<String?> {
            own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", "/again"))
            own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/there")))
            foreign.enqueue(MockResponse().setBody("ok"))
            ask()
            return listOf(own.takeRequest(), own.takeRequest(), foreign.takeRequest()).map { it.getHeader("User-Agent") }
        }
        val http = OkHttpClient.Builder().withOwnRedirects().build()
        fun picture(agent: String?) = agents {
            val request = Request.Builder().url(address()).apply { agent?.let { header("User-Agent", it) } }.build()
            http.newCall(request.withOwnHeaders(gate).withOwnHeaders(gate)).execute().close()
        }
        assertEquals(listOf("made-up-agent", "made-up-agent", "app"), picture("app"))
        val without = picture(null)
        assertEquals(listOf("made-up-agent", "made-up-agent"), without.take(2))
        assertFalse(without.last() == "made-up-agent")
        val file = agents { RedirectWay.open(address(), emptyMap(), own = gate).inputStream.close() }
        assertEquals(listOf("made-up-agent", "made-up-agent"), file.take(2))
        assertFalse(file.last() == "made-up-agent")
    }

    @Test fun onTheOwnServerEverythingStays() {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", "/moved?ApiKey=made-up-token"))
        own.enqueue(MockResponse().setBody("ok"))
        RedirectWay.open(address(), headers.toMap()).inputStream.close()
        own.takeRequest()
        val r = own.takeRequest()
        assertEquals("/moved?ApiKey=made-up-token", r.path)
        assertEquals("made-up-gate", r.getHeader("X-Gate"))
    }

    @Test fun overAnotherServerTheOwnOneGetsNothingEither() {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/a")))
        foreign.enqueue(MockResponse().setResponseCode(302).setHeader("Location", own.url("/b?ApiKey=made-up-token")))
        own.enqueue(MockResponse().setBody("ok"))
        RedirectWay.open(address(), headers.toMap()).inputStream.close()
        own.takeRequest()
        val back = own.takeRequest()
        assertEquals("/b", back.path)
        assertNull(back.getHeader("X-Gate"))
    }

    /** `sends[n]` is where the n-th address leads; what arrived where. */
    private fun walk(vararg sends: Pair<String, String>): List<Pair<String, String?>> {
        val table = sends.toMap()
        val seen = mutableListOf<Pair<String, String?>>()
        RedirectWay.open(sends[0].first, mapOf("X-Gate" to "made-up-gate"), connect = { url ->
            object : HttpURLConnection(url) {
                override fun connect() {}
                override fun disconnect() {}
                override fun usingProxy() = false
                override fun getInputStream() = ByteArrayInputStream(ByteArray(0))
                override fun getHeaderField(name: String?) = if (name == "Location") table[url.toString()] else null
                override fun getResponseCode(): Int { seen += url.toString() to getRequestProperty("X-Gate"); return if (url.toString() in table) 301 else 200 }
            }
        })
        val pictures = mutableListOf<Pair<String, String?>>()
        val http = OkHttpClient.Builder().withOwnRedirects().addInterceptor { chain ->
            val r = chain.request(); val to = table[r.url.toString()]
            pictures += r.url.toString() to r.header("X-Gate")
            Response.Builder().request(r).protocol(Protocol.HTTP_1_1).message("").code(if (to != null) 301 else 200)
                .apply { to?.let { header("Location", it) } }.body("".toResponseBody()).build()
        }.build()
        http.newCall(Request.Builder().url(sends[0].first).header("X-Gate", "made-up-gate").build()).execute().close()
        assertEquals("pictures and downloads go the same way", seen, pictures)
        return seen
    }

    @Test fun httpToHttpsOfTheSameNameIsTheOwnServerOnAnyPort() {
        assertEquals("made-up-gate", walk("http://a.test/x" to "https://a.test/x").last().second)
        assertEquals("made-up-gate", walk("http://a.test:8096/x" to "https://a.test:8920/x").last().second)
    }

    @Test fun everyOtherStepLeadsToAnotherServer() {
        for (to in listOf("http://a.test/x", "https://a.test:8920/x", "https://b.test/x", "https://sub.a.test/x")) {
            assertEquals(to to null, walk("https://a.test/x" to to).last())
        }
        assertEquals(null, walk("http://a.test/x" to "http://a.test:8096/x").last().second)
    }

    /** One port that sends every plain request on to https at the same address; what arrived there, by the first byte of a connection. */
    private fun movedOnOnePort(ask: (String) -> Unit): List<String> {
        val seen = CopyOnWriteArrayList<String>()
        ServerSocket(0, 50, InetAddress.getByName("127.0.0.1")).use { door ->
            val at = "127.0.0.1:${door.localPort}"
            thread(isDaemon = true) {
                while (true) {
                    val line = try { door.accept() } catch (_: java.io.IOException) { break }
                    thread(isDaemon = true) {
                        runCatching {
                            line.use {
                                val from = it.getInputStream().buffered()
                                from.mark(1)
                                if (from.read() == 0x16) { seen += "https"; return@use }
                                from.reset()
                                val lines = from.bufferedReader()
                                while (true) {
                                    val first = lines.readLine() ?: break
                                    while (!lines.readLine().isNullOrEmpty()) Unit
                                    seen += "http"
                                    it.getOutputStream().write("HTTP/1.1 301 Moved\r\nLocation: https://$at${first.split(' ')[1]}\r\nContent-Length: 0\r\n\r\n".toByteArray())
                                }
                            }
                        }
                    }
                }
            }
            ask("http://$at/picture")
        }
        return seen
    }

    /** The https side hangs up here, so the request itself fails; it counts that nothing goes out unencrypted a second time. */
    private fun once(seen: List<String>) {
        assertEquals("$seen", 1, seen.count { it == "http" })
        assertTrue("$seen", "https" in seen)
    }

    @Test fun aPictureLeavesThePlainConnectionOnTheSamePort() = once(movedOnOnePort { address ->
        runCatching { OkHttpClient.Builder().withOwnRedirects().build().newCall(Request.Builder().url(address).build()).execute().close() }
    })

    @Test fun aSocketLeavesThePlainConnectionOnTheSamePort() = once(movedOnOnePort { address ->
        val over = CountDownLatch(1)
        OkHttpClient.Builder().withOwnRedirects().build().newWebSocket(Request.Builder().url(address).build(), object : WebSocketListener() {
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = over.countDown()
        })
        assertTrue(over.await(20, TimeUnit.SECONDS))
    })

    /** The method that arrives at [to] when [from] answers a [method] with [code]. */
    private fun method(code: Int, from: String, to: String, method: String): String {
        var last = ""
        RedirectWay.open(from, emptyMap(), method, connect = { url ->
            object : HttpURLConnection(url) {
                override fun connect() {}
                override fun disconnect() {}
                override fun usingProxy() = false
                override fun getHeaderField(name: String?) = if (name == "Location" && url.toString() == from) to else null
                override fun getResponseCode(): Int { last = requestMethod; return if (url.toString() == from) code else 200 }
            }
        })
        return last
    }

    /** A POST to the own server that moved from http to https still does what it was sent for. */
    @Test fun aPostStaysOneOnlyOnTheWayToHttpsOfTheOwnServer() {
        for (code in listOf(301, 302, 307, 308)) {
            assertEquals("$code", "POST", method(code, "http://a.test/x", "https://a.test/x", "POST"))
            assertEquals("$code", "POST", method(code, "http://a.test:8096/x", "https://A.test:8920/x", "POST"))
        }
        assertEquals("GET", method(303, "http://a.test/x", "https://a.test/x", "POST"))
        for (code in listOf(301, 302)) {
            assertEquals("GET", method(code, "http://a.test/x", "https://b.test/x", "POST"))
            assertEquals("GET", method(code, "http://a.test/x", "https://sub.a.test/x", "POST"))
            assertEquals("GET", method(code, "http://a.test/x", "http://a.test/y", "POST"))
            assertEquals("GET", method(code, "https://a.test/x", "http://a.test/x", "POST"))
            assertEquals("DELETE", method(code, "http://a.test/x", "https://a.test/x", "DELETE"))
        }
    }

    @Test fun onlyHttpAddressesAreFollowed() {
        assertEquals(1, walk("https://a.test/x" to "file:///etc/hosts").size)
    }

    @Test fun aShortValueIsLookedForOnlyAsAWhole() {
        val s = SignIn.of("http://a.test/x?token=ab", listOf("X-Flag" to "true"))
        assertEquals("http://b.test/?name=cabin&on=true#p", s.leaveOut("http://b.test/?name=cabin&t=ab&on=true#p"))
        assertTrue(RedirectWay.sameServer(URL("https://A.test/x"), URL("https://a.test:443/y")))
    }
}
