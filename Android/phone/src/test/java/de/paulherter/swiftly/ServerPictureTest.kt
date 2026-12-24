package de.paulherter.swiftly

import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import coil3.ColorImage
import coil3.ImageLoader
import coil3.SingletonImageLoader
import coil3.annotation.DelicateCoilApi
import coil3.decode.DataSource
import coil3.intercept.Interceptor
import coil3.network.HttpException
import coil3.network.NetworkResponse
import coil3.request.ErrorResult
import coil3.request.ImageResult
import coil3.request.SuccessResult
import java.io.IOException
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-355: pictures stayed away for as long as their page stood when the server had been away for more than a few seconds. */
@OptIn(DelicateCoilApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ServerPictureTest {
    @get:Rule val rule = createComposeRule()

    /** Answers with [error] while it is set, then with a picture. */
    private class Server(@Volatile var error: Throwable?) : Interceptor {
        @Volatile var asked = 0
        @Volatile var given = 0
        override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
            asked++
            error?.let { return ErrorResult(null, chain.request, it) }
            given++
            return SuccessResult(ColorImage(0xFF336699.toInt(), 10, 10), chain.request, DataSource.NETWORK)
        }
    }

    private fun page(server: Server, missing: () -> Unit = {}) {
        val context = ApplicationProvider.getApplicationContext<Context>()
        SingletonImageLoader.setUnsafe(ImageLoader.Builder(context).components { add(server) }.build())
        rule.setContent { Box(Modifier.size(100.dp)) { FadingPicture("https://server.test/bild", Modifier.size(100.dp), onMissing = missing) } }
    }

    private fun comesBack() { rule.runOnIdle { ServerReturn.happened() }; rule.waitForIdle() }

    @After fun loader() = SingletonImageLoader.reset()

    @Test fun aPictureLostWhileTheServerWasAwayComesWhenItIsBack() {
        val server = Server(IOException("weg")); var missing = 0
        page(server) { missing++ }
        rule.waitUntil(5_000) { missing == 1 }
        assertEquals("nothing is asked while the server is away", 1, server.asked)
        // Back, but busy: missing again, and one attempt only.
        server.error = HttpException(NetworkResponse(code = 503))
        comesBack()
        rule.waitUntil(5_000) { missing == 2 }
        rule.waitForIdle()
        assertEquals(2, server.asked)
        server.error = null
        comesBack()
        rule.waitUntil(5_000) { server.given == 1 }
        // A picture that is there asks nothing at the next return.
        comesBack()
        assertEquals(3, server.asked)
    }

    @Test fun aPictureTheServerDoesNotHaveStaysMissing() {
        val server = Server(HttpException(NetworkResponse(code = 404))); var missing = 0
        page(server) { missing++ }
        rule.waitUntil(5_000) { missing == 1 }
        comesBack()
        assertEquals(1, server.asked)
    }

    @Test fun anAttemptThatBeganBeforeTheReturnAndFailedAfterItCounts() {
        val miss = PictureMiss()
        miss.starts()
        ServerReturn.happened()
        assertFalse("it still runs", miss.due)
        miss.failed(mayPass = true)
        assertTrue(miss.due)
        miss.again(); miss.starts(); miss.failed(mayPass = true)
        assertFalse("one attempt per return", miss.due)
    }

    /** Every title is there and only pictures are missing: no page asks, so the pictures find out themselves, one at a time. */
    @Test fun missingPicturesAskInTurnUntilOneComes() {
        val probe = PictureProbe({ rule.mainClock.currentTime }, { listOf(3.0, 6.0, 12.0)[minOf(it.toInt(), 2)] })
        val a = PictureMiss(); val b = PictureMiss()
        a.failed(mayPass = true); b.failed(mayPass = true)
        rule.setContent { LaunchedEffect(Unit) { launch { probe.waits(a) }; launch { probe.waits(b) } } }
        rule.waitForIdle()
        fun pass(ms: Long): List<Int> { rule.mainClock.advanceTimeBy(ms); rule.waitForIdle(); return listOf(a.tries, b.tries) }
        assertEquals("not at once", listOf(0, 0), pass(2_500))
        assertEquals("one of them after 3 s", listOf(1, 0), pass(1_000))
        assertEquals(listOf(1, 0), pass(5_000))
        assertEquals("the other one 6 s later", listOf(1, 1), pass(1_000))
        val before = ServerReturn.round
        probe.came(a)
        assertEquals("a picture nobody asked for says nothing", before, ServerReturn.round)
        probe.came(b)
        assertEquals(before + 1, ServerReturn.round)
    }

    @Test fun onlyTheEndOfTheSilenceIsAReturn() {
        var silent by mutableStateOf(false)
        val before = ServerReturn.round
        rule.setContent { TellsServerIsBack(silent) }
        rule.waitForIdle()
        assertEquals(before, ServerReturn.round)
        silent = true; rule.waitForIdle()
        assertEquals(before, ServerReturn.round)
        silent = false; rule.waitForIdle()
        assertEquals(before + 1, ServerReturn.round)
    }
}
