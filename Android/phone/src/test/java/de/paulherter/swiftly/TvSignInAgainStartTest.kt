package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import de.paulherter.swiftly.tv.TvSignInAgainRows
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u7-5 prefill r3: the TV shows the core's "an account needs sign-in" state like the phone (`UnreadableAccountsList`): the notice and
 * one focusable row per server, and the row leads to that server's form with the kept address and user name.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TvSignInAgainStartTest {
    @get:Rule val rule = createComposeRule()
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr.", listOf(SignInAgainRow("emby", "https://emby.example:8920", "paul", "Neu anmelden nötig")))

    @Test fun theTvShowsTheNoticeAndTheRowAndTheTapHandsOverAddressAndUser() {
        val tapped = mutableStateOf<Triple<ServerKind, String?, String?>?>(null)
        rule.setContent { androidx.compose.foundation.layout.Column { TvSignInAgainRows(core) { kind, address, user -> tapped.value = Triple(kind, address, user) } } }
        rule.onNodeWithText(core.notice!!).assertIsDisplayed()
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(Triple(ServerKind.Emby, "https://emby.example:8920", "paul"), tapped.value)
    }
}
