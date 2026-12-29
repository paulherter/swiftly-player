package de.paulherter.swiftly.tv

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The crash notice lies over "Wer schaut?": the picker below took the focus back from it, up to 200 times. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TvPickerUnderNoticeTest {
    @get:Rule val rule = createComposeRule()

    @Test fun thePickerAsksOnlyOnceTheNoticeIsGone() {
        var covered by mutableStateOf(true)
        var inside by mutableStateOf(false)
        var asked = 0
        rule.mainClock.autoAdvance = false
        rule.setContent { AskUntilInside({ inside }, covered) { asked++; if (asked == 3) inside = true } }
        rule.mainClock.advanceTimeBy(5_000)
        assertEquals("nothing is asked for under the notice", 0, asked)
        covered = false
        rule.waitForIdle()
        rule.mainClock.advanceTimeBy(5_000)
        assertEquals("then until it is inside", 3, asked)
        inside = false
        rule.waitForIdle()
        rule.mainClock.advanceTimeBy(1_000)
        assertTrue("and again when it leaves", asked > 3)
    }
}
