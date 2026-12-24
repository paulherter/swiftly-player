package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuMaxHeight
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuNavigator
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelView
import de.paulherter.swiftly.design.parts.SwiftlyMenuNavigator
import de.paulherter.swiftly.design.parts.SwiftlyMenuRowSpec
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-331: the channel list of the running live player opens at the running channel, and the arrow keys begin there. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class ChannelListStartTest {
    @get:Rule val rule = createComposeRule()
    private val navigator = SwiftlyMenuNavigator()

    private fun list(startsAt: String?) = rule.setContent {
        CompositionLocalProvider(LocalSwiftlyMenuMaxHeight provides 220f, LocalSwiftlyMenuNavigator provides navigator) {
            Box(Modifier.width(300.dp)) {
                SwiftlyMenuLevelView(SwiftlyMenuLevelSpec(id = "channels", startsAt = startsAt,
                    rows = (1..40).map { SwiftlyMenuRowSpec.Check("c$it", "Sender $it", "$it", "c$it" == startsAt) }), {})
            }
        }
    }

    @Test fun theListOpensAtTheRunningChannel() {
        list("c30"); rule.waitForIdle()
        rule.onNodeWithText("Sender 30").assertIsDisplayed()
        rule.onNodeWithText("Sender 1").assertIsNotDisplayed()
        rule.runOnIdle { navigator.press(SwiftlyMenuNavigator.Key.Down) }
        assertEquals("c30", navigator.cursor)
        // The list follows the keys past its edge.
        repeat(8) { rule.runOnIdle { navigator.press(SwiftlyMenuNavigator.Key.Down) }; rule.waitForIdle() }
        assertEquals("c38", navigator.cursor)
        rule.onNodeWithText("Sender 38").assertIsDisplayed()
    }

    @Test fun withoutARunningChannelItOpensAtTheTop() {
        list(null); rule.waitForIdle()
        rule.onNodeWithText("Sender 1").assertIsDisplayed()
        rule.runOnIdle { navigator.press(SwiftlyMenuNavigator.Key.Down) }
        assertEquals("c1", navigator.cursor)
    }
}
