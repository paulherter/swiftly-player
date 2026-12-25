package de.paulherter.swiftly.tv

import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import de.paulherter.swiftly.SearchState
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.RealObject
import org.robolectric.shadows.ShadowKeyEvent

/** 24.12., TV search: letters that come before the page has drawn the last one all stay ("nord" arrived as "d"). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class SearchTypingTest {
    @get:Rule val rule = createAndroidComposeRule<ComponentActivity>()
    private val st = SearchState()

    private fun page() {
        val focus = SearchFocus(st)
        rule.setContent {
            TvSearchKeyboard(st.term, { edit -> st.term = edit(st.term) }, focus, speaking = false, speak = null)
            LaunchedEffect(Unit) { focus.toKeys() }
        }
        rule.waitForIdle()
    }

    private fun key(code: Int) {
        rule.activity.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, code)); rule.activity.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, code))
    }

    /** All in one go on the main thread: nothing is drawn in between, as while results come in. */
    @Test fun aConnectedKeyboardLosesNoLetter() {
        page()
        rule.runOnUiThread { listOf(KeyEvent.KEYCODE_N, KeyEvent.KEYCODE_O, KeyEvent.KEYCODE_R, KeyEvent.KEYCODE_D).forEach(::key) }
        rule.runOnIdle { assertEquals("nord", st.term.lowercase()) }
    }

    @Test @Config(shadows = [GermanKeys::class]) fun anUmlautAndASpaceStayToo() {
        page()
        rule.runOnUiThread { listOf(KeyEvent.KEYCODE_F, KeyEvent.KEYCODE_SEMICOLON, KeyEvent.KEYCODE_R, KeyEvent.KEYCODE_SPACE, KeyEvent.KEYCODE_D, KeyEvent.KEYCODE_U).forEach(::key) }
        rule.runOnIdle { assertEquals("für du", st.term.lowercase()) }
    }

    @Test fun deletingQuicklyTakesALetterEachTime() {
        st.term = "nord"; page()
        rule.runOnUiThread { repeat(3) { key(KeyEvent.KEYCODE_DEL) } }
        rule.runOnIdle { assertEquals("n", st.term) }
    }

    @Test fun okThreeTimesOnOneKeyTypesThreeLetters() {
        page()
        val press = rule.onNodeWithContentDescription("A").fetchSemanticsNode().config[SemanticsActions.OnClick].action!!
        rule.runOnUiThread { repeat(3) { press() } }
        rule.runOnIdle { assertEquals("aaa", st.term.lowercase()) }
    }

    @Test fun okOnDeleteThreeTimesTakesThreeLetters() {
        st.term = "nord"; page()
        val press = rule.onNodeWithContentDescription("Löschen", substring = true).fetchSemanticsNode().config[SemanticsActions.OnClick].action!!
        rule.runOnUiThread { repeat(3) { press() } }
        rule.runOnIdle { assertEquals("n", st.term) }
    }
}

/** The characters of a German keyboard: the test's own key map knows no umlaut. */
@Implements(KeyEvent::class)
class GermanKeys : ShadowKeyEvent() {
    @RealObject private lateinit var event: KeyEvent
    @Implementation fun getUnicodeChar(): Int = when (val k = event.keyCode) {
        KeyEvent.KEYCODE_SEMICOLON -> 'ü'.code
        KeyEvent.KEYCODE_SPACE -> ' '.code
        in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z -> 'a'.code + k - KeyEvent.KEYCODE_A
        else -> 0
    }
}
