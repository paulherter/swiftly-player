package de.paulherter.swiftly

import android.app.Application
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.junit4.createComposeRule
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A due notice or a link from outside is answered once, although its answer takes a while. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class OnceDueTest {
    @get:Rule val rule = createComposeRule()

    private fun settle(ms: Long = 2_000) { rule.waitForIdle(); rule.mainClock.advanceTimeBy(ms); rule.waitForIdle() }

    @Test fun anAnswerThatWaitsIsShownOnce() {
        val due = mutableStateOf(false)
        var shown = 0
        rule.setContent { OnceDue(due, false) { delay(400); { shown++; Unit } } }
        settle()
        assertEquals("nothing was due", 0, shown)
        rule.runOnIdle { due.value = true }
        settle()
        assertEquals(1, shown)
        assertEquals("answered, so no longer due", false, due.value)
        settle()
        assertEquals(1, shown)
        rule.runOnIdle { due.value = true }
        settle()
        assertEquals("a second request is answered as well", 2, shown)
    }

    @Test fun itWaitsForThePlayerAndStartsAgainAfterIt() {
        val due = mutableStateOf(true)
        val ready = mutableStateOf(false)
        var shown = 0
        rule.setContent { OnceDue(due, false, ready.value) { delay(1_500); { shown++; Unit } } }
        settle()
        assertEquals("the player is open", 0, shown)
        rule.runOnIdle { ready.value = true }
        settle(500)
        rule.runOnIdle { ready.value = false }
        settle()
        assertEquals("a film started during the wait", 0, shown)
        assertEquals(true, due.value)
        rule.runOnIdle { ready.value = true }
        settle()
        assertEquals(1, shown)
    }

    @Test fun aNewerLinkReplacesTheOneStillAsking() {
        val link = mutableStateOf<String?>("first")
        val first = CompletableDeferred<Unit>()
        val opened = mutableListOf<String>()
        // Like the title question: a failure counts as no answer, so the cancelling is swallowed here too.
        rule.setContent {
            OnceDue(link, null) { address ->
                runCatching { if (address == "first") first.await() };
                { opened += address!!; Unit }
            }
        }
        settle()
        rule.runOnIdle { link.value = "second" }
        settle()
        first.complete(Unit)
        settle()
        assertEquals(listOf("second"), opened)
        assertEquals(null, link.value)
    }

    @Test fun aRequestWithoutAnAnswerIsCleared() {
        val link = mutableStateOf<String?>("foreign")
        rule.setContent { OnceDue(link, null) { null } }
        settle()
        assertEquals(null, link.value)
    }

    @Test fun anOldLinkIsNotAnsweredAgain() {
        fun link() = Intent(Intent.ACTION_VIEW, Uri.parse("swiftly://titel/m1"))
        assertEquals("a tile was pressed", Uri.parse("swiftly://titel/m1"), linkAtCreate(false, link()))
        assertEquals("the system restored the activity", null, linkAtCreate(true, link()))
        assertEquals("opened from the recent apps", null, linkAtCreate(false, link().addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)))
        assertEquals(null, linkAtCreate(false, null))
    }

    @Test fun theDiscordNoticeWaitsWhileTheRatingQuestionIsStillDue() {
        assertEquals("", nudgeNow("discord", ratingWaits = true))
        assertEquals("discord", nudgeNow("discord", ratingWaits = false))
        assertEquals("bewertung", nudgeNow("bewertung", ratingWaits = true))
    }
}
