package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.RuleTileTarget
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Home without the server: a tap in the "Geladen" row plays the file on the device (iOS `HomeView.playDownloaded`), it opens no page. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DownloadedRowTapTest {
    private fun entry(id: String, state: String = "fertig", point: Long? = null) = DownloadItem(id, "u1", "film", id, null, null, null, null,
        36_000_000_000L, "mkv", null, 1, 1, state, null, false, 0.0, true, pointTicks = point)

    @Test fun onlyTheRowOnTheDeviceAndContinueWatchingPlay() {
        for (type in listOf("Movie", "Episode")) assertEquals(RuleTileTarget.PLAY, KernRules.tileTarget("Geladen", type, DOWNLOADED_ROW))
        assertEquals(RuleTileTarget.PLAY, KernRules.tileTarget("Weiterschauen", "Movie", "x"))
        assertEquals(RuleTileTarget.OPEN_TITLE, KernRules.tileTarget("Neue Filme", "Movie", "x"))
        assertEquals(RuleTileTarget.OPEN_SERIES, KernRules.tileTarget("Nächste Folge", "Episode", "x"))
    }

    @Test fun theFilePlaysAtItsRememberedPosition() {
        val begun = entry("b", point = 12_000_000_000L)
        val list = listOf(entry("a"), begun, entry("c", state = "laedt"))
        assertNull(downloadedPlay(list, "a")!!.since)
        assertEquals("b", downloadedPlay(list, "b")!!.id)
        assertEquals(begun.resumeFrom, downloadedPlay(list, "b")!!.since)
        assertTrue(begun.resumeFrom!! > 0)
        assertNull("not loaded yet", downloadedPlay(list, "c"))
        assertNull(downloadedPlay(list, "z"))
    }
}
