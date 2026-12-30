package de.paulherter.swiftly.tv

import android.view.KeyEvent
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** The play key of the remote reaches the player also while nothing holds the focus. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class TvPlayKeysTest {
    private val taken = mutableListOf<Int>()
    private fun key(code: Int, action: Int = KeyEvent.ACTION_DOWN) = KeyEvent(action, code)

    @After fun down() { TvPlayKeys.taker = null }

    @Test fun onlyPlayAndPauseGoToThePlayer() {
        TvPlayKeys.taker = { taken += it.keyCode; true }
        assertTrue(TvPlayKeys.take(key(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)))
        assertTrue(TvPlayKeys.take(key(KeyEvent.KEYCODE_MEDIA_PLAY)))
        assertTrue(TvPlayKeys.take(key(KeyEvent.KEYCODE_MEDIA_PAUSE)))
        assertFalse(TvPlayKeys.take(key(KeyEvent.KEYCODE_DPAD_CENTER)))
        assertFalse(TvPlayKeys.take(key(KeyEvent.KEYCODE_BACK)))
        assertEquals(listOf(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE, KeyEvent.KEYCODE_MEDIA_PLAY, KeyEvent.KEYCODE_MEDIA_PAUSE), taken)
    }

    @Test fun withoutAPlayerTheKeyGoesItsNormalWay() = assertFalse(TvPlayKeys.take(key(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)))

    /** The activity itself needs the whole app, so its own line is read: the player is asked before the focus is. */
    @Test fun theActivityAsksThePlayerBeforeTheFocus() {
        val file = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/PlayerActivity.kt") }.first { it.isFile }
        val line = file.readLines().first { "TvPlayKeys.take(event)" in it }
        assertTrue(line.indexOf("TvPlayKeys.take(event)") < line.indexOf("super.dispatchKeyEvent(event)"))
    }
}
