package de.paulherter.swiftly.tv

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import de.paulherter.swiftly.rustcore.LoginPlexLink
import de.paulherter.swiftly.shared.translated
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The TV's Plex code page (tvOS `plexCode`): where to type the code, the code and the time left. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TvPlexCodeTest {
    @get:Rule val rule = createComposeRule()

    @Test fun thePageSaysWhereTheCodeGoesAndHowLongItLasts() {
        rule.setContent { TvPlexCode(LoginPlexLink("https://plex.tv/link", "AB12", 845L)) }
        rule.onNodeWithText(translated("Geh auf %s und gib diesen Code ein.", "plex.tv/link")).assertExists()
        rule.onNodeWithContentDescription(translated("Code") + " A B 1 2").assertExists()
        rule.onNodeWithText(plexWaitLine(845L)).assertExists()
    }

    @Test fun theTimeLeftReadsAsMinutesAndSeconds() {
        assertEquals(translated("Warte auf Plex · noch %d:%s", 14L, "05"), plexWaitLine(845L))
        assertEquals(translated("Warte auf Plex · noch %d:%s", 0L, "09"), plexWaitLine(9L))
        assertEquals(plexWaitLine(0L), plexWaitLine(-3L))
        assertEquals(translated("Warte auf Plex"), plexWaitLine(null))
    }
}
