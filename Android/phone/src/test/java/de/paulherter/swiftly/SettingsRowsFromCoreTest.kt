package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The "Darstellung" rows for new arrivals and "next episode" come from the core (`SettingsVm` rows), as on iPhone,
 * iPad and Apple TV. The page must not carry its own wording, descriptions or day picker.
 */
class SettingsRowsFromCoreTest {
    private val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly")
        .map(::File).first { it.isDirectory }

    private val pages = listOf("ProfilePage.kt", "tv/TvProfile.kt")

    private val retiredWording = listOf(
        "Neuzugänge getrennt",
        "Erneut geschaute Serien in Nächste Folge",
        "Nächste Folge: max. Tage",
        "So lange bleibt eine Serie drin",
        "Auch Serien, deren letzte Folge du nochmal geschaut hast",
        "listOf(0, 30, 90, 180, 365, 730, 1000)",
    )

    @Test fun pagesCarryNoOwnNextUpWording() {
        val found = pages.flatMap { page ->
            val text = File(folder, page).readText()
            retiredWording.filter { it in text }.map { "$page: $it" }
        }
        assertEquals("hard-coded Darstellung wording that the core owns", emptyList<String>(), found)
    }

    /**
     * SP-074: with Plex the settings live in Apple's cloud or on the device only. The TV said the cloud was there, so its page offered
     * "Auf allen Geräten gleich" with "In iCloud gespeichert." and nothing was synced. Without a cloud the core leaves the row out
     * (`kind_rules` in the core's `settings_tree_snapshots.rs`).
     */
    @Test fun noPageClaimsACloudThatAndroidDoesNotHave() {
        val claim = Regex("""cloudAvailable\s*=\s*([^,)\n]+)""")
        val found = pages.flatMap { page -> claim.findAll(File(folder, page).readText()).map { "$page: ${it.groupValues[1].trim()}" } }
        assertEquals(pages.map { "$it: false" }, found)
    }
}
