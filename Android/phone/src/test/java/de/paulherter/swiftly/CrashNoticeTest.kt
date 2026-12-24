package de.paulherter.swiftly

import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import de.paulherter.swiftly.design.parts.LocalSwiftlyBackHandler
import de.paulherter.swiftly.rustcore.crashReportFileName
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** The question after a crash is a sheet: a row answers it, closing it any other way keeps the report for the next start. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w411dp-h891dp")
class CrashNoticeTest {
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()
    private val report get() = File(rule.activity.filesDir, crashReportFileName())
    private val title = "Swiftly ist beim letzten Mal abgestürzt"

    @Before fun aCrashIsPending() {
        report.writeText("Swiftly 1.0 (Build 1)\nAndroid 14\njava.lang.IllegalStateException: test")
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyBackHandler provides { enabled, onBack -> BackHandler(enabled, onBack) }) { CrashNotice() }
        }
        rule.waitUntil(5_000) { rule.onAllNodesWithTextCount(title) == 1 }
        rule.waitForIdle()
        rule.onNodeWithText(title).assertIsDisplayed()
    }

    @Test fun notSharingAnswersIt() {
        rule.onNodeWithText("Nicht teilen").performClick()
        rule.waitForIdle()
        assertFalse(report.exists())
        rule.onNodeWithText(title).assertDoesNotExist()
    }

    @Test fun backKeepsTheReport() {
        rule.runOnUiThread { rule.activity.onBackPressedDispatcher.onBackPressed() }
        rule.waitForIdle()
        rule.onNodeWithText(title).assertDoesNotExist()
        assertTrue(report.exists())
    }

    private fun androidx.compose.ui.test.junit4.ComposeTestRule.onAllNodesWithTextCount(text: String) =
        onAllNodes(androidx.compose.ui.test.hasText(text)).fetchSemanticsNodes().size
}
