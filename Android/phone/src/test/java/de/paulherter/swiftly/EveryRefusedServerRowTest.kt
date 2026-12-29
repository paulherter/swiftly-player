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

/** F-52: two refused servers of one kind are two rows, on the phone and on the TV, and each tap leads to its own server. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class EveryRefusedServerRowTest {
    @get:Rule val rule = createComposeRule()
    private val home = SignInAgainRow("jellyfin", "https://home.example", "paul", "Neu anmelden nötig · https://home.example")
    private val parents = SignInAgainRow("jellyfin", "https://parents.example", "mia", "Neu anmelden nötig · https://parents.example")
    private val core = UnreadableAccounts("Die Anmeldung gilt nicht mehr.", listOf(home, parents))

    @Test fun thePhoneListsBothAndEachTapOpensItsOwnServer() {
        val tapped = mutableStateOf<Triple<ServerKind, String?, String?>?>(null)
        rule.setContent { UnreadableAccountsList(core) { kind, address, user -> tapped.value = Triple(kind, address, user) } }
        for (row in core.rows) {
            rule.onNodeWithText(row.under).assertIsDisplayed().performClick()
            assertEquals(Triple(ServerKind.Jellyfin, row.address, row.user), tapped.value)
        }
    }

    @Test fun theTvListsBothAndEachPressOpensItsOwnServer() {
        val tapped = mutableStateOf<String?>(null)
        rule.setContent { androidx.compose.foundation.layout.Column { TvSignInAgainRows(core) { _, address, _ -> tapped.value = address } } }
        for (row in core.rows) {
            rule.onNodeWithText(row.under).performClick()
            assertEquals(row.address, tapped.value)
        }
    }
}
