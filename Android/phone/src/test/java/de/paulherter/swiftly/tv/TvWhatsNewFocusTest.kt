package de.paulherter.swiftly.tv

import android.app.Application
import android.content.Context
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusManager
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotFocused
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.pressKey
import androidx.test.platform.app.InstrumentationRegistry
import de.paulherter.swiftly.Store
import de.paulherter.swiftly.StoredAccounts
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.Looks
import de.paulherter.swiftly.support.Support
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import javax.crypto.spec.SecretKeySpec

/** "What's new" and the gift over Start: the remote stays on the window's buttons, and the page behind gets nothing until it is closed. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvWhatsNewFocusTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var app: SwiftlyApplication
    private lateinit var focus: FocusManager
    private val lower = FocusRequester()
    private var reached = 0
    private var pressed = 0

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    @Before fun start() {
        // A TV has no touch.
        InstrumentationRegistry.getInstrumentation().setInTouchMode(false)
        FocusRemember.lastOne = null
        val context = RuntimeEnvironment.getApplication()
        context.getSharedPreferences("swiftly", Context.MODE_PRIVATE).edit().clear().commit()
        app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        val store = Store(context)
        val secrets = AndroidSecretStore(SharedStringPrefs(context.getSharedPreferences("swiftly", Context.MODE_PRIVATE)),
                                         GcmSealer { SecretKeySpec(ByteArray(32), "AES") })
        store.put("secrets", secrets); store.put("stored", StoredAccounts(secrets) { true })
        app.put("store", store)
        app.put("support", Support(app))
        app.put("looks", Looks(app))
    }

    @After fun end() { crashNoticeShown.value = false; FocusRemember.lastOne = null }

    /** Two buttons as the page, the windows above them, under the lock of `TvActivity`. The lower button was pressed last. */
    private fun page() {
        rule.setContent {
            focus = LocalFocusManager.current
            TvFocusLock(crashNoticeShown.value || tvWindowOpen(app)) {
                Box(Modifier.fillMaxSize()) {
                    Column {
                        TvButton("upper", focusChanged = { if (it) reached++ }) { pressed++ }
                        TvButton("lower", modifier = Modifier.focusRequester(lower), focusChanged = { if (it) reached++ }) { pressed++ }
                    }
                    TvWhatsNewLayer(app, startBare = false)
                }
            }
        }
        rule.runOnIdle { lower.requestFocus() }
        press(Key.DirectionCenter)
        rule.onNodeWithText("lower").assertIsFocused()
        assertEquals(1, pressed)
        reached = 0; pressed = 0
    }

    private fun settle() { rule.waitForIdle(); rule.mainClock.advanceTimeBy(500); rule.waitForIdle() }
    private fun press(key: Key) { rule.onNode(isFocused()).performKeyInput { pressKey(key) }; settle() }
    private fun set(change: () -> Unit) { rule.runOnIdle(change); settle() }

    private val understood get() = rule.onNodeWithText(translated("Verstanden"))
    private fun news() = set {
        app.looks.tvWhatsNew.value = JSONObject("""{"version":"1.2.0","title":{"en":"New"},"items":[],"primary":{"label":"continue","action":"dismiss"}}""")
    }

    /** As in `TvActivity`: only the inner content reads the choice, so closing it composes nothing around the mark. */
    @Test fun closingTheChoiceIsToldAlsoWhenOnlyTheInnerContentReadsIt() {
        val open = mutableStateOf(true)
        var around = 0
        rule.setContent {
            SideEffect { around++ }
            TvPickerMark(app) { open.value }
            TvFocusLock(false) {
                Box(Modifier.fillMaxSize()) { Inner { if (open.value) TvButton("choice") { open.value = false } } }
            }
        }
        rule.runOnIdle { assertEquals(true, app.looks.pickerOpen.value) }
        val before = around
        set { open.value = false }
        assertEquals("the content around the mark was composed again, so the test shows nothing", before, around)
        assertEquals(false, app.looks.pickerOpen.value)
    }

    @Composable private fun Inner(content: @Composable () -> Unit) { content() }

    @Test fun theButtonHasTheFocusAndNoKeyLeavesIt() {
        page(); news()
        understood.assertIsFocused()
        for (key in listOf(Key.DirectionDown, Key.DirectionDown, Key.DirectionDown, Key.DirectionUp, Key.DirectionLeft, Key.DirectionRight)) {
            press(key)
            understood.assertIsFocused()
        }
        assertEquals("the page behind was reached", 0, reached)
        assertEquals("the page behind was pressed", 0, pressed)
    }

    @Test fun aLostFocusComesBackToTheButtonAndNotToThePage() {
        page(); news()
        set { focus.clearFocus(force = true) }
        understood.assertIsFocused()
        // As Start does when its rows arrive late.
        set { runCatching { lower.requestFocus() } }
        understood.assertIsFocused()
        assertEquals("the page behind was reached", 0, reached)
    }

    @Test fun closingHandsTheFocusBack() {
        page(); news()
        press(Key.DirectionCenter)
        assertNull(app.looks.tvWhatsNew.value)
        rule.onNodeWithText("lower").assertIsFocused()
        assertEquals("the key that closed the window went on to the page", 0, pressed)
    }

    @Test fun underTheCrashNoticeTheWindowWaits() {
        page()
        set { crashNoticeShown.value = true }
        news()
        understood.assertIsNotFocused()
        set { crashNoticeShown.value = false }
        understood.assertIsFocused()
        assertEquals(0, reached)
    }

    @Test fun theGiftHoldsTheFocusToo() {
        page()
        set { app.looks.tvGift.value = Looks.TvGiftStage(app.looks.catalog.first { it.isGift }.id, claiming = false) }
        val take = rule.onNodeWithText(translated("Hol ihn dir"))
        take.assertIsFocused()
        repeat(3) { press(Key.DirectionDown); take.assertIsFocused() }
        press(Key.DirectionRight)
        rule.onNodeWithText(translated("Nicht jetzt")).assertIsFocused()
        assertEquals("the page behind was reached", 0, reached)
        press(Key.DirectionCenter)
        assertNull(app.looks.tvGift.value)
        rule.onNodeWithText("lower").assertIsFocused()
    }
}
