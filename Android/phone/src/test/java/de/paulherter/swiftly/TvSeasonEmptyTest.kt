package de.paulherter.swiftly

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tv.TvSeasonEmpty
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-105: a season the server lists without episodes was a bare sentence on the TV; the Apple TV offers "Erneut versuchen" there. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvSeasonEmptyTest {
    @get:Rule val rule = createComposeRule()

    private fun standsWithRetry(seasons: Boolean, title: String) {
        var asked = 0
        rule.setContent { TvSeasonEmpty(seasons) { asked++ } }
        rule.onNodeWithText(translated(title)).assertIsDisplayed()
        rule.onNodeWithText(translated("Erneut versuchen")).performClick()
        rule.runOnIdle { assertEquals(1, asked) }
    }

    @Test fun anEmptySeasonCanBeAskedForAgain() = standsWithRetry(true, "Keine Folgen in dieser Staffel")

    @Test fun aSeriesWithoutSeasonsCanBeAskedForAgain() = standsWithRetry(false, "Keine Folgen")
}
