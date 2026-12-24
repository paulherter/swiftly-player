package de.paulherter.swiftly

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u7-5 round 2, emulator finding: a tap on the "Sign-in needed" row did nothing because the page drew its row under the
 * system status bar window (136 px on the phone AVD), which takes the touch. The row has to start below the status bar
 * inset, whatever its height; the inset comes from the system, never a fixed number.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class StartTapBelowStatusBarTest {
    @get:Rule val rule = createComposeRule()
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr.", listOf(SignInAgainRow("jellyfin", null, null, "Neu anmelden nötig")))

    @Test fun theRowAndTheNoticeStartBelowTheStatusBarInset() {
        val bar = 80.dp
        rule.setContent { SignInAgainStartContent(core, WindowInsets(top = bar)) { _, _, _ -> } }
        assertTrue(rule.onNodeWithText(core.notice!!).getUnclippedBoundsInRoot().top >= bar)
        assertTrue(rule.onNodeWithText("Jellyfin").getUnclippedBoundsInRoot().top >= bar)
    }
}

/** The token check of a page's 401 runs for every account that shows the 401, not once per start (a second account signed in after the first was revoked stayed on "Sign-in refused"). */
class RevokedCheckPerAccountTest {
    @Test fun aNewActiveAccountIsCheckedAgainAfterTheFirstWasSignedOff() {
        val app = revokedCheckDueFor
        assertTrue(app(null, "a"))
        assertTrue(app("a", "b"))
        assertTrue(!app("a", "a"))
        assertTrue(!app(null, ""))
    }
}
