package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The greeting after the sign-in stands in the middle of the screen, on the phone and on the tablet. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ScreenCentredBlockTest {
    @get:Rule val rule = createComposeRule()

    private fun middleIsTheScreens(width: Int, height: Int) {
        rule.setContent {
            Box(Modifier.size(width.dp, height.dp).testTag("screen")) { ScreenCentredBlock { Box(Modifier.size(128.dp, 200.dp).testTag("block")) } }
        }
        val screen = rule.onNodeWithTag("screen").getUnclippedBoundsInRoot()
        val block = rule.onNodeWithTag("block").getUnclippedBoundsInRoot()
        assertEquals((screen.top + screen.bottom).value / 2, (block.top + block.bottom).value / 2, 1f)
        assertEquals((screen.left + screen.right).value / 2, (block.left + block.right).value / 2, 1f)
    }

    @Test @Config(qualifiers = "w411dp-h891dp") fun onThePhone() = middleIsTheScreens(411, 891)
    @Test @Config(qualifiers = "w1280dp-h800dp") fun onTheTablet() = middleIsTheScreens(1280, 800)
}
