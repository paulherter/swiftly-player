package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.host.withOwnHeaders
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URI
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * The forwarder in front of VLC (issue #4) against an outpost server: same cases as
 * `StreamNextLeaderTests` in JellyfinKit, plus pause and cancel take effect immediately,
 * not only at the upper limit.
 */
class StreamNextLeaderTest {

    /** 1 MiB; every byte is derivable from its position. */
    private val file = ByteArray(1 shl 20) { (it * 31 + 7).toByte() }

    private fun nextLeader(entries: PreItem?): StreamForwarder {
        val headers: (String) -> Map<String, String> = { url ->
            if (entries != null && url.startsWith("http://127.0.0.1:${entries.port}/")) mapOf("X-Vorposten" to "offen") else emptyMap()
        }
        // Like `OwnHeadersCatch`, with the test's own header table.
        val interceptor = Interceptor { chain ->
            val a = chain.request()
            val f = headers(a.url.toString())
            if (f.isEmpty()) chain.proceed(a)
            else chain.proceed(a.newBuilder().apply { f.forEach { (n, w) -> header(n, w) } }.build())
        }
        return StreamForwarder(headers, OkHttpClient.Builder().addInterceptor(interceptor).build())
    }

    @Test fun withoutHeadersStaysAddress() {
        val w = nextLeader(null)
        val u = "https://ohne-koepfe.test/Videos/1/stream.mkv?static=true"
        assertEquals(u, w.address(u))
        assertEquals(0, w.currentPort)
    }

    @Test fun headersGoWith() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            assertEquals(403, raw(entries.port, "/Videos/1/stream.mkv").status)
            val redirected = URI(w.address(entries.url("/Videos/1/stream.mkv?static=true&api_key=geheim")))
            assertEquals("127.0.0.1", redirected.host)
            assertEquals(w.currentPort, redirected.port)
            assertTrue(redirected.path.endsWith("/Videos/1/stream.mkv"))
            assertEquals("static=true&api_key=geheim", redirected.rawQuery)
            val a = raw(redirected)
            assertEquals(200, a.status)
            assertEquals("${file.size}", a.fields["content-length"])
            assertTrue(a.body.contentEquals(file))
            assertEquals("static=true&api_key=geheim", entries.lastQuery)
        }
    }

    @Test fun sectionMultipleConnection() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/Videos/1/stream.mkv")))
            val done = CountDownLatch(6)
            val error = AtomicInteger(0)
            repeat(6) { i ->
                Thread {
                    val from = i * 100_000 + 17; val until = from + 4_999
                    val a = raw(u, "bytes=$from-$until")
                    val good = a.status == 206 && a.fields["content-range"] == "bytes $from-$until/${file.size}" &&
                        a.fields["accept-ranges"] == "bytes" && a.body.contentEquals(file.copyOfRange(from, until + 1))
                    if (!good) error.incrementAndGet()
                    done.countDown()
                }.start()
            }
            assertTrue(done.await(20, TimeUnit.SECONDS))
            assertEquals(0, error.get())
        }
    }

    @Test fun wrongMark() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/Videos/1/stream.mkv")))
            val mark = u.path.split("/")[1]
            assertEquals(404, raw(w.currentPort, "/${mark.reversed()}/Videos/1/stream.mkv").status)
            assertEquals(404, raw(w.currentPort, "/Videos/1/stream.mkv").status)
            assertEquals(0, entries.askFor.get())
        }
    }

    @Test fun cancelActsImmediate() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/endlos")))
            val v = Socket(InetAddress.getByName("127.0.0.1"), u.port)
            v.getOutputStream().write("GET ${u.rawPath} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
            val buffer = ByteArray(65536)
            var hasRead = 0
            val on = v.getInputStream()
            while (hasRead < 200_000) { val n = on.read(buffer); if (n <= 0) break; hasRead += n }
            assertTrue(hasRead >= 200_000)
            v.close()
            // The outpost notices when its send fails, within a second.
            repeat(20) { if (!entries.endlessCancelled.get()) Thread.sleep(50) }
            assertTrue("Anfrage beim Server lief weiter", entries.endlessCancelled.get())
        }
    }

    @Test fun pauseHoldsServerAn() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/endlos")))
            Socket(InetAddress.getByName("127.0.0.1"), u.port).use { v ->
                v.getOutputStream().write("GET ${u.rawPath} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
                assertTrue(v.getInputStream().read(ByteArray(65536)) > 0)
                Thread.sleep(1500)
                val a = entries.endlessSent.get()
                Thread.sleep(1000)
                val b = entries.endlessSent.get()
                // Stalled: only the socket buffers are filled, no backlog up to 64 MiB.
                assertTrue("lief weiter: ${b - a}", b - a < (1 shl 20))
                assertTrue("zu viel gepuffert: $b", b < (16 shl 20))
                assertTrue(!entries.endlessCancelled.get())
            }
        }
    }

    @Test fun listBecomesWritten() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/Videos/1/master.m3u8?api_key=geheim")))
            val mark = u.path.split("/")[1]
            val a = raw(u)
            assertEquals(200, a.status)
            val text = String(a.body)
            val rows = text.split("\n")
            assertTrue(rows.contains("main.m3u8?api_key=geheim"))
            assertTrue(rows.contains("/$mark/Videos/1/hls/0.ts"))
            assertTrue(rows.contains("http://127.0.0.1:${w.currentPort}/$mark/Videos/1/hls/1.ts"))
            assertTrue(rows.contains("https://fremd.test/werbung.ts"))
            assertTrue(text.contains("URI=\"/$mark/Videos/1/init.mp4\""))
            assertEquals("${a.body.size}", a.fields["content-length"])
        }
    }

    /** A forwarder for servers with own headers at these addresses. */
    private fun forwarder(vararg own: String): StreamForwarder {
        val table: (String) -> Map<String, String> = { url -> if (own.any(url::startsWith)) mapOf("X-Gate" to "made-up-gate") else emptyMap() }
        return StreamForwarder(table, OkHttpClient.Builder().addInterceptor { chain ->
            chain.proceed(chain.request().withOwnHeaders(table(chain.request().url.toString())))
        }.build())
    }

    private fun server(answer: (RecordedRequest) -> MockResponse) = MockWebServer().apply {
        dispatcher = object : Dispatcher() { override fun dispatch(request: RecordedRequest) = answer(request) }
        start(InetAddress.getByName("127.0.0.1"), 0)
    }

    /** The list came over https: a piece over http, or at another server, gets no own headers, also when there are some for it. */
    @Test fun aPieceOutsideTheOwnServerGetsNoOwnHeaders() {
        val w = forwarder("https://jf.guard.test/", "http://jf.guard.test/", "https://other.guard.test/")
        val asked = "https://jf.guard.test/a/main.m3u8?api_key=made-up-key".toHttpUrl()
        val mark = URI(w.address(asked.toString())).path.split("/")[1]
        val list = "http://jf.guard.test/1.ts?api_key=made-up-key&n=1\r\nhttps://other.guard.test/2.ts\r\nhttps://jf.guard.test/3.ts\r\n/4.ts\r\n5.ts\r\ndata:x"
        val rows = w.listWrite(list, mark, asked, asked, false).split("\r\n")
        assertEquals(listOf("http://jf.guard.test/1.ts?n=1", "https://other.guard.test/2.ts",
            "http://127.0.0.1:${w.currentPort}/$mark/3.ts", "/$mark/4.ts", "5.ts", "data:x"), rows)
    }

    /** The own server moved the list: its relative pieces lie where it came from. */
    @Test fun aListThatMovedOnTheOwnServerKeepsItsPlace() {
        val w = forwarder("http://jf.guard.test/")
        val asked = "http://jf.guard.test/a/main.m3u8".toHttpUrl()
        val mark = URI(w.address(asked.toString())).path.split("/")[1]
        val here = "http://127.0.0.1:${w.currentPort}/$mark"
        assertEquals("$here/b/0.ts\n$here/1.ts", w.listWrite("0.ts\n/1.ts", mark, asked, "http://jf.guard.test/b/main.m3u8".toHttpUrl(), false))
        // From http to https: asked for at the address the headers belong to.
        assertEquals("$here/a/0.ts", w.listWrite("0.ts", mark, asked, "https://jf.guard.test/a/main.m3u8".toHttpUrl(), false))
    }

    /** A list of another server, with the type and the name of one or without: nothing in it leads to the own one through here. */
    @Test fun aListOfAnotherServerOpensNothingAtTheOwnOne() {
        var own = ""
        val other = server { r ->
            val type = if (r.path!!.endsWith(".m3u8")) "application/vnd.apple.mpegurl" else "application/octet-stream"
            MockResponse().setHeader("Content-Type", type).setBody("\uFEFF#EXTM3U\r\n${own}private/0.ts\r\n1.ts\r\n")
        }
        val first = server { r -> MockResponse().setResponseCode(302).setHeader("Location", other.url("/live" + r.path)) }
        own = first.url("/").toString()
        val w = forwarder(own)
        try {
            for (name in listOf("watch", "main.m3u8")) {
                val a = raw(URI(w.address(own + name)))
                assertEquals(200, a.status)
                assertEquals("#EXTM3U\r\n${own}private/0.ts\r\n${other.url("/live/1.ts")}\r\n", String(a.body))
                assertEquals(null, other.takeRequest().getHeader("X-Gate"))
            }
        } finally { first.shutdown(); other.shutdown() }
    }

    /** Over another server and back: the own one gets nothing any more, for its list and for what that names. */
    @Test fun aListOnTheWayBackBringsNothingAlong() {
        var back = ""
        val other = server { MockResponse().setResponseCode(302).setHeader("Location", back) }
        val first = server { r ->
            if (r.path == "/back/main.m3u8") MockResponse().setBody("#EXTM3U\n0.ts")
            else MockResponse().setResponseCode(302).setHeader("Location", other.url("/"))
        }
        back = first.url("/back/main.m3u8").toString()
        val w = forwarder(first.url("/").toString())
        try {
            val a = raw(URI(w.address(first.url("/main.m3u8").toString())))
            assertEquals("#EXTM3U\n${first.url("/back/0.ts")}", String(a.body))
            assertEquals("made-up-gate", first.takeRequest().getHeader("X-Gate"))
            assertEquals(null, first.takeRequest().getHeader("X-Gate"))
        } finally { first.shutdown(); other.shutdown() }
    }

    /** A slow tuner sends the head long before the first bytes: it reaches the player at once. */
    @Test fun theHeadOfAFilmDoesNotWaitForItsFirstBytes() {
        ServerSocket(0, 50, InetAddress.getByName("127.0.0.1")).use { tuner ->
            tuner.soTimeout = 10_000
            val base = "http://127.0.0.1:${tuner.localPort}/"
            val w = forwarder(base)
            val u = URI(w.address(base + "channel"))
            Socket(InetAddress.getByName("127.0.0.1"), u.port).use { player ->
                player.soTimeout = 8_000
                player.getOutputStream().write("GET ${u.rawPath} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
                tuner.accept().use { asked ->
                    assertNotNull(RequestHeader.read(asked.getInputStream()))
                    Thread.sleep(300)
                    asked.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 4\r\nConnection: close\r\n\r\n".toByteArray())
                    // The body only follows once the player has the head.
                    val head = StringBuilder()
                    while (!head.endsWith("\r\n\r\n")) { val b = player.getInputStream().read(); assertTrue(b >= 0); head.append(b.toChar()) }
                    assertTrue("$head", head.startsWith("HTTP/1.1 200 "))
                    asked.getOutputStream().write("film".toByteArray())
                    assertEquals("film", String(player.getInputStream().readBytes()))
                }
            }
            w.end()
        }
    }

    /** Only picture and sound are clear, and the types of playlists, which begin like those of sound, stay playlists. */
    @Test fun typesThatLeaveItOpen() {
        for (open in listOf("", "application/octet-stream", "text/plain")) assertTrue(open, StreamForwarder.typeIsOpen(open))
        for (clear in listOf("video/mp2t", "Video/MP4; codecs=x", "audio/mpeg")) assertFalse(clear, StreamForwarder.typeIsOpen(clear))
        for (type in listOf("audio/mpegurl", "audio/x-mpegurl")) {
            val own = server { MockResponse().setHeader("Content-Type", type).setBody("#EXTM3U\n/a.ts") }
            val w = forwarder(own.url("/").toString())
            try {
                val u = URI(w.address(own.url("/channel").toString()))
                assertEquals("#EXTM3U\n/${u.path.split("/")[1]}/a.ts", String(raw(u).body))
            } finally { w.end(); own.shutdown() }
        }
    }

    @Test fun aPartOfAListIsNotPassedOn() {
        val own = server { MockResponse().setResponseCode(206).setHeader("Content-Range", "bytes 0-19/400").setBody("#EXTM3U\nhttp://a.tes") }
        val w = forwarder(own.url("/").toString())
        try {
            val a = raw(URI(w.address(own.url("/film").toString())), "bytes=0-19")
            assertEquals(502, a.status)
            assertEquals(0, a.body.size)
        } finally { own.shutdown() }
    }

    @Test fun aListIsKnownByItsBeginning() {
        for (yes in listOf("#EXTM3U", "\r\n #EXTM3U\r\n", "\uFEFF#EXTM3U\n")) assertTrue(yes, StreamForwarder.startsList(yes.toByteArray()))
        for (no in listOf("", "#EXTINF:4,", "the film", "1\n00:00:01,000")) assertFalse(no, StreamForwarder.startsList(no.toByteArray()))
        assertFalse(StreamForwarder.isPart(null))
        assertFalse(StreamForwarder.isPart("bytes 0-99/100"))
        assertTrue(StreamForwarder.isPart("bytes 0-98/100"))
        assertTrue(StreamForwarder.isPart("bytes 1-99/100"))
    }

    /** Connections that say nothing never keep the player out, however many they are; the oldest of them close. */
    @Test fun strangersNeverKeepThePlayerOut() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val u = URI(w.address(entries.url("/Videos/1/stream.mkv")))
            val silent = List(StreamForwarder.MostStrangers + 8) { Socket(InetAddress.getByName("127.0.0.1"), u.port) }
            try {
                assertTrue(raw(u).body.contentEquals(file))
                silent.first().soTimeout = 5_000
                // Closed: the end or a reset, never the time limit.
                val end = runCatching { silent.first().getInputStream().read() }
                assertTrue("$end", end.getOrNull() == -1 || end.exceptionOrNull().let { it != null && it !is SocketTimeoutException })
            } finally { silent.forEach { it.close() }; w.end() }
        }
    }

    /** Forty subtitles wait for a slow server: the film and a jump in it come at once. */
    @Test fun manySubtitlesNeverHoldUpTheFilm() {
        val asked = CountDownLatch(40); val answer = CountDownLatch(1)
        val own = server { r ->
            if (r.path!!.endsWith(".srt")) { asked.countDown(); answer.await(30, TimeUnit.SECONDS); MockResponse().setBody("Hi") }
            else MockResponse().setBody("film")
        }
        val w = forwarder(own.url("/").toString())
        try {
            val subtitle = URI(w.address(own.url("/1.srt").toString()))
            val got = CountDownLatch(40)
            repeat(40) { Thread { if (String(raw(subtitle).body) == "Hi") got.countDown() }.start() }
            assertTrue(asked.await(20, TimeUnit.SECONDS))
            val film = URI(w.address(own.url("/film.mkv").toString()))
            repeat(2) { assertEquals("film", String(raw(film).body)) }
            answer.countDown()
            assertTrue(got.await(20, TimeUnit.SECONDS))
        } finally { answer.countDown(); w.end(); own.shutdown() }
    }

    /** The player leaves before the server has answered: the request ends. One that waits gets its answer, however late. */
    @Test fun aRequestEndsWithItsPlayer() {
        ServerSocket(0, 50, InetAddress.getByName("127.0.0.1")).use { silent ->
            silent.soTimeout = 10_000
            val base = "http://127.0.0.1:${silent.localPort}/"
            val w = forwarder(base)
            val u = URI(w.address(base + "film.mkv"))
            val player = Socket(InetAddress.getByName("127.0.0.1"), u.port)
            player.getOutputStream().write("GET ${u.rawPath} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
            silent.accept().use { request ->
                assertNotNull(RequestHeader.read(request.getInputStream()))
                request.soTimeout = 2_500
                assertThrows(SocketTimeoutException::class.java) { request.getInputStream().read() }
                player.close()
                request.soTimeout = 10_000
                assertEquals(-1, request.getInputStream().read())
            }
            w.end()
        }
        val late = server { Thread.sleep(2_500); MockResponse().setBody("film") }
        val w = forwarder(late.url("/").toString())
        try { assertEquals("film", String(raw(URI(w.address(late.url("/film.mkv").toString()))).body)) } finally { w.end(); late.shutdown() }
    }

    /** The last player gone, everything closes; one that is still there keeps it. */
    @Test fun everythingClosesWithTheFilm() {
        PreItem(file).use { entries ->
            val w = nextLeader(entries)
            val film = Any(); val channel = Any()
            w.hold(film); w.hold(channel)
            val u = URI(w.address(entries.url("/endlos")))
            Socket(InetAddress.getByName("127.0.0.1"), u.port).use { v ->
                v.getOutputStream().write("GET ${u.rawPath} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".toByteArray())
                assertTrue(v.getInputStream().read(ByteArray(65536)) > 0)
                w.letGo(channel); w.letGo(channel)
                assertEquals(u.port, w.currentPort)
                w.letGo(film)
                assertEquals(0, w.currentPort)
                // Paused: nothing is read here, and the request at the server ends all the same.
                repeat(100) { if (!entries.endlessCancelled.get()) Thread.sleep(50) }
                assertTrue("still asked for", entries.endlessCancelled.get())
            }
            assertTrue(runCatching { Socket(InetAddress.getByName("127.0.0.1"), u.port).close() }.isFailure)
            // The next film starts anew, and the old address no longer counts.
            val next = URI(w.address(entries.url("/Videos/1/stream.mkv")))
            assertEquals(200, raw(next).status)
            assertEquals(404, raw(next.port, u.rawPath).status)
            w.end()
        }
    }

    @Test fun requestHeader() {
        val k = RequestHeader.dismantle("GET /a/b?c=d HTTP/1.1\r\nRange: bytes=0-\r\nUser-Agent: VLC\r\n\r\n")
        assertNotNull(k)
        assertEquals("GET", k!!.procedure)
        assertEquals("/a/b?c=d", k.target)
        assertEquals("bytes=0-", k.headers["range"])
        assertEquals("VLC", k.headers["user-agent"])
    }

    // MARK: Helpers

    private class RawResponse(val status: Int = 0, val fields: Map<String, String> = emptyMap(), val body: ByteArray = ByteArray(0))

    private fun raw(u: URI, range: String? = null): RawResponse =
        raw(u.port, u.rawPath + (u.rawQuery?.let { "?$it" } ?: ""), range)

    /** A request as VLC makes it, over a raw socket. */
    private fun raw(port: Int, path: String, range: String? = null): RawResponse {
        Socket(InetAddress.getByName("127.0.0.1"), port).use { v ->
            var header = "GET $path HTTP/1.1\r\nHost: 127.0.0.1:$port\r\nUser-Agent: VLC/4.0.0\r\n"
            if (range != null) header += "Range: $range\r\n"
            v.getOutputStream().write((header + "\r\n").toByteArray())
            val everything = v.getInputStream().readBytes()
            val t = (0..everything.size - 4).firstOrNull {
                everything[it] == 13.toByte() && everything[it + 1] == 10.toByte() && everything[it + 2] == 13.toByte() && everything[it + 3] == 10.toByte()
            } ?: return RawResponse()
            val rows = String(everything, 0, t, Charsets.ISO_8859_1).split("\r\n")
            val status = rows.first().split(" ").getOrNull(1)?.toIntOrNull() ?: 0
            val fields = rows.drop(1).mapNotNull { z ->
                val d = z.indexOf(':'); if (d < 0) null else z.substring(0, d).lowercase() to z.substring(d + 1).trim()
            }.toMap()
            return RawResponse(status, fields, everything.copyOfRange(t + 4, everything.size))
        }
    }

    /** A server behind an outpost: without `X-PreItem: offen` it answers 403. */
    private class PreItem(private val file: ByteArray) : AutoCloseable {
        private val listener = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
        val port: Int = listener.localPort
        val askFor = AtomicInteger(0)
        @Volatile var lastQuery: String? = null
        val endlessCancelled = AtomicBoolean(false)
        val endlessSent = AtomicLong(0)

        init {
            Thread {
                while (true) {
                    val v = try { listener.accept() } catch (_: Exception) { break }
                    Thread { try { operate(v) } catch (_: Exception) {} finally { runCatching { v.close() } } }.start()
                }
            }.apply { isDaemon = true }.start()
        }

        override fun close() { listener.close() }

        fun url(path: String) = "http://127.0.0.1:$port$path"

        private fun operate(v: Socket) {
            val a = RequestHeader.read(java.io.BufferedInputStream(v.getInputStream())) ?: return  // lint-silent-skip: ok socket helper of the fake server, not a test body
            val out: OutputStream = v.getOutputStream()
            if (a.headers["x-vorposten"] != "offen") {
                out.write("HTTP/1.1 403 Forbidden\r\nContent-Type: text/html\r\nContent-Length: 5\r\nConnection: close\r\n\r\nnein!".toByteArray())
                return
            }
            val parts = a.target.split("?", limit = 2)
            askFor.incrementAndGet()
            lastQuery = parts.getOrNull(1)
            when (parts[0]) {
                "/endlos" -> {
                    out.write("HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nConnection: close\r\n\r\n".toByteArray())
                    val piece = ByteArray(16384) { 0x42 }
                    try {
                        repeat(100_000) { out.write(piece); endlessSent.addAndGet(piece.size.toLong()) }
                    } catch (_: Exception) {}
                    endlessCancelled.set(true)
                }
                "/Videos/1/master.m3u8" -> {
                    val list = listOf("#EXTM3U", "#EXT-X-MAP:URI=\"/Videos/1/init.mp4\"", "main.m3u8?api_key=geheim",
                        "/Videos/1/hls/0.ts", url("/Videos/1/hls/1.ts"), "https://fremd.test/werbung.ts").joinToString("\n")
                    val d = list.toByteArray()
                    out.write("HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: ${d.size}\r\nConnection: close\r\n\r\n".toByteArray())
                    out.write(d)
                }
                else -> {
                    var from = 0; var until = file.size - 1; var status = "200 OK"; var section = ""
                    val r = a.headers["range"]
                    if (r != null && r.startsWith("bytes=")) {
                        val z = r.substring(6).split("-")
                        from = z[0].toIntOrNull() ?: 0
                        z.getOrNull(1)?.toIntOrNull()?.let { until = minOf(it, file.size - 1) }
                        status = "206 Partial Content"
                        section = "Content-Range: bytes $from-$until/${file.size}\r\n"
                    }
                    out.write("HTTP/1.1 $status\r\nContent-Type: video/x-matroska\r\nAccept-Ranges: bytes\r\n${section}Content-Length: ${until - from + 1}\r\nConnection: close\r\n\r\n".toByteArray())
                    out.write(file, from, until - from + 1)
                }
            }
            out.flush()
        }
    }
}
