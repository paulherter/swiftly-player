package de.paulherter.swiftly

import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyVisibility
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** With "Animationen entfernen" the system's duration scale is 0: what leaves still fades for a moment instead of being cut. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ReducedFadeTest {
    private object NoDuration : MotionDurationScale { override val scaleFactor = 0f }
    @get:Rule val rule = createComposeRule(effectContext = NoDuration)

    @Test fun whatLeavesIsStillThereForAMoment() {
        var shown by mutableStateOf(true)
        rule.setContent {
            CompositionLocalProvider(LocalReduceMotion provides true) {
                SwiftlyVisibility(shown, enter = EnterTransition.None, exit = ExitTransition.None) { Text("row") }
            }
        }
        rule.mainClock.autoAdvance = false
        shown = false
        rule.mainClock.advanceTimeBy(60)
        rule.onNodeWithText("row").assertExists()
        rule.mainClock.advanceTimeBy(400)
        rule.onNodeWithText("row").assertDoesNotExist()
    }

    @Test fun aNewValueFadesOverTheOldOne() {
        var value by mutableStateOf("old")
        rule.setContent { CompositionLocalProvider(LocalReduceMotion provides true) { SwiftlyCrossfade(value) { Text(it) } } }
        rule.mainClock.autoAdvance = false
        value = "new"
        // The fade starts from an effect; what it writes reaches the page with the next frame, which the still clock does not bring by itself.
        rule.mainClock.advanceTimeByFrame()
        rule.waitForIdle()
        rule.mainClock.advanceTimeBy(60)
        rule.onNodeWithText("old").assertExists()
        rule.onNodeWithText("new").assertExists()
        rule.mainClock.advanceTimeBy(400)
        rule.waitForIdle()
        rule.mainClock.advanceTimeByFrame()
        rule.onNodeWithText("old").assertDoesNotExist()
    }
}
