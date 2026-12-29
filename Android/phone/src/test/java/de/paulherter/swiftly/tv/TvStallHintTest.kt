package de.paulherter.swiftly.tv

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.PlayerHold
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The TV showed only the ring when the network was gone; phone and iPhone also say "Verbindung unterbrochen" after eight seconds. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvStallHintTest {
    @get:Rule val rule = createComposeRule()

    @Test fun theMessageStandsBelowTheRingAndOnlyForALongStall() {
        var hold by mutableStateOf(PlayerHold.LOADER)
        rule.setContent { Box(Modifier.fillMaxSize()) { TvStallHint(hold) } }
        rule.onNodeWithTag("player-hold-hint", useUnmergedTree = true).assertDoesNotExist()
        hold = PlayerHold.HINT
        rule.waitForIdle()
        val hint = rule.onNodeWithTag("player-hold-hint", useUnmergedTree = true).getUnclippedBoundsInRoot()
        // The ring is 43 dp in the middle of 540.
        assertTrue("$hint touches the ring", hint.top >= 270.dp + 21.5.dp + 8.dp)
        assertTrue("$hint reaches into the timeline", hint.bottom <= 420.dp)
        assertEquals("centred", 480f, (hint.left + hint.right).value / 2, 0.6f)
        hold = PlayerHold.NOTHING
        rule.waitForIdle()
        rule.onNodeWithTag("player-hold-hint", useUnmergedTree = true).assertDoesNotExist()
    }

    /** The player itself needs an engine and a server, so its own lines are read: the hint is drawn, and neither before the first picture nor in a pause. */
    @Test fun thePlayerDrawsItOnlyForAStallOfARunningPicture() {
        val player = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvPlayer.kt") }.first { it.isFile }
        val code = player.readLines().filter { !it.trimStart().startsWith("//") }.joinToString(" ").replace(Regex("\\s+"), " ")
        val call = Regex("""(?<!fun )TvStallHint\((?:de\.paulherter\.swiftly\.)?rememberPlayerHold\( ?(.*?), mayHint = true\)\)""").findAll(code).toList()
        assertEquals("the player draws the hint once", 1, call.size)
        assertEquals("a film that starts, the card and the next title have their own loader",
            setOf("stalled", "mediaWork.imageFree", "mediaWork.cardsSwitch == null", "!mediaWork.switches"), call.single().groupValues[1].split(" && ").toSet())
        val stalled = Regex("""val stalled = (.*?) var stallShown""").find(code)?.groupValues?.get(1)
        assertEquals("a pause is no stall",
            "!mediaWork.midFailed && (mediaWork.restoring || (mediaWork.running && (mediaWork.buffers || mediaWork.pictureMissing)))", stalled)
    }
}
