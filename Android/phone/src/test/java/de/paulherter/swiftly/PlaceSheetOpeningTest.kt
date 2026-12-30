package de.paulherter.swiftly

import androidx.compose.material3.Text
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The sheet built its pages twice per opening: the first page took the scanned code's link and was thrown away, "Gerät verbinden" stood empty. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class PlaceSheetOpeningTest {
    @get:Rule val rule = createComposeRule()

    private var opened by mutableStateOf(false)
    private var link: String? = null
    private val seen = mutableListOf<String>()

    private fun show() {
        rule.setContent { Sheet() }
        // The closed sheet settles once at the start; only the openings count here.
        rule.runOnIdle { seen.clear() }
    }

    @androidx.compose.runtime.Composable private fun Sheet() {
        PlaceSheet(opened, close = { opened = false }, onGone = {}) {
            var taken by remember { mutableStateOf("") }
            DisposableEffect(Unit) { seen += "built"; onDispose { seen += "left" } }
            LaunchedEffect(Unit) { link?.let { taken = it; link = null; seen += "took" } }
            Text("code: $taken")
        }
    }

    @Test fun thePageThatTookTheLinkIsTheOneThatStays() {
        show()
        link = "482913"
        rule.runOnIdle { opened = true }
        rule.onNodeWithText("code: 482913").assertIsDisplayed()
        rule.runOnIdle { assertEquals(listOf("built", "took"), seen) }
    }

    @Test fun everyOpeningStillStartsWithNewPages() {
        show()
        rule.runOnIdle { opened = true }
        rule.runOnIdle { opened = false }
        rule.runOnIdle { opened = true }
        rule.runOnIdle { assertEquals(listOf("built", "left", "built"), seen) }
    }
}
