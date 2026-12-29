package de.paulherter.swiftly.tv

import de.paulherter.swiftly.ProfilePickerRule
import de.paulherter.swiftly.rustcore.PageId
import de.paulherter.swiftly.rustcore.SettingsPage
import de.paulherter.swiftly.rustcore.SettingsPageLoad
import de.paulherter.swiftly.rustcore.SettingsRowControl
import de.paulherter.swiftly.rustcore.SettingsShowsOn
import de.paulherter.swiftly.rustcore.SettingsTreeRow
import de.paulherter.swiftly.rustcore.SettingsTreeSection
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.LicenseComponent
import de.paulherter.swiftly.shared.LicenseState
import de.paulherter.swiftly.shared.OfferingSection
import de.paulherter.swiftly.shared.licenseParagraphs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Where the TV's settings rows stand, as on the Apple TV, and what the licence page shows beside its list. */
class TvSettingsPlacesTest {
    private fun row(key: String, icon: String? = null) =
        SettingsTreeRow(key, key, key, null, icon, SettingsRowControl.Info(""), true, SettingsShowsOn(true, true, true, true), false)
    private fun section(title: String, footer: String?, vararg keys: String) = SettingsTreeSection(title, title, keys.map { row(it) }, footer, null)
    private fun page(id: PageId, title: String, vararg sections: SettingsTreeSection) =
        SettingsPage(id, title, title, null, sections.toList(), SettingsPageLoad.Ready)
    private fun keys(groups: List<TvSettingsGroup>) = groups.map { g -> g.rows.map { it.key } }

    @Test fun startHasNoResetAndItsSwitchesBelowTheRows() {
        val home = page(PageId.HOME, "Startseite", section("Reihen", null, "reihen", "add"), section("Anzeige", null, "neuGetrennt", "weiterschauenEineReihe", "genreChips"),
            section("Nächste Folge", null, "naechsteWiederschauen", "naechsteMaxTage"), section("", null, "startZuruecksetzen"))
        val groups = tvSettingsGroups(home, null)
        assertEquals(listOf("Startseite", "Nächste Folge"), groups.map { it.title })
        assertEquals(listOf(listOf("reihen", "add", "neuGetrennt", "weiterschauenEineReihe"), listOf("naechsteWiederschauen", "naechsteMaxTage")), keys(groups))
    }

    @Test fun serverCarriesSeerrTheSyncLineAndAdvancedOnThePage() {
        val server = page(PageId.SERVER_SYNC, "Server und Abgleich", section("", null, "serverInfo", "verbindungPruefen"),
            section("Abgleich", "Zuletzt abgeglichen: vor 2 Min.", "einstellungenSync"), section("", null, "seerr", "erweitert"))
        val advanced = page(PageId.ADVANCED, "Erweitert", section("", null, "eigeneHeader", "loeschenSperren"), section("Netzwerk", null, "pufferstufe"), section("", null, "askProfileAtLaunch"))
        val groups = tvSettingsGroups(server, advanced)
        assertEquals(listOf(listOf("serverInfo", "seerr"), listOf("einstellungenSync"), listOf("eigeneHeader", "pufferstufe")), keys(groups))
        assertEquals("Zuletzt abgeglichen: vor 2 Min.", groups[1].footer)
        assertEquals("Erweitert", groups[2].title)
        // Plex without a cloud has no sync row: no empty group stays behind.
        assertEquals(2, tvSettingsGroups(page(PageId.SERVER_SYNC, "x", section("", null, "serverInfo")), advanced).size)
    }

    /** The core's page always says "Keine": the row names what this device keeps for the server. */
    @Test fun theHeaderRowNamesTheDevicesOwnNumber() {
        assertEquals("2", ownHeadersShown(2, "Keine"))
        assertEquals("Keine", ownHeadersShown(0, "Keine"))
    }

    @Test fun everyRowButTheHomeOnesHasASymbol() {
        assertEquals(null, tvRowGlyph(PageId.HOME, row("neuGetrennt", "square.split.2x1")))
        assertEquals(Glyph.Gauge, tvRowGlyph(PageId.PLAYBACK, row("quality", "slider.horizontal.3")))
        assertEquals(Glyph.Film, tvRowGlyph(PageId.PLAYBACK, row("bildrateAnpassen")))
        assertEquals(Glyph.Bookmark, tvRowGlyph(PageId.TILES, row("merklisteAn", "bookmark")))
        assertEquals(Glyph.Gear, tvRowGlyph(PageId.PLAYBACK, row("unknown")))
    }

    @Test fun onlyPeopleWithOneNameCarryTheirServer() {
        assertEquals(setOf("demo"), ProfilePickerRule.sharedNames(listOf("demo", "anna", "demo")))
        assertEquals(listOf(5, 2), ProfilePickerRule.rows((1..7).toList()).map { it.size })
    }

    @Test fun aLicenseIsReadParagraphByParagraph() {
        assertEquals(listOf("Title", "one two", "three"), licenseParagraphs("     Title\r\none\r\ntwo\r\n\r\nthree\n"))
    }

    @Test fun theLicencePageShowsTheFocusedComponent() {
        val b = LicenseComponent("a", "Alpha", "1.0", "MIT", "Someone", "https://example.org", listOf("mit.txt", "gone.txt"), "app", "A note")
        val inventory = LicenseState(listOf(b), "Offer", listOf(OfferingSection("Part", listOf("p1", "p2"))), "https://example.org/src")
        val blocks = licenseBlocks(inventory, "a") { if (it == "mit.txt") "x\ny\n\nz" else null }
        assertEquals("Alpha", blocks.first().text)
        assertTrue(blocks[1].text.contains("1.0") && blocks[1].text.contains("https://example.org"))
        assertEquals("A note", blocks[2].text)
        assertEquals(listOf("x y", "z"), blocks.subList(4, 6).map { it.text })
        assertEquals(7, blocks.size)
        val offer = licenseBlocks(inventory, "angebot") { null }
        assertEquals(listOf("Offer", "Part", "p1", "p2"), offer.take(4).map { it.text })
        assertTrue(offer.last().text.contains("https://example.org/src"))
    }
}
