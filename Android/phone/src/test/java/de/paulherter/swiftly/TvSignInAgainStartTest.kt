package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import de.paulherter.swiftly.tv.TvSignInAgainStartContent
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u7-5 prefill r3: the TV shows the core's "an account needs sign-in" state like the phone (`SignInAgainStartContent`): the notice and
 * one focusable row per server, and the row leads to that server's form with the kept address and user name.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TvSignInAgainStartTest {
    @get:Rule val rule = createComposeRule()
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr. Bitte neu anmelden.", listOf("emby"), "Neu anmelden nötig",
        mapOf("emby" to "https://emby.example:8920"), mapOf("emby" to "paul"))

    @Test fun theTvShowsTheNoticeAndTheRowAndTheTapHandsOverAddressAndUser() {
        val tapped = mutableStateOf<Triple<ServerKind, String?, String?>?>(null)
        rule.setContent { TvSignInAgainStartContent(core) { kind, address, user -> tapped.value = Triple(kind, address, user) } }
        rule.onNodeWithText(core.notice!!).assertIsDisplayed()
        rule.onNodeWithText("Neu anmelden nötig").performClick()
        assertEquals(Triple(ServerKind.Emby, "https://emby.example:8920", "paul"), tapped.value)
    }
}
