package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** u9a-6: the keep-screen-on flag follows the core's "playing" state only and never outlives a failed start. */
class ScreenKeepTest {
    private class Window { var flag = true; fun set(on: Boolean) { flag = on } }

    @Test fun flagIsClearedWhenTheStartFailsBeforeAnythingPlayed() {
        val w = Window()
        val keep = ScreenKeep(w::set)
        keep.failed()
        assertEquals("flag after a failed start", false, w.flag)
    }

    @Test fun flagIsSetOnlyWhilePlaying() {
        val w = Window()
        val keep = ScreenKeep(w::set)
        keep.playing(true); assertEquals(true, w.flag)
        keep.playing(false); assertEquals(false, w.flag)
        keep.playing(true); assertEquals(true, w.flag)
        keep.failed(); assertEquals(false, w.flag)
    }
}
