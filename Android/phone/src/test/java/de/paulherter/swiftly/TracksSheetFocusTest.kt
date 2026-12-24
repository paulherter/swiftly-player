package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuMaxHeight
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuTrackChoice
import de.paulherter.swiftly.rustcore.PlayerMenuTrackTabPage
import de.paulherter.swiftly.rustcore.PlayerMenuTracksPage
import de.paulherter.swiftly.rustcore.PlayerMenuValueRow
import de.paulherter.swiftly.rustcore.PlayerMenuWords
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** G-45: with the remote "Untertitel & Ton" opens in the list "Ton", like on Apple TV. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w960dp-h540dp-television")
class TracksSheetFocusTest {
    @get:Rule val rule = createComposeRule()

    private fun row(name: String, on: Boolean) = PlayerMenuTrackChoice(name, false, on, false, false, false, PlayerMenuAction.LeaveGroup)
    private fun list(name: String, vararg rows: PlayerMenuTrackChoice) = PlayerMenuTrackTabPage(PlayerMenuWords.Literal(name), rows.toList(), null)
    private fun tool(name: String) = PlayerMenuValueRow(PlayerMenuWords.Literal(name), PlayerMenuWords.Literal(""), PlayerMenuAction.LeaveGroup)

    private fun open(audio: PlayerMenuTrackTabPage, subtitles: PlayerMenuTrackTabPage) = rule.setContent {
        CompositionLocalProvider(LocalSheetTv provides true, LocalSwiftlyMenuMaxHeight provides 500f) {
            Box(Modifier.size(960.dp, 540.dp)) {
                PlayerTracksSheet(PlayerMenuTracksPage(emptyList(), subtitles, audio, tool("look"), tool("time"), tool("sound time")), {})
            }
        }
    }

    private fun focusOn(name: String) = rule.waitUntil(3000) {
        rule.onAllNodes(isFocused() and (hasText(name) or hasAnyDescendant(hasText(name)))).fetchSemanticsNodes().isNotEmpty()
    }

    @Test fun opensOnTheChosenSoundAlsoWithAChosenSubtitle() {
        open(list("T", row("sound one", false), row("sound two", true)), list("U", row("no subtitle", false), row("subtitle one", true)))
        focusOn("sound two")
    }

    /** No sound in the list yet: the remote still has a place. */
    @Test fun opensOnTheSubtitleWhileThereIsNoSound() {
        open(list("T"), list("U", row("no subtitle", true), row("subtitle one", false)))
        focusOn("no subtitle")
    }
}
