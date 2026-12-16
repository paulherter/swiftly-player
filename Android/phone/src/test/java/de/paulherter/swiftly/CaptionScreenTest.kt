package de.paulherter.swiftly

import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.text.CuesWithTiming
import org.junit.Assert.assertEquals
import org.junit.Test

/** GitHub #77: after several seeks the caption on screen must be the one of the position, never a left-over. */
@UnstableApi
class CaptionScreenTest {
    private fun s(x: Double) = (x * 1_000_000).toLong()
    private fun cue(text: String, a: Double, b: Double) =
        CuesWithTiming(listOf(Cue.Builder().setText(text).build()), s(a), s(b - a))
    private fun cues(vararg t: String) = t.map { Cue.Builder().setText(it).build() }

    private val table = SubtitleCueTable().also {
        it.publish("t", listOf(cue("A", 10.0, 20.0), cue("B", 30.0, 40.0), cue("C", 50.0, 60.0)))
    }
    private var drawn: List<Cue> = emptyList()
    private val screen = CaptionScreen(table) { drawn = it }
    private fun text() = drawn.joinToString("|") { it.text.toString() }

    @Test fun aSeekIntoAGapTakesOurOwnCueDown() {
        screen.seeked(); screen.settle("t", s(15.0))          // paused jump into A: ours
        assertEquals("A", text())
        screen.seeked(); screen.settle("t", s(25.0))          // next jump into the gap: nothing may stay
        assertEquals("", text())
    }

    @Test fun aSeekIntoACueDrawsItAtOnceAndMediaThreeEmptyDoesNotTakeItDown() {
        screen.seekedTo("t", s(15.0))
        assertEquals("A", text())
        screen.media3(emptyList(), playing = false)           // the renderer's clear right after the seek
        assertEquals("A", text())
        screen.seekedTo("t", s(25.0))                         // a seek into the gap clears it
        assertEquals("", text())
    }

    @Test fun severalSeeksAlwaysShowTheCueOfThePosition() {
        for ((pos, want) in listOf(15.0 to "A", 35.0 to "B", 25.0 to "", 55.0 to "C", 12.0 to "A", 45.0 to "")) {
            screen.seeked()
            screen.media3(emptyList(), playing = false)       // Media3's "nothing" for the new position
            screen.settle("t", s(pos))
            assertEquals("at $pos", want, text())
        }
    }

    @Test fun mediaThreeEmptyArrivingBeforeTheSeekCallbackDoesNotLeaveTheOldCue() {
        screen.settle("t", s(15.0)); assertEquals("A", text())
        screen.media3(emptyList(), playing = false)           // swallowed: still ours
        assertEquals("A", text())
        screen.seeked()                                       // the seek callback comes second: must wipe it
        assertEquals("", text())
    }

    @Test fun ourCueGoesWhenItsTimeIsOverWhilePlaying() {
        screen.settle("t", s(15.0))
        screen.expire("t", s(19.0)); assertEquals("A", text())
        screen.expire("t", s(21.0)); assertEquals("", text())
    }

    @Test fun aRealCueFromMediaThreeReplacesOurs() {
        screen.settle("t", s(15.0))
        screen.media3(cues("B"), playing = true)
        assertEquals("B", text())
        screen.expire("t", s(99.0)); assertEquals("B", text())   // no longer ours: never expired by us
    }
}
