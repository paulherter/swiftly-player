package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The main button of a series without the server (F-328): it names and plays the file on this device. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SeriesWithoutServerTest {
    private fun episode(number: Int, watched: Boolean = false, state: String = "fertig", series: String = "s", point: Long? = null) =
        DownloadItem("e$number", "u1", "folge", "Folge $number", "Serie", series, 1, number, 36_000_000_000L, "mkv", null, 1, 1, state, null,
                     watched, 0.0, true, pointTicks = point)

    private fun pick(entries: List<DownloadItem>, known: String?, away: Boolean = true, answered: Boolean = false) =
        episodeOnDevice(entries, "s", known, away, answered)?.first?.id

    @Test fun anEpisodeWithoutItsFileGivesWayToTheDownloadedOne() {
        val held = listOf(episode(4), episode(2, watched = true), episode(3), episode(1, state = "laedt"), episode(1, series = "other"))
        assertEquals("e3", pick(held, known = "e7"))
        assertEquals("e3", pick(held, known = null))
        assertEquals("a watched file is not the next one", "e3", pick(held, known = "e2"))
    }

    @Test fun theKnownEpisodeStaysWhenItsFileIsHere() = assertEquals("e4", pick(listOf(episode(3), episode(4)), known = "e4"))

    @Test fun theServersEpisodeStaysWhileItAnswers() {
        assertNull(pick(listOf(episode(3)), known = "e7", away = false, answered = true))
        assertNull("still loading", pick(listOf(episode(3)), known = null, away = false))
        assertEquals("the server names none", "e3", pick(listOf(episode(3)), known = null, away = false, answered = true))
        assertNull("nothing on the device", pick(emptyList(), known = "e7"))
    }

    @Test fun theButtonNamesTheEpisodeAndStartsWhereTheDeviceStood() {
        val (item, words) = episodeOnDevice(listOf(episode(3, point = 12_000_000_000L)), "s", "e7", away = true, answered = false)!!
        assertTrue(words, words.contains("3"))
        assertTrue(item.resumeFrom!! > 0)
    }
}
