package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.SocketFailure
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** The control channel behind a service that refuses everything without the own headers. */
class WebSocketHeadersTest {
    private val own = MockWebServer()
    private val foreign = MockWebServer()

    @Before fun open() { own.start(); foreign.start() }
    @After fun close() { own.shutdown(); foreign.shutdown() }

    private fun upgrade() = MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) { webSocket.send("hello") }
        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) { webSocket.close(code, null) }
    })

    private fun guard() = object : Dispatcher() {
        override fun dispatch(request: RecordedRequest) =
            if (request.getHeader("X-Gate") == "open") upgrade() else MockResponse().setResponseCode(403)
    }

    private fun address(server: MockWebServer) = server.url("/socket?ApiKey=t").toString().replaceFirst("http", "ws")

    /** The table answers for the own server alone, like the core's rule. */
    private val table: (String) -> Map<String, String> = {
        if (it.startsWith(own.url("/").toString())) mapOf("X-Gate" to "open") else emptyMap()
    }

    private fun failure(link: AndroidWebSocketLink): Throwable? =
        runBlocking { runCatching { withTimeout(10_000) { link.connect(address(own)) } }.exceptionOrNull() }

    @Test fun `opens behind a guard that wants the own header`() = runBlocking {
        own.dispatcher = guard()
        val link = AndroidWebSocketLink(table)
        withTimeout(10_000) { link.connect(address(own)); assertEquals("hello", link.receive()) }
        link.closeLink()
    }

    @Test fun `without own headers the guard refuses and nothing is added`() {
        own.dispatcher = guard()
        val failure = failure(AndroidWebSocketLink({ emptyMap() }))
        assertTrue("$failure", failure is SocketFailure.SetupFailed)
        assertNull(own.takeRequest().getHeader("X-Gate"))
    }

    @Test fun `a redirect to a foreign host gets nothing`() {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/socket")))
        foreign.enqueue(upgrade())
        val failure = failure(AndroidWebSocketLink(table))
        assertEquals("the foreign host was asked", 0, foreign.requestCount)
        assertTrue("$failure", failure is SocketFailure.SetupFailed)
    }

    @Test fun `without own headers a redirect is followed as before`() = runBlocking {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/socket")))
        foreign.enqueue(upgrade())
        val link = AndroidWebSocketLink({ emptyMap() })
        withTimeout(10_000) { link.connect(address(own)); assertEquals("hello", link.receive()) }
        link.closeLink()
    }

    @Test fun `a followed redirect leaves the sign-in in the address behind`() = runBlocking {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/socket?ApiKey=t&device=d")))
        foreign.enqueue(upgrade())
        val link = AndroidWebSocketLink({ emptyMap() })
        withTimeout(10_000) { link.connect(address(own)); assertEquals("hello", link.receive()) }
        assertEquals("/socket?device=d", foreign.takeRequest().path)
        link.closeLink()
    }
}
