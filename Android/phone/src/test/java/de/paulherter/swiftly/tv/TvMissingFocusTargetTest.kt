package de.paulherter.swiftly.tv

import android.app.Application
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicText
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The crash of 1.1.1.1 on televisions, "FocusRequester is not initialized": a key sends the focus into a row or out of it, and the
 * tile that row names is not there (still loading, scrolled away, page changing). The key then takes the ordinary way, the app stays.
 */
@OptIn(ExperimentalComposeUiApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvMissingFocusTargetTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var keys: FocusManager
    private val start = FocusRequester()

    @Before fun remote() = InstrumentationRegistry.getInstrumentation().setInTouchMode(false)

    private fun press(way: FocusDirection) {
        rule.runOnIdle { start.requestFocus() }
        rule.onNodeWithText("Start").assertIsFocused()
        rule.runOnIdle { keys.moveFocus(way) }
    }

    @Test fun aRowWhoseEntryIsNotThereTakesTheFocusAnyway() {
        val gone = FocusRequester()
        rule.setContent {
            keys = LocalFocusManager.current
            Row {
                BasicText("Start", Modifier.size(100.dp).focusRequester(start).focusable())
                Column(Modifier.focusProperties { enter = { gone } }.focusGroup()) { BasicText("Kachel", Modifier.size(100.dp).focusable()) }
            }
        }
        press(FocusDirection.Right)
        rule.onNodeWithText("Kachel").assertIsFocused()
    }

    @Test fun anEmptyRowWhoseEntryIsNotThereLeavesTheFocusWhereItIs() {
        val gone = FocusRequester()
        rule.setContent {
            keys = LocalFocusManager.current
            Row {
                BasicText("Start", Modifier.size(100.dp).focusRequester(start).focusable())
                Column(Modifier.size(100.dp).focusProperties { enter = { gone } }.focusGroup()) {}
            }
        }
        press(FocusDirection.Right)
        rule.onNodeWithText("Start").assertIsFocused()
    }

    @Test fun aRowWhoseExitIsNotThereLetsTheFocusOut() {
        val gone = FocusRequester()
        rule.setContent {
            keys = LocalFocusManager.current
            Row {
                Column(Modifier.focusProperties { exit = { gone } }.focusGroup()) { BasicText("Start", Modifier.size(100.dp).focusRequester(start).focusable()) }
                BasicText("Kachel", Modifier.size(100.dp).focusable())
            }
        }
        press(FocusDirection.Right)
        rule.onNodeWithText("Kachel").assertIsFocused()
    }

    /** A single named way (`up = …`) has no substitute: the key does nothing, and the app stays. */
    @Test fun aNamedWayToNothingKeepsTheFocus() {
        val gone = FocusRequester()
        rule.setContent {
            keys = LocalFocusManager.current
            Row {
                BasicText("Start", Modifier.size(100.dp).focusRequester(start).focusProperties { right = gone }.focusable())
                BasicText("Kachel", Modifier.size(100.dp).focusable())
            }
        }
        press(FocusDirection.Right)
        rule.onNodeWithText("Start").assertIsFocused()
    }

    /** The app itself asks for a target that is not there (no longer, or not yet): nothing happens, and the app stays. */
    @Test fun askingForNothingKeepsTheFocus() {
        val gone = FocusRequester()
        rule.setContent {
            keys = LocalFocusManager.current
            BasicText("Start", Modifier.size(100.dp).focusRequester(start).focusable())
        }
        rule.runOnIdle { start.requestFocus() }
        rule.runOnIdle { gone.requestFocus() }
        rule.onNodeWithText("Start").assertIsFocused()
    }
}
