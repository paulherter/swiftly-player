package de.paulherter.swiftly.tv

import de.paulherter.swiftly.Watcher
import de.paulherter.swiftly.detail
import de.paulherter.swiftly.line
import de.paulherter.swiftly.spoken
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the TV pages compute themselves, each rule as the Apple TV has it. */
class TvPageRulesTest {
    private fun row(vararg offsets: Int) = offsets.mapIndexed { i, x -> TvRowTile(i, x, 100) }

    @Test fun aHitUnderAPosterSaysKindAndYearOnly() {
        assertEquals("Film · 2024", posterHitLine("Film · 2024 · 1 Std. 52 Min."))
        assertEquals("Serie · 2024", posterHitLine("Serie · 2024 · 2 Staffeln"))
        assertEquals("Serie", posterHitLine("Serie · 2 Staffeln"))
        assertEquals(null, posterHitLine(null))
    }

    @Test fun upAndDownLandOnTheFirstWholeTile() {
        assertEquals(0, tvFrontTile(row(0, 120, 240), 1000))
        // Scrolled: the first tile hangs out on the left.
        assertEquals(1, tvFrontTile(row(-60, 60, 180), 1000))
        // Caught between two tiles, none stands whole: the first one shown.
        assertEquals(0, tvFrontTile(row(-60, 60), 100))
        assertEquals(null, tvFrontTile(emptyList(), 100))
    }

    @Test fun aLongParagraphIsSplitAtSentenceEnds() {
        assertEquals(listOf("One.", "Two."), descriptionParts("One.\n\nTwo."))
        val sentence = "This is one sentence of the story. "
        val parts = descriptionParts(sentence.repeat(10).trim(), limit = 100)
        assertTrue(parts.size > 1)
        assertTrue(parts.all { it.length <= 100 && it.endsWith(".") })
        assertEquals(sentence.repeat(10).trim(), parts.joinToString(" "))
        // One sentence longer than the limit stays whole.
        assertEquals(1, descriptionParts("a".repeat(300), limit = 100).size)
    }

    @Test fun theGridRidesWholeRows() {
        assertEquals(0f, tvGridRide(target = 3, seen = 0, seenTop = 0, pitch = 200, columns = 7))
        assertEquals(2000f, tvGridRide(target = 70, seen = 0, seenTop = 0, pitch = 200, columns = 7))
        assertEquals(-430f, tvGridRide(target = 0, seen = 14, seenTop = -30, pitch = 200, columns = 7))
    }

    @Test fun aLongNameShrinksToSixtyPercentAtMost() {
        assertEquals(1f, tvFitting(100f, 200f))
        assertEquals(0.8f, tvFitting(250f, 200f), 0.001f)
        assertEquals(0.6f, tvFitting(1000f, 200f), 0.001f)
        assertEquals(1f, tvFitting(0f, 200f))
    }

    @Test fun aWatcherSaysOnlyWhatCounts() {
        fun w(plays: Int, ring: Float, progress: String? = null) = Watcher("1", "demo", null, plays, null, ring, progressText = progress)
        val times: (Int) -> String = { "$it x" }
        assertEquals("demo · 2 x · 55 % · yesterday", w(2, 0.55f, "55 %").line("yesterday", times))
        assertEquals("demo · 3 von 10 Folgen", w(1, 0.3f, "3 von 10 Folgen").line(null, times))
        assertEquals("demo", w(1, 1f).line(null, times))
        assertEquals("demo", w(0, 0f).line(null, times))
    }

    /** The phone's caption (iOS `Watcher.caption`, WatchersText.swift:16): a single play says nothing. */
    @Test fun aWatchersCaptionSaysOnlyWhatCounts() {
        fun w(plays: Int, ring: Float, progress: String? = null) = Watcher("1", "demo", null, plays, null, ring, progressText = progress)
        assertEquals("2 × · 55 % · yesterday", w(2, 0.55f, "55 %").detail("yesterday"))
        assertEquals("yesterday", w(1, 1f).detail("yesterday"))
        assertEquals("", w(1, 0f).detail(null))
        assertEquals("demo", w(1, 1f).spoken())
    }

    @Test fun onlyATitleFromStartIsHandedOver() {
        assertEquals(TvPageMove.Handover, tvPageMove(0, 1, onStart = true, title = true, handedOver = false))
        assertEquals(TvPageMove.Whole, tvPageMove(0, 1, onStart = false, title = true, handedOver = false))
        assertEquals(TvPageMove.Whole, tvPageMove(1, 2, onStart = true, title = true, handedOver = true))
        assertEquals(TvPageMove.Cut, tvPageMove(0, 1, onStart = true, title = false, handedOver = false))
    }

    @Test fun backNeverFadesAPageIn() {
        assertEquals(TvPageMove.Return, tvPageMove(1, 0, onStart = true, title = false, handedOver = true))
        assertEquals(TvPageMove.Cut, tvPageMove(1, 0, onStart = false, title = false, handedOver = false))
        assertEquals(TvPageMove.Cut, tvPageMove(2, 1, onStart = true, title = true, handedOver = true))
    }

    @Test fun aRequestForTheTopBarIsAnsweredOnce() {
        val asked = TvFocusAsked()
        assertEquals(false, asked.takes(0))
        assertEquals(true, asked.takes(1))
        // The bar is built anew after a page: the same request again.
        assertEquals(false, asked.takes(1))
        assertEquals(true, asked.takes(2))
    }

    @Test fun liveTvGivesWayOnlyWhenItsTabStaysAway() {
        assertEquals(false, tvLiveGone(tab = true, had = true, on = true, none = false))
        // Right after an account switch the server has not answered yet.
        assertEquals(false, tvLiveGone(tab = false, had = false, on = true, none = false))
        assertEquals(true, tvLiveGone(tab = false, had = true, on = true, none = false))
        assertEquals(true, tvLiveGone(tab = false, had = false, on = false, none = false))
        assertEquals(true, tvLiveGone(tab = false, had = false, on = true, none = true))
        assertEquals(false, tvLiveGone(tab = true, had = true, on = true, none = true))
    }
}
