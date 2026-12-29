package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** "Gesehen" or the watchlist pressed while an older load is still on its way: its answer carries the old mark and must not put the button back. */
class PressedMarksTest {
    private val presses = PressedMarks()
    private fun title(watched: Boolean, remembered: Boolean = false) =
        titleRead("""{"id":"m1","name":"Sommerregen","typ":"Movie","gesehen":$watched,"gemerkt":$remembered}""")

    @Test fun anOlderLoadDoesNotUndoAPress() {
        val load = presses.loadBegins()
        val press = presses.pressed(PageMark.Watched, true)
        assertTrue("while the server is asked", presses.over(title(watched = false), load).watched)
        presses.saved(press)
        assertTrue("and once it has taken it", presses.over(title(watched = false), load).watched)
    }

    @Test fun aLoadThatBeganBeforeTheServerTookThePressIsOldToo() {
        val press = presses.pressed(PageMark.Watchlist, true)
        val load = presses.loadBegins()
        presses.saved(press)
        assertTrue(presses.over(title(watched = false, remembered = false), load).remembered)
    }

    @Test fun aLoadAfterThePressIsBelieved() {
        presses.saved(presses.pressed(PageMark.Watched, true))
        assertFalse("switched back on another device", presses.over(title(watched = false), presses.loadBegins()).watched)
    }

    @Test fun afterARefusalTheServersWordCounts() {
        val load = presses.loadBegins()
        presses.refused(presses.pressed(PageMark.Watched, true))
        assertFalse(presses.over(title(watched = false), load).watched)
    }

    @Test fun theLastOfTwoPressesCounts() {
        val load = presses.loadBegins()
        val first = presses.pressed(PageMark.Watched, true)
        presses.pressed(PageMark.Watched, false)
        presses.refused(first)
        assertFalse("the refused first press does not take the second along", presses.over(title(watched = true), load).watched)
    }

    /** Both of two quick presses refused: the mark is what it was before the first, whichever answer comes first. */
    @Test fun twoRefusedPressesLeaveTheMarkAsItWas() {
        for (before in listOf(false, true)) for (firstAnswersFirst in listOf(true, false)) {
            val presses = PressedMarks()
            val first = presses.pressed(PageMark.Watched, !before)
            val second = presses.pressed(PageMark.Watched, before)
            val shown = (if (firstAnswersFirst) listOf(first, second) else listOf(second, first)).map { presses.refused(it) }
            assertEquals("before $before, first first $firstAnswersFirst", listOf(before, before), shown)
        }
    }

    @Test fun aRefusedSecondPressGoesBackToTheFirstThatWasTaken() {
        val first = presses.pressed(PageMark.Watched, true)
        val second = presses.pressed(PageMark.Watched, false)
        assertFalse("the newer press stays in front", presses.saved(first))
        assertTrue(presses.refused(second))
        assertFalse("switched off, refused, still on, then off for good", presses.saved(presses.pressed(PageMark.Watched, false)))
    }

    @Test fun aPressTouchesOnlyItsOwnMark() {
        val load = presses.loadBegins()
        presses.pressed(PageMark.Watched, true)
        presses.pressed(PageMark.Watched, true, episode = "e1")
        val read = presses.over(title(watched = false, remembered = true), load)
        assertEquals(true to true, read.watched to read.remembered)
        val episodes = listOf(Episode("e1", "One", null, null, 0.4, false), Episode("e2", "Two", null, null, 0.4, false))
        assertEquals(listOf(true to null, false to 0.4), presses.over(episodes, load).map { it.watched to it.progress })
    }

    /** Every load of the four title pages passes the presses before it lands. */
    @Test fun everyTitlePageAsksForThePressesFirst() {
        val dir = File("src/main/java/de/paulherter/swiftly")
        for ((file, loads) in mapOf("TitlePage.kt" to 2, "tv/TvTitle.kt" to 2, "SeriesPage.kt" to 3, "tv/TvSeries.kt" to 1))
            assertEquals(file, loads, Regex("""presses\.over\(""").findAll(File(dir, file).readText()).count())
    }
}
