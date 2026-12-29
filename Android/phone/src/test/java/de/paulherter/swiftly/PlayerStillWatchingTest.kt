package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u1-1b on Android: the core holds the chain after the last automatic episode and says "Schaust du noch?" in its tick.
 * The player shows that line and keeps it (and the controls with Play) up until Play is pressed; before, the line
 * vanished after five seconds and the controls could be hidden.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class PlayerStillWatchingTest {
    @get:Rule val rule = createComposeRule()

    @Test fun theHeldChainsQuestionIsStillThereAfterTheHintTimeout() {
        val hint = mutableStateOf<String?>("Schaust du noch?")
        rule.setContent {
            HintTimer(hint.value, stays = true) { hint.value = null }
            PlayerHintLine(hint.value) { 1f }
        }
        rule.mainClock.advanceTimeBy(20_000)
        rule.onNodeWithText("Schaust du noch?").assertIsDisplayed()
    }

    @Test fun anOrdinaryHintStillGoesAfterFiveSeconds() {
        val hint = mutableStateOf<String?>("Schlafzeit abgelaufen.")
        rule.setContent {
            HintTimer(hint.value, stays = false) { hint.value = null }
            PlayerHintLine(hint.value) { 1f }
        }
        rule.mainClock.advanceTimeBy(6_000)
        rule.waitForIdle()
        rule.onNodeWithText("Schlafzeit abgelaufen.").assertDoesNotExist()
    }

    @Test fun theHeldChainKeepsTheControlsUpEvenAfterTheyWereHidden() {
        assertTrue(controlsUpFor(visible = false, chainHeld = true))
    }

    /** The TV's OK resumed as well and played the ended episode from its start instead of going on to the next one. */
    @Test fun playOnTheQuestionOnlyHandsOverToTheNextEpisode() {
        val done = mutableListOf<String>()
        playAnswered(chainHeld = true, handOver = { done += "next" }, goOn = { done += "resume" })
        assertEquals(listOf("next"), done)
    }

    @Test fun playWithoutTheQuestionResumes() {
        val done = mutableListOf<String>()
        playAnswered(chainHeld = false, handOver = { done += "next" }, goOn = { done += "resume" })
        assertEquals(listOf("resume"), done)
    }
}
