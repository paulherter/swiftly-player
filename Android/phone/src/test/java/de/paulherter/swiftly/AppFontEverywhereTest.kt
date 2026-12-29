package de.paulherter.swiftly

import androidx.compose.material3.LocalTextStyle
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.font.FontFamily
import de.paulherter.swiftly.shared.AppFont
import de.paulherter.swiftly.shared.ProvideSwiftlyDesignEnvironment
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The names under "Wer schaut?" on the TV and the lines of the looks page were in the system's font: they name only size and weight. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class AppFontEverywhereTest {
    @get:Rule val rule = createComposeRule()

    @Test fun aTextWithoutAStyleIsInTheAppsFont() {
        var family: FontFamily? = null
        rule.setContent { ProvideSwiftlyDesignEnvironment { family = LocalTextStyle.current.fontFamily } }
        rule.waitForIdle()
        assertEquals(AppFont, family)
    }
}
