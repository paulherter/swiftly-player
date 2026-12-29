package de.paulherter.swiftly.tv

import android.app.Application
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The two columns of the profile: where a closed page of its own gives the focus back. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvProfileFocusBackTest {
    @get:Rule val rule = createComposeRule()

    @After fun end() { FocusRemember.lastOne = null }

    /** The column sends every way in to its chosen row; "Wähl deinen Look" gives the focus back to the row that opened it. */
    @OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
    @Test fun aClosedPageGivesTheFocusBackToItsRowPastTheColumnsOwnEntry() {
        InstrumentationRegistry.getInstrumentation().setInTouchMode(false)
        val chosen = FocusRequester(); val opener = FocusRequester(); val page = FocusRequester()
        rule.setContent {
            Column {
                Column(Modifier.focusProperties { enter = tvColumnEntry { chosen } }.focusGroup()) {
                    BasicText("Konto", Modifier.focusRequester(chosen).focusable())
                    BasicText("Look", Modifier.focusRequester(remember { opener }).focusable())
                }
                BasicText("Seite", Modifier.focusRequester(page).focusable())
            }
        }
        rule.runOnIdle { page.requestFocus() }
        rule.runOnIdle { opener.requestFocus() }
        rule.onNodeWithText("Konto").assertIsFocused()
        rule.runOnIdle { page.requestFocus(); FocusRemember.lastOne = opener }
        rule.runOnIdle { FocusRemember.backGive() }
        rule.onNodeWithText("Look").assertIsFocused()
        assertFalse(FocusRemember.givingBack)
    }
}
