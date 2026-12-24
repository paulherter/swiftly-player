package de.paulherter.swiftly.tv

import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 23.12., TV: Live TV opened with a cold guide, the programmes came a moment later and the focus stood on "Start" instead of the guide. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class FocusFromLoadingTest {
    @get:Rule val rule = createComposeRule()

    private var loading by mutableStateOf(true)
    private var held by mutableStateOf(false)
    private val tab = FocusRequester()
    private val guide = FocusRequester()

    /** The tab row over the page, whose loading rows and guide share one focus target, as in `TvLivePage`. */
    private fun page() = rule.setContent {
        Column {
            Box(Modifier.size(40.dp).testTag("tab").focusRequester(tab).focusable())
            FocusFromLoading(loading, { held }) { guide.requestFocus() }
            if (loading) Box(Modifier.size(80.dp).testTag("rows").focusRequester(guide).onFocusChanged { held = it.isFocused }.focusable())
            else Box(Modifier.size(80.dp).testTag("guide").focusRequester(guide).focusable())
        }
    }

    @Test fun theGuideTakesTheFocusOfTheLoadingRows() {
        page()
        rule.runOnIdle { guide.requestFocus() }
        rule.onNodeWithTag("rows").assertIsFocused()
        rule.runOnIdle { loading = false }
        rule.onNodeWithTag("guide").assertIsFocused()
    }

    @Test fun aFocusInTheTabRowStaysThere() {
        page()
        rule.runOnIdle { tab.requestFocus() }
        rule.runOnIdle { loading = false }
        rule.onNodeWithTag("tab").assertIsFocused()
    }
}
