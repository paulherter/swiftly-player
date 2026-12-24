package de.paulherter.swiftly

import androidx.compose.foundation.layout.Column
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertHasClickAction
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import de.paulherter.swiftly.shared.translated
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Without network the series page says that only downloaded episodes play, and the others take no tap. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class OfflineEpisodesTest {
    @get:Rule val rule = createComposeRule()

    @Test fun onlyAFinishedDownloadPlaysWithoutNetwork() {
        assertTrue(playsOffline(noNetwork = true, downloadState = "fertig"))
        for (state in listOf(null, "laedt", "wartet", "angehalten", "fehler")) {
            assertFalse("$state", playsOffline(noNetwork = true, downloadState = state))
            assertTrue("$state", playsOffline(noNetwork = false, downloadState = state))
        }
    }

    @Test fun withoutTheServerTheSeriesListsItsFinishedEpisodes() {
        fun entry(id: String, series: String?, season: Int?, state: String = "fertig") = DownloadItem(id, "u1", "folge", id, "Serie", series,
            season, 1, null, "mkv", null, 1, 1, state, null, false, 0.0, true)
        val list = listOf(entry("e1", "s1", 1), entry("e2", "s1", 1, "laedt"), entry("e3", "s1", 2), entry("e4", "s1", null),
            entry("x1", "s2", 1), entry("f1", null, null))
        assertEquals(listOf("e1", "e3", "e4"), episodesHere(list, "s1", null).map { it.id })
        assertEquals(listOf("e1", "e4"), episodesHere(list, "s1", 1).map { it.id })
        assertEquals(emptyList<String>(), episodesHere(list, "s9", null).map { it.id })
    }

    @Test fun aLoadedTitleNamesItsPlaceLikeTheServerDoes() {
        assertEquals(translated("%lld Min.", 12), resumeWords(750.0))
        assertEquals(translated("%lld Std. %lld Min.", 1, 2), resumeWords(3725.0))
    }

    @Test fun theLineNamesWhatStillWorksAndTheRowTakesNoTap() {
        rule.setContent {
            Column {
                OfflineEpisodesLine()
                EpisodesRow(Episode("a", "1. Away", null, null, null, false), offline = true) { }
                EpisodesRow(Episode("b", "2. Here", null, null, null, false)) { }
            }
        }
        rule.onNodeWithText(translated("Du bist offline. Abspielen geht nur mit geladenen Folgen.")).assertExists()
        rule.onNodeWithText("1. Away").assertHasNoClickAction().assertIsNotEnabled()
        rule.onNodeWithText("2. Here").assertHasClickAction()
    }

    /** The arrow on the picture is said too: a downloaded episode's row carries "geladen" as its state and keeps its title. */
    @Test fun aDownloadedEpisodeSaysSo() {
        rule.setContent {
            Column {
                EpisodesRow(Episode("a", "1. Loaded", null, null, null, false), loaded = true) { }
                EpisodesRow(Episode("b", "2. Streamed", null, null, null, false)) { }
            }
        }
        rule.onNodeWithText("1. Loaded").assertHasClickAction().assert(hasStateDescription(translated("geladen")))
        rule.onNodeWithText("2. Streamed").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.StateDescription))
    }
}
