package de.paulherter.swiftly

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import coil3.ColorImage
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.annotation.DelicateCoilApi
import coil3.decode.DataSource
import coil3.intercept.Interceptor
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.ImageResult
import coil3.request.SuccessResult
import de.paulherter.swiftly.design.parts.LocalSwiftlyZoomPicture
import java.io.IOException
import java.net.SocketTimeoutException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 22.12.: the film page twice without its head picture, there at the third opening: one lost answer left it empty for good. */
@OptIn(DelicateCoilApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class PictureRetryTest {
    @get:Rule val rule = createComposeRule()
    private val context: Context get() = ApplicationProvider.getApplicationContext()

    /** Answers the first [failures] requests with [error], then with a picture. */
    private class Server(val failures: Int, val error: Throwable) : Interceptor {
        var asked = 0
        override suspend fun intercept(chain: Interceptor.Chain): ImageResult =
            if (asked++ < failures) ErrorResult(null, chain.request, error)
            else SuccessResult(ColorImage(0xFF336699.toInt(), 10, 10), chain.request, DataSource.NETWORK)
    }

    private fun result(server: Server): ImageResult = runBlocking {
        ImageLoader.Builder(context).components { add(PictureRetry); add(server) }.build()
            .execute(ImageRequest.Builder(context).data("https://server.test/bild").build())
    }

    @Test fun oneLostAnswerDoesNotLeaveThePlaceEmpty() {
        val server = Server(1, SocketTimeoutException())
        assertTrue(result(server) is SuccessResult)
        assertEquals(2, server.asked)
    }

    @Test fun aServerThatStaysAwayIsAskedThreeTimes() {
        val server = Server(99, IOException("weg"))
        assertTrue(result(server) is ErrorResult)
        assertEquals(3, server.asked)
    }

    @Test fun aRequestWithoutAnAddressIsAskedOnce() {
        val server = Server(99, IllegalArgumentException("nichts"))
        assertTrue(result(server) is ErrorResult)
        assertEquals(1, server.asked)
    }

    @Test fun onlyWhatCanPassIsAskedAgain() {
        for (code in listOf(500, 502, 503, 504, 408, 429)) assertTrue("$code", PictureRetry.passingCode(code))
        for (code in listOf(400, 401, 403, 404, 410)) assertFalse("$code", PictureRetry.passingCode(code))
    }

    /** Opened from a poster, the head draws no stand-in (it is upright), and the grey surface was held back for it: the head was empty. */
    @Test fun aHeadWhosePictureNeverComesShowsTheGreySurfaceAlsoWhenOpenedFromATile() {
        SingletonImageLoader.setUnsafe(ImageLoader.Builder(context).components { add(Server(99, IllegalArgumentException("nichts"))) }.build())
        try {
            rule.setContent {
                androidx.compose.runtime.CompositionLocalProvider(LocalSwiftlyZoomPicture provides { }) {
                    Box(Modifier.size(360.dp, 350.dp)) { HeroPicture("https://server.test/bild", null, null) }
                }
            }
            rule.waitUntil(5_000) { rule.onAllNodes(androidx.compose.ui.test.hasTestTag("hero-surface")).fetchSemanticsNodes().isNotEmpty() }
            rule.onNodeWithTag("hero-surface").assertIsDisplayed()
        } finally { SingletonImageLoader.reset() }
    }

    /** F-95: a head without an address of its own is not empty either, it asks for the tile's picture, and again when that is lost. */
    @Test fun aHeadWithoutItsOwnAddressAsksForTheTilesPicture() {
        val server = Server(1, IOException("weg"))
        val asked = java.util.concurrent.CopyOnWriteArrayList<Any>()
        val notes = object : Interceptor {
            override suspend fun intercept(chain: Interceptor.Chain): ImageResult { asked += chain.request.data; return chain.proceed() }
        }
        SingletonImageLoader.setUnsafe(ImageLoader.Builder(context).components { add(PictureRetry); add(notes); add(server) }.build())
        try {
            rule.setContent { Box(Modifier.size(360.dp, 350.dp)) { HeroPicture(null, "https://server.test/kachel", null) } }
            rule.waitUntil(10_000) { server.asked == 2 }
            assertEquals(setOf<Any>("https://server.test/kachel"), asked.toSet())
            rule.onAllNodes(androidx.compose.ui.test.hasTestTag("hero-surface")).fetchSemanticsNodes().let { assertTrue(it.isEmpty()) }
        } finally { SingletonImageLoader.reset() }
    }
}
