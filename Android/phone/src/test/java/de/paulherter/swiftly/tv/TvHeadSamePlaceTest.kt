package de.paulherter.swiftly.tv

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Title, facts and description stand on the same point on Start and on a title page; on the page they stood 3 px lower and the change wobbled. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvHeadSamePlaceTest {
    @get:Rule val rule = createComposeRule()

    private fun top(text: String) = rule.onNodeWithText(text, useUnmergedTree = true).getUnclippedBoundsInRoot().top.value

    @Test fun theHeadStandsWhereStartHasIt() {
        var start by mutableStateOf(true)
        rule.setContent { Box(Modifier.fillMaxSize()) {
            if (start) HeaderInfo("Nordlicht", null, "2024 · 1 Std.", null, "FSK 12", "Ein Text.")
            else TvDetailHeader("Nordlicht", "2024 · 1 Std.", null, "FSK 12", "Ein Text.", directPlayFlag = false, hint = null) {}
        } }
        val lines = listOf("Nordlicht", "2024 · 1 Std.", "Ein Text.")
        val before = lines.map { top(it) }
        start = false
        rule.waitForIdle()
        // The page brings its own distance to the screen's top; Start gets it from outside.
        val after = lines.map { top(it) - TvTheme.contentTop.value }
        lines.forEachIndexed { i, line -> assertEquals(line, before[i], after[i], 0.01f) }
    }

    @Test fun theFactsStayWhenStarsAndAgeRatingArrive() {
        var sharing by mutableStateOf<String?>(null)
        rule.setContent { HeaderInfo("Nordlicht", null, "2024", null, sharing, "Ein Text.") }
        val before = top("2024")
        sharing = "FSK 12"
        rule.waitForIdle()
        assertEquals(before, top("2024"), 0.01f)
    }

    @Test fun aSecondLineGrowsTheSlotDownwardsOnly() {
        assertEquals("one line: the slot, the text hangs out at the top", 68 to -3, tvTitleSlotOf(71, 68))
        assertEquals("a small type stands at the bottom", 68 to 8, tvTitleSlotOf(60, 68))
        assertEquals("two lines: the first as before", 139 to -3, tvTitleSlotOf(142, 68))
    }

    /** The page needs a server and an engine, so its line is read: a load that was called off is no server that does not answer. */
    @Test fun aCalledOffLoadIsNoServerError() {
        val page = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvStart.kt") }.first { it.isFile }.readText()
        val failure = Regex("""\.onFailure \{([^\n]*)disrupted = true""").findAll(page).toList()
        assertEquals(1, failure.size)
        assertTrue(failure.single().groupValues[1].contains("CancellationException) throw it"))
    }
}
