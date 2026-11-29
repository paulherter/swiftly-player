package de.paulherter.swiftly

import android.os.SystemClock
import android.view.MotionEvent
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.performScrollTo
import androidx.core.view.WindowInsetsCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * **The first page of the app on a real edge-to-edge window** (u7-5, a-inset1): its content sits between the status bar and the
 * navigation bar, and real touches (injected like a finger, not semantics clicks) open the form and reach the address field.
 *
 * Run on a fresh install (`pm clear de.paulherter.swiftly` first): the first start asks "What do you run?" / "Was nutzt du?" and the Jellyfin row opens the address form.
 * `./gradlew :phone:connectedDirectDebugAndroidTest --tests '*EdgeToEdgeTapTest'`
 */
@RunWith(AndroidJUnit4::class)
class EdgeToEdgeTapTest {
    @get:Rule val rule = createAndroidComposeRule<MainActivity>()

    private fun bars(): androidx.core.graphics.Insets {
        var insets = androidx.core.graphics.Insets.NONE
        rule.runOnUiThread {
            val root = rule.activity.window.decorView
            insets = WindowInsetsCompat.toWindowInsetsCompat(root.rootWindowInsets, root).getInsets(WindowInsetsCompat.Type.systemBars())
        }
        return insets
    }

    private val rowTitle = androidx.compose.ui.test.hasText("Jellyfin")

    /** A touch injected like a finger, at the centre of `box`, on the real window. */
    private fun touch(box: androidx.compose.ui.geometry.Rect) {
        val ui = InstrumentationRegistry.getInstrumentation()
        val down = SystemClock.uptimeMillis()
        ui.sendPointerSync(MotionEvent.obtain(down, down, MotionEvent.ACTION_DOWN, box.center.x, box.center.y, 0))
        ui.sendPointerSync(MotionEvent.obtain(down, down + 60, MotionEvent.ACTION_UP, box.center.x, box.center.y, 0))
        rule.waitForIdle()
    }

    private fun waitFor(m: androidx.compose.ui.test.SemanticsMatcher) =
        rule.waitUntil(30_000) { rule.onAllNodes(m).fetchSemanticsNodes().isNotEmpty() }

    @Test fun theFirstPageKeepsClearOfTheStatusBar() {
        waitFor(rowTitle)
        val top = rule.onNode(rowTitle).fetchSemanticsNode().boundsInWindow.top
        assertTrue("first row at $top starts under the status bar ${bars().top}", top >= bars().top)
    }

    @Test fun aRealTouchOpensTheFormAndFocusesTheAddress() {
        waitFor(rowTitle)
        touch(rule.onNode(rowTitle).fetchSemanticsNode().boundsInWindow)
        waitFor(hasSetTextAction())
        val bars = bars()
        val height = rule.activity.window.decorView.height
        val field = rule.onNode(hasSetTextAction()).fetchSemanticsNode().boundsInWindow
        assertTrue("address field ${field.top} starts under the status bar ${bars.top}", field.top >= bars.top)
        val connect = androidx.compose.ui.test.hasText("Connect") or androidx.compose.ui.test.hasText("Verbinden")
        val button = rule.onNode(connect).also { it.performScrollTo() }.fetchSemanticsNode().boundsInWindow
        assertTrue("button bottom ${button.bottom} reaches the navigation bar at ${height - bars.bottom}", button.bottom <= height - bars.bottom)
        touch(field)
        rule.onNode(hasSetTextAction()).assertIsFocused()
    }
}
