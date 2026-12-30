package de.paulherter.swiftly.tv

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class TvPlayerRulesTest {
    @Test fun aHoldRightAfterTheFirstPictureDoesNotSeek() {
        assertFalse(TvPlayerRules.holdMaySeek(1_000, null))
        assertFalse(TvPlayerRules.holdMaySeek(1_000, 2_000))
        assertFalse(TvPlayerRules.holdMaySeek(3_500, 2_000))
        assertTrue(TvPlayerRules.holdMaySeek(3_501, 2_000))
    }

    @Test fun theBarStandsUpUnderTheFocusToo() {
        assertEquals(3, TvPlayerRules.pieceRaised(seeks = false, focused = true) { 3 })
        assertEquals(3, TvPlayerRules.pieceRaised(seeks = true, focused = false) { 3 })
        assertEquals(-1, TvPlayerRules.pieceRaised(seeks = false, focused = false) { 3 })
    }

    @Test fun theTimesAreTheAppleTvs() {
        assertEquals(8000L, TvPlayerRules.CONTROLS_STAY_MS)
        assertEquals(4000L, TvPlayerRules.HINT_MS)
    }

    /** The player itself needs an engine and a server, so its own lines are read: a media key on "Verbindung unterbrochen" never strands the remote (F-654). */
    @Test fun aMediaKeyOnThePageOfABrokenStreamTriesAgainOrOnlyPauses() {
        val player = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvPlayer.kt") }.first { it.isFile }
        val code = player.readLines().filter { !it.trimStart().startsWith("//") }.joinToString(" ").replace(Regex("\\s+"), " ")
        assertTrue("Play/Pause tries again there, whatever was wanted before",
            code.contains("runSet(if (mediaWork.midFailed) true else if (mediaWork.inGroup) !mediaWork.running else !mediaWork.playsOn, source)"))
        val keys = code.substringAfter("fun runSet(should: Boolean, source: String) { ", "")
        assertTrue("the page answers first, before a group", keys.startsWith("if (mediaWork.midFailed) {"))
        val page = keys.substringBefore("return }")
        assertTrue("Play is the button, Pause only halts",
            page.contains("if (should) { runCatching { remoteHandset.requestFocus() }; mediaWork.midAgain() } else mediaWork.halt()"))
        assertFalse("the button keeps the focus", page.contains("barTake()") || page.contains("showItem()"))
    }

    /** One press each time: the answer follows what the engine was told, not its late report. */
    @Test fun aPressPausesWhateverIsMeantToPlay() {
        assertTrue("plays", TvPlayerRules.playsOn(pictureUp = true, running = true, wantsPlay = true, atEnd = false))
        assertTrue("buffers or lands after a seek, nothing reported yet", TvPlayerRules.playsOn(pictureUp = true, running = false, wantsPlay = true, atEnd = false))
        assertFalse("something else paused it a moment ago", TvPlayerRules.playsOn(pictureUp = true, running = true, wantsPlay = false, atEnd = false))
        assertFalse("the end: play starts it over", TvPlayerRules.playsOn(pictureUp = true, running = false, wantsPlay = true, atEnd = true))
        assertFalse("still opening", TvPlayerRules.playsOn(pictureUp = false, running = false, wantsPlay = true, atEnd = false))
    }
}
