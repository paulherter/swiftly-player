package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotFocused
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import de.paulherter.swiftly.design.parts.SwiftlySearchField
import de.paulherter.swiftly.design.parts.SwiftlySearchFieldMode
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 23.12., tablet: a tap above or below the prompt did nothing, and the page that takes a typed letter over must have the focus. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w1280dp-h800dp-land-xhdpi")
class SearchFieldTest {
    @get:Rule val rule = createComposeRule()

    private var there by mutableStateOf(true)

    private fun field(mode: SwiftlySearchFieldMode, term: String = "", focused: Boolean = false) = rule.setContent {
        Box(Modifier.fillMaxWidth().testTag("field")) {
            if (there) SwiftlySearchField(term, {}, "Suchen", "Leeren", icon = {}, clearIcon = {}, mode = mode, focused = focused)
        }
    }

    private fun tapsNearTheEdge(mode: SwiftlySearchFieldMode) {
        field(mode)
        rule.onNode(hasSetTextAction()).assertIsNotFocused()
        rule.onNodeWithTag("field").performTouchInput { click(Offset(width / 2f, height - 4f)) }
        rule.onNode(hasSetTextAction()).assertIsFocused()
    }

    @Test fun theGlassFieldTakesATapAtItsEdge() = tapsNearTheEdge(SwiftlySearchFieldMode.Floating)
    @Test fun theFilledFieldTakesATapAtItsEdge() = tapsNearTheEdge(SwiftlySearchFieldMode.Filled)

    @Test fun aFieldThatTakesOverHasTheFocus() {
        there = false
        field(SwiftlySearchFieldMode.Floating, term = "N", focused = true)
        there = true
        rule.onNode(hasSetTextAction()).assertIsFocused()
    }
}
