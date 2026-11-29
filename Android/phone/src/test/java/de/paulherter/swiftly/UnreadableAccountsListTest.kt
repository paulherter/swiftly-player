package de.paulherter.swiftly

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.runtime.mutableStateOf
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u7-1b on Android: the core says an account could not be read (`needsSignIn`, `unreadableNotice`, `needsSignInLabel`);
 * the screen shows the notice and one "Neu anmelden nötig" row per server, and a tap leads to that server's sign-in
 * while the notice stays (it was hidden for good after the first tap).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class UnreadableAccountsListTest {
    @get:Rule val rule = createComposeRule()

    private val core = UnreadableAccounts("Dein Konto bei Emby konnte nicht gelesen werden. Melde dich neu an.", listOf("emby"), "Neu anmelden nötig")

    @Test fun showsTheNoticeAndTheRowFromTheCoreState() {
        rule.setContent { UnreadableAccountsList(core) { _, _, _ -> } }
        rule.onNodeWithText(core.notice!!).assertIsDisplayed()
        rule.onNodeWithText("Neu anmelden nötig").assertIsDisplayed()
    }

    @Test fun aTapOpensThatServersSignInAndTheNoticeStays() {
        val tapped = mutableStateOf<ServerKind?>(null)
        rule.setContent { UnreadableAccountsList(core) { kind, _, _ -> tapped.value = kind } }
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(ServerKind.Emby, tapped.value)
        rule.onNodeWithText(core.notice!!).assertIsDisplayed()
    }
}
