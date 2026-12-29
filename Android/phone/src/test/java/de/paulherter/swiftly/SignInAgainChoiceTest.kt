package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.printToString
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.tv.TvFirstStartFlow
import javax.crypto.spec.SecretKeySpec
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * F-493: the only account's sign-in ran out and the app offered nothing but the same person at the same server, also after a restart.
 * The row to sign in again stands over the server choice now, so another person or another server is one tap away.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class, qualifiers = "w960dp-h1600dp")
class SignInAgainChoiceTest {
    @get:Rule val rule = createComposeRule()
    private lateinit var app: SwiftlyApplication

    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    /** The two places `onCreate` sets from the device's language; the core names the page and the row in it. */
    private fun language(tag: String) { de.paulherter.swiftly.shared.Texts.put("language", tag); de.paulherter.swiftly.rustcore.setAppLanguage(tag) }

    /** The app without `onCreate`, its only account refused by the server, as the core keeps it. */
    @Before fun refused() {
        val context = RuntimeEnvironment.getApplication()
        language("de")
        app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        fun prefs(name: String) = SharedStringPrefs(context.getSharedPreferences(name, Context.MODE_PRIVATE))
        val store = Store(context)
        val secrets = AndroidSecretStore(prefs("swiftly"), GcmSealer { SecretKeySpec(ByteArray(32), "AES") })
        store.put("secrets", secrets); store.put("stored", StoredAccounts(secrets) { true })
        app.put("store", store)
        app.put("settings", Settings(store))
        app.put("looks", de.paulherter.swiftly.support.Looks(app))
        app.put("rk", RustKern(app))
        app.rk.put("core", Core(AndroidPlatform("Test", null) { }, secrets, AndroidKeyValueStore(prefs("swiftly-core")), SeerrStartMoveTest.Net()))
        app.rk.markRevoked("jellyfin", SERVER, "paul")
        assertEquals(listOf(SERVER to "paul"), app.rk.unreadableAccounts().rows.map { it.address to it.user })
    }

    /** One process runs many test classes, the next one finds the core as it starts. */
    @After fun languageBack() = language("en")

    @Test fun aRefusedAccountOpensTheServerChoice() {
        assertEquals(StartPhase.SignInAgain, app.startPhase())
        assertEquals(Phase.Server, firstPage(app.startPhase()))
        assertEquals(Phase.Server, firstPage(StartPhase.FirstRun))
        assertEquals(Phase.Start, firstPage(StartPhase.Main))
    }

    private fun row() = rule.onNodeWithText("Neu anmelden nötig", substring = true)
    /** Waits; when it never comes, the failure names what the page shows instead. */
    private fun until(what: String, there: () -> Boolean) = try { rule.waitUntil("never: $what", 10_000, there) }
        catch (e: androidx.compose.ui.test.ComposeTimeoutException) { throw AssertionError("never: $what, the page: " + rule.onRoot().printToString(), e) }

    /** The row and every way to somebody else; the row leads to the same person, Back from there to the choice again. */
    private fun rowAndChoice(vararg signIn: String, page: @Composable () -> Unit) {
        rule.setContent { page() }
        until("the row") { rule.onAllNodesWithText("Neu anmelden nötig", substring = true).fetchSemanticsNodes().isNotEmpty() }
        rule.onNodeWithText("Welchen Server hast du?").assertIsDisplayed()
        row().assertIsDisplayed()
        for (kind in listOf("Swiftly Engine", "Jellyfin", "Plex", "Emby")) assertTrue("no way to $kind",
            rule.onAllNodesWithContentDescription(kind, substring = true).fetchSemanticsNodes().isNotEmpty())
        row().performClick()
        until("the sign-in of the row") { rule.onAllNodesWithText("Welchen Server hast du?").fetchSemanticsNodes().isEmpty() && signIn.all { rule.onAllNodesWithText(it, substring = true).fetchSemanticsNodes().isNotEmpty() } }
        rule.runOnUiThread { back() }
        until("the choice again") { rule.onAllNodesWithText("Welchen Server hast du?").fetchSemanticsNodes().isNotEmpty() }
    }

    private lateinit var back: () -> Unit
    @Composable private fun WithBack(page: @Composable () -> Unit) {
        val owner = androidx.activity.compose.LocalOnBackPressedDispatcherOwner.current!!
        back = { owner.onBackPressedDispatcher.onBackPressed() }
        page()
    }

    @Test fun thePhoneShowsTheRowOverTheServerChoice() {
        rowAndChoice(SERVER, "paul") { WithBack { FirstStartFlow(app) { } } }
        rule.onNodeWithText("Adresse eingeben").assertIsDisplayed()
    }

    /** u7-5 round 2, emulator finding: a row under the status bar window does not get the tap. It starts below the system's inset, whatever its height. */
    @Test fun theRowAndTheNoticeStartBelowTheStatusBarInset() {
        lateinit var view: android.view.View
        rule.setContent { view = androidx.compose.ui.platform.LocalView.current; FirstStartFlow(app) { } }
        until("the row") { rule.onAllNodesWithText("Neu anmelden nötig", substring = true).fetchSemanticsNodes().isNotEmpty() }
        val bars = WindowInsetsCompat.Type.statusBars()
        val without = row().getUnclippedBoundsInRoot().top
        rule.runOnUiThread { ViewCompat.dispatchApplyWindowInsets(view, WindowInsetsCompat.Builder().setInsets(bars, Insets.of(0, 300, 0, 0)).setVisible(bars, true).build()) }
        rule.waitForIdle()
        val bar = with(rule.density) { 300.toDp() }
        assertTrue("the inset did not arrive", row().getUnclippedBoundsInRoot().top > without)
        assertTrue(row().getUnclippedBoundsInRoot().top >= bar)
        assertTrue(rule.onNodeWithText(app.rk.unreadableAccounts().notice!!).getUnclippedBoundsInRoot().top >= bar)
    }

    /** The TV opens the row's server on the page that names whose sign-in is gone (tvOS `accountCard`). */
    @Test fun theTvShowsTheRowOverTheServerChoice() = rowAndChoice("Anmelden") { WithBack { TvFirstStartFlow(app) { } } }

    /** As on Apple TV: the first kind, also with a row to sign in again above it. */
    @Test fun onTheTvTheFocusStartsOnTheFirstKind() {
        rule.setContent { TvFirstStartFlow(app) { } }
        until("a focus") { rule.onAllNodes(isFocused()).fetchSemanticsNodes().isNotEmpty() }
        rule.onNode(hasClickAction() and hasContentDescription("Swiftly Engine")).assertIsFocused()
    }

    /** Nobody was refused: the first page of a fresh app stays as it was. */
    @Test fun aFreshAppShowsNoRow() {
        app.rk.forgetSignIn("jellyfin", listOf(SERVER))
        rule.setContent { TvFirstStartFlow(app) { } }
        until("the choice") { rule.onAllNodesWithText("Welchen Server hast du?").fetchSemanticsNodes().isNotEmpty() }
        assertTrue(rule.onAllNodesWithText("Neu anmelden", substring = true).fetchSemanticsNodes().isEmpty())
    }

    private companion object { const val SERVER = "https://home.example" }
}
