package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LiveCellKind
import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveGuideCell
import de.paulherter.swiftly.rustcore.LiveProgramCard
import de.paulherter.swiftly.tv.cellMeta
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A guide cell takes the time left only from a row that shows the same programme (the cases of Apple's `LiveGuideCellTimeTests`). */
class LiveGuideCellTimeTest {
    private val minute = 60_000L

    /** Times in minutes. */
    private fun cell(start: Long, end: Long, airing: Boolean = true, own: String? = null) = LiveGuideCell(
        start = start * minute, end = end * minute, startMin = 0u, endMin = (end - start).toUInt(), kind = LiveCellKind.Program("p"),
        title = "Feature 13", clippedStart = false, clippedEnd = false, airing = airing, label = "", startText = "13:30", remainingText = own)

    private fun row(start: Long, end: Long, left: String) = LiveChannelRow(
        channel = LiveChannelCard(id = "c", number = "160", name = "Sender", logo = null, initials = "S", hue = 0u, favourite = false),
        now = LiveProgramCard(title = "Feature", start = start * minute, end = end * minute, episodeTitle = null, episodeLabel = null,
            flags = emptyList(), rating = null),
        next = null, progress = null, label = "", remainingText = left, afterText = null)

    @Test fun theSameProgrammeShowsItsTimeLeft() {
        assertEquals("Noch 12 Min.", cell(30, 60).remainingTextOf(row(30, 60, "Noch 12 Min.")))
    }

    /** F-250: no now/next was loaded for the channel, and the running programme showed its start time. */
    @Test fun aRunningProgrammeWithoutALoadedRowShowsTheTimeLeftOfTheGuide() {
        assertEquals("Noch 12 Min.", cell(30, 60, own = "Noch 12 Min.").remainingTextOf(null))
        assertEquals("Noch 1 Min.", cell(30, 60, own = "Noch 1 Min.").remainingTextOf(row(60, 90, "Noch 30 Min.")))
        assertEquals(null, cell(30, 60, airing = false, own = "Noch 12 Min.").remainingTextOf(null))
    }

    @Test fun anEndedProgrammeNeverShowsTheTimeLeftOfTheNextOne() {
        // The rows are ahead: they already speak about the next programme.
        assertNull(cell(30, 60).remainingTextOf(row(60, 90, "Noch 30 Min.")))
    }

    @Test fun aNewProgrammeNeverShowsTheTimeLeftOfTheOldOne() {
        // The guide is ahead.
        assertNull(cell(60, 90).remainingTextOf(row(30, 60, "Noch 1 Min.")))
    }

    @Test fun aCellCutAtTheWindowOrTakingInAShortHoleStillMatches() {
        assertEquals("Noch 12 Min.", cell(45, 60).remainingTextOf(row(0, 60, "Noch 12 Min.")))
        assertEquals("Noch 12 Min.", cell(30, 61).remainingTextOf(row(30, 60, "Noch 12 Min.")))
        assertNull(cell(30, 61).remainingTextOf(row(60, 90, "Noch 30 Min.")))
    }

    @Test fun aLaterProgrammeAndAMissingRowHaveNoTimeLeft() {
        assertNull(cell(30, 60, airing = false).remainingTextOf(row(30, 60, "Noch 12 Min.")))
        assertNull(cell(30, 60).remainingTextOf(null))
    }

    @Test fun theTvCellFallsBackToItsStartTime() {
        assertEquals("Noch 12 Min.", cellMeta(cell(30, 60), row(30, 60, "Noch 12 Min.")))
        assertEquals("13:30", cellMeta(cell(30, 60), row(60, 90, "Noch 30 Min.")))
        assertEquals("13:30", cellMeta(cell(30, 60), null))
    }

    /** Phone and TV ask the cell; neither takes the row's text on its own. */
    @Test fun theGuidesAskTheCell() {
        val dir = java.io.File("src/main/java/de/paulherter/swiftly")
        val phone = java.io.File(dir, "LiveTvPage.kt").readText()
        val tv = java.io.File(dir, "tv/TvLive.kt").readText()
        assertTrue(phone.contains("cell.remainingTextOf(ch)"))
        assertFalse(phone.contains("remaining = ch?.remainingText"))
        assertTrue(tv.contains("cell.remainingTextOf(channel)"))
        assertFalse(tv.contains("channel?.remainingText"))
    }
}
