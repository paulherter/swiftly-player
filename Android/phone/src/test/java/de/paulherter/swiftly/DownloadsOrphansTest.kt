package de.paulherter.swiftly

import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import de.paulherter.swiftly.rustcore.DownloadOffer
import de.paulherter.swiftly.rustcore.DownloadOrphans
import de.paulherter.swiftly.shared.translated
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * u2-1b on Android: a broken `liste.json` leaves finished files that no entry claims. The core says so (`orphans`);
 * the downloads page shows the "Fertige Downloads gefunden" row instead of an empty page that says nothing was loaded.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class DownloadsOrphansTest {
    @get:Rule val rule = createComposeRule()

    private val offered = DownloadOrphans(1uL, listOf(DownloadOffer("e1", "e1.mkv", "mkv"), DownloadOffer("e2", "e2.mkv", "mkv")), emptyList())
    private val stray = DownloadOrphans(1uL, emptyList(), listOf("x.bin"))

    @Test fun offeredFilesShowTheirRow() {
        rule.setContent { LazyColumn { orphanItems(offered, {}, {}) } }
        rule.onNodeWithText(translated("Fertige Downloads gefunden")).assertExists()
    }

    @Test fun strayFilesShowTheCleanupRow() {
        rule.setContent { LazyColumn { orphanItems(stray, {}, {}) } }
        rule.onNodeWithText(translated("Unbekannte Dateien entfernen")).assertExists()
    }

    @Test fun anEmptyListWithOfferedFilesDoesNotSayNothingWasLoaded() {
        rule.setContent { DownloadsEmptyState(entriesEmpty = true, orphans = offered) }
        rule.onNodeWithText(translated("Noch nichts geladen")).assertDoesNotExist()
    }

    @Test fun anEmptyListWithoutAnyFileSaysNothingWasLoaded() {
        rule.setContent { DownloadsEmptyState(entriesEmpty = true, orphans = DownloadOrphans(0uL, emptyList(), emptyList())) }
        rule.onNodeWithText(translated("Noch nichts geladen")).assertExists()
    }
}
