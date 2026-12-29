package de.paulherter.swiftly.tv

import android.content.Context
import android.os.Looper
import androidx.test.core.app.ApplicationProvider
import de.paulherter.swiftly.Media3EngineHost
import de.paulherter.swiftly.PlayerEngine
import de.paulherter.swiftly.StreamForwarder
import de.paulherter.swiftly.rustcore.PlayerBuffer
import de.paulherter.swiftly.rustcore.PlayerEngineEvent
import de.paulherter.swiftly.rustcore.PlayerEngineState
import de.paulherter.swiftly.rustcore.PlayerLive
import de.paulherter.swiftly.rustcore.PlayerLiveKind
import de.paulherter.swiftly.rustcore.PlayerLoad
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import okio.Buffer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File
import java.util.concurrent.ConcurrentLinkedQueue

/** A channel behind a service that refuses everything without the own headers; a film already went through the forwarder. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class LiveBehindGuardTest {
    private val server = MockWebServer()
    private val refused = ConcurrentLinkedQueue<String>()
    private val asked = ConcurrentLinkedQueue<String>()

    @Before fun open() {
        val piece = File("../../xtask/assets/fixture-live-seg-tracks.ts").readBytes()
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                val path = request.requestUrl!!.encodedPath
                if (guarded && request.getHeader("X-Gate") != "open") { refused += path; return MockResponse().setResponseCode(403) }
                asked += path
                fun list(text: String) = MockResponse().setHeader("Content-Type", "application/vnd.apple.mpegurl").setBody(text)
                return when {
                    path.endsWith("master.m3u8") -> list("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8192000,CODECS=\"avc1.42401F,mp4a.40.2\",RESOLUTION=1280x720,FRAME-RATE=24\n/videos/1/live.m3u8?PlaySessionId=s\n")
                    path.endsWith("live.m3u8") -> list("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:2.000000,\nhls/0.ts\n#EXT-X-ENDLIST\n")
                    else -> MockResponse().setHeader("Content-Type", "video/mp2t").setBody(Buffer().write(piece))
                }
            }
        }
        server.start()
    }
    private var guarded = true
    @After fun close() = server.shutdown()

    private fun forwarder(own: Map<String, String>): StreamForwarder {
        val table: (String) -> Map<String, String> = { if (it.startsWith(server.url("/").toString())) own else emptyMap() }
        return StreamForwarder(table, OkHttpClient.Builder().addInterceptor { chain ->
            chain.proceed(chain.request().newBuilder().apply { table(chain.request().url.toString()).forEach { (n, v) -> header(n, v) } }.build())
        }.build())
    }

    private fun request(live: PlayerLive? = null) = PlayerLoad(url = server.url("/videos/1/master.m3u8?api_key=t").toString(), headers = emptyList(), start = null, audioServerIndex = null,
        subtitleServerIndex = -1, externalSubtitles = emptyList(), softwareDecode = false, bufferLevel = PlayerBuffer.entries.first(), frameRateMatch = false, live = live)

    /** Loads the channel until its piece was fetched, a load failed, or time is up. */
    private fun load(through: StreamForwarder): List<PlayerEngineEvent> {
        val seen = ConcurrentLinkedQueue<PlayerEngineEvent>()
        val engine = TvLiveEngine(ApplicationProvider.getApplicationContext<Context>(), through::address) { false }
        engine.events = { seen += it }
        engine.load(request())
        val end = System.currentTimeMillis() + 20_000
        while (asked.none { it.endsWith(".ts") } && seen.none { it is PlayerEngineEvent.LoadFailed } && System.currentTimeMillis() < end) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(10) }
        engine.release(); shadowOf(Looper.getMainLooper()).idle()
        return seen.toList()
    }

    @Test fun `playlists and pieces of a channel carry the own header`() {
        val seen = load(forwarder(mapOf("X-Gate" to "open")))
        assertEquals("refused", emptyList<String>(), refused.toList())
        assertEquals("$seen", listOf("/videos/1/master.m3u8", "/videos/1/live.m3u8", "/videos/1/hls/0.ts"), asked.toList().distinct())
    }

    /** Phone and tablet open a channel through the film player's engine, not through the TV's. */
    private fun loadPhone(through: StreamForwarder): List<PlayerEngineEvent> {
        val seen = ConcurrentLinkedQueue<PlayerEngineEvent>()
        val engine = PlayerEngine(ApplicationProvider.getApplicationContext<Context>(), isTv = false)
        val host = Media3EngineHost(engine, through = through::address)
        host.sink = { seen += it }
        host.load(request(PlayerLive(PlayerLiveKind.HLS, 0u)))
        val end = System.currentTimeMillis() + 20_000
        while (asked.none { it.endsWith(".ts") } && seen.none { it is PlayerEngineEvent.State && it.state is PlayerEngineState.Error } && System.currentTimeMillis() < end) { shadowOf(Looper.getMainLooper()).idle(); Thread.sleep(10) }
        engine.media3Down(); shadowOf(Looper.getMainLooper()).idle()
        return seen.toList()
    }

    @Test fun `on the phone too playlists and pieces carry the own header`() {
        val seen = loadPhone(forwarder(mapOf("X-Gate" to "open")))
        assertEquals("refused", emptyList<String>(), refused.toList())
        assertEquals("$seen", listOf("/videos/1/master.m3u8", "/videos/1/live.m3u8", "/videos/1/hls/0.ts"), asked.toList().distinct())
    }

    @Test fun `without own headers the phone asks the server itself`() {
        guarded = false
        val through = forwarder(emptyMap())
        loadPhone(through)
        assertEquals(0, through.currentPort)
        assertTrue("$asked", asked.any { it.endsWith("/hls/0.ts") })
    }

    @Test fun `without own headers the player the player asks the server itself`() {
        guarded = false
        val through = forwarder(emptyMap())
        load(through)
        assertEquals(0, through.currentPort)
        assertTrue("$asked", asked.any { it.endsWith("/hls/0.ts") })
    }

    @Test fun `a piece on another server is fetched without the own header and the sign-in`() {
        val other = MockWebServer().apply { enqueue(MockResponse().setBody("piece")); start() }
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest) = MockResponse().setResponseCode(302)
                .setHeader("Location", other.url("/piece?api_key=made-up-token&n=1"))
        }
        val address = forwarder(mapOf("X-Gate" to "open")).address(server.url("/videos/1/0.ts?api_key=made-up-token").toString())
        assertEquals("piece", java.net.URL(address).readText())
        val arrived = other.takeRequest()
        assertEquals("/piece?n=1", arrived.path)
        assertEquals(null, arrived.getHeader("X-Gate"))
        other.shutdown()
    }
}
