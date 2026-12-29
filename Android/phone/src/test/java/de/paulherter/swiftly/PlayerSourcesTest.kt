package de.paulherter.swiftly

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import java.net.InetAddress
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What a server that sends the player on to another one makes it tell there: nothing it signed in with. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class PlayerSourcesTest {
    private val own = MockWebServer()
    private val other = MockWebServer()
    private val token = "0123456789abcdef"

    @Before fun start() { own.start(InetAddress.getByName("127.0.0.1"), 0); other.start(InetAddress.getByName("127.0.0.1"), 0) }
    @After fun stop() { own.shutdown(); other.shutdown() }

    private fun read(sources: DataSource.Factory, address: String, from: Long = 0): Pair<String, Uri?> {
        val source = sources.createDataSource()
        source.open(DataSpec.Builder().setUri(address).setPosition(from).build())
        val text = StringBuilder(); val buffer = ByteArray(1024)
        while (true) { val n = source.read(buffer, 0, buffer.size); if (n == C.RESULT_END_OF_INPUT) break; text.append(String(buffer, 0, n)) }
        return (text.toString() to source.uri).also { source.close() }
    }
    private fun clean(r: RecordedRequest) {
        assertFalse(r.path!!, token in r.path!!)
        assertTrue(r.headers.toString(), r.headers.none { token in it.second })
    }
    private fun on(to: String, code: Int = 302) = MockResponse().setResponseCode(code).setHeader("Location", to)

    @Test fun aFilmSentToAnotherServerTellsItNothing() {
        for (name in listOf("127.0.0.1", "localhost")) for (code in listOf(302, 307)) {
            own.enqueue(on("http://$name:${other.port}/film.mkv?api_key=$token&static=true", code))
            other.enqueue(MockResponse().setResponseCode(206).setHeader("Content-Range", "bytes 5-8/9").setBody("film"))
            val (text, at) = read(PlayerSources.of(), "http://127.0.0.1:${own.port}/Videos/1/stream?api_key=$token&static=true", from = 5)
            assertEquals("film", text)
            assertTrue(own.takeRequest().path!!.contains(token))
            val there = other.takeRequest()
            clean(there)
            assertEquals("/film.mkv?static=true", there.path)
            assertEquals("bytes=5-", there.getHeader("Range"))
            assertEquals("Swiftly", there.getHeader("User-Agent"))
            // A playlist's relative pieces are looked for where it came from.
            assertEquals("http://$name:${other.port}/film.mkv?static=true", at.toString())
        }
    }

    @Test fun aHeaderOfTheUserUnderTheNameOfThePlayerStaysWithItsServer() {
        own.enqueue(on("http://localhost:${other.port}/film.mkv"))
        other.enqueue(MockResponse().setBody("film"))
        val address = "http://127.0.0.1:${own.port}/film.mkv"
        assertEquals("film", read(PlayerSources.of(address, mapOf("User-Agent" to "made-up-agent")), address).first)
        assertEquals("made-up-agent", own.takeRequest().getHeader("User-Agent"))
        assertEquals("Swiftly", other.takeRequest().getHeader("User-Agent"))
    }

    @Test fun theOwnServerGetsEverythingAgain() {
        own.enqueue(on("/other/way.m3u8?api_key=$token"))
        own.enqueue(MockResponse().setBody("list"))
        val address = "http://127.0.0.1:${own.port}/live.m3u8?api_key=$token"
        assertEquals("list", read(PlayerSources.of(address, mapOf("X-Emby-Token" to token)), address).first)
        repeat(2) { val r = own.takeRequest(); assertEquals(token, r.getHeader("X-Emby-Token")); assertTrue(token in r.path!!) }
    }

    @Test fun aChannelsHeadersStayWithItsServerAlsoForThePiecesOfItsPlaylist() {
        val address = "http://127.0.0.1:${own.port}/live.m3u8"
        val sources = PlayerSources.of(address, mapOf("X-Emby-Token" to token))
        own.enqueue(on("http://127.0.0.1:${other.port}/live.m3u8"))
        other.enqueue(MockResponse().setBody("list"))
        other.enqueue(MockResponse().setBody("piece"))
        val (_, at) = read(sources, address)
        read(sources, at!!.buildUpon().path("/hls/1.ts").build().toString())
        assertEquals(token, own.takeRequest().getHeader("X-Emby-Token"))
        repeat(2) { val r = other.takeRequest(); clean(r); assertNull(r.getHeader("X-Emby-Token")) }
    }

    @Test fun anAnswerOfTheServerIsStillReadAsOne() {
        own.enqueue(MockResponse().setResponseCode(404))
        val e = assertThrows(HttpDataSource.InvalidResponseCodeException::class.java) { read(PlayerSources.of(), "http://127.0.0.1:${own.port}/gone") }
        assertEquals(404, e.responseCode)
    }
}
