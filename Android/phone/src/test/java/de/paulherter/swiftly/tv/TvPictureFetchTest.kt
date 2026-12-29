package de.paulherter.swiftly.tv

import android.app.Application
import de.paulherter.swiftly.rustcore.legacyOwnHeadersSet
import java.io.File
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-496: how the app fetches a picture for the TV home screen: only pictures, and no other server learns the sign-in. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class TvPictureFetchTest {
    @get:Rule val folder = TemporaryFolder()
    private val own = MockWebServer()
    private val foreign = MockWebServer()
    private val address get() = own.url("/Items/m1/Images/Primary?tag=aa&ApiKey=made-up-token").toString()
    private val server get() = own.url("/").toString().trimEnd('/')

    @Before fun open() {
        own.start(); foreign.start()
        legacyOwnHeadersSet(server, """[{"name":"X-Gate","wert":"made-up-gate"}]""")
    }
    @After fun close() { legacyOwnHeadersSet(server, "[]"); own.shutdown(); foreign.shutdown() }

    private fun picture() = MockResponse().setHeader("Content-Type", "image/webp").setBody("a picture")
    private fun into() = File(folder.root, "new")

    @Test fun aPictureComesWithTheServersOwnHeaders() {
        own.enqueue(picture())
        assertTrue(tvPictureFetch(address, into()))
        assertEquals("a picture", into().readText())
        assertEquals("made-up-gate", own.takeRequest().getHeader("X-Gate"))
    }

    @Test fun aSignInPageIsNoPicture() {
        own.enqueue(MockResponse().setHeader("Content-Type", "text/html; charset=utf-8").setBody("<html>sign in</html>"))
        assertFalse(tvPictureFetch(address, into()))
        assertFalse(into().exists())
    }

    @Test fun aMissingPictureIsNone() {
        own.enqueue(MockResponse().setResponseCode(404).setHeader("Content-Type", "image/png").setBody("gone"))
        assertFalse(tvPictureFetch(address, into()))
        assertFalse(into().exists())
    }

    @Test fun anotherServerLearnsNothing() {
        own.enqueue(MockResponse().setResponseCode(302).setHeader("Location", foreign.url("/there?tag=aa&ApiKey=made-up-token")))
        foreign.enqueue(picture())
        assertTrue(tvPictureFetch(address, into()))
        assertEquals("a picture", into().readText())
        val asked = foreign.takeRequest()
        assertEquals("/there?tag=aa", asked.path)
        assertFalse("the sign-in went along", "made-up" in asked.requestLine + asked.headers)
    }
}
