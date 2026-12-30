package de.paulherter.swiftly.tv

import de.paulherter.swiftly.ProfilePickerRule
import de.paulherter.swiftly.rustcore.LinkState
import de.paulherter.swiftly.rustcore.PageId
import de.paulherter.swiftly.rustcore.SettingsPage
import de.paulherter.swiftly.rustcore.SettingsPageLoad
import de.paulherter.swiftly.rustcore.SettingsRowControl
import de.paulherter.swiftly.rustcore.SettingsShowsOn
import de.paulherter.swiftly.rustcore.SettingsTreeRow
import de.paulherter.swiftly.rustcore.SettingsTreeSection
import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The pure rules of the TV's sign-in, profile and management pages, each as the Apple TV has it. */
class TvSignInAndProfileRulesTest {
    @Test fun aStepReturnsToWhatWasPressedWhileItStillStands() {
        assertEquals("primary", tvLoginLanding(null, listOf("primary", "b:link"), "primary"))
        assertEquals("b:link", tvLoginLanding("b:link", listOf("primary", "b:link"), "primary"))
        // The server in the WLAN that was pressed is gone meanwhile.
        assertEquals("kind:swiftly", tvLoginLanding("found:http://a", listOf("kind:swiftly"), "kind:swiftly"))
    }

    @Test fun aSolvedReportHandsTheFocusToTheRowThatMovedUp() {
        assertEquals(2L, issueRowToReturn(listOf(1, 2, 3), 2, 1))
        assertEquals(3L, issueRowToReturn(listOf(1, 3), 2, 1))
        assertEquals(1L, issueRowToReturn(listOf(1), 2, 1))
        assertEquals(null, issueRowToReturn(emptyList(), 2, 1))
        assertEquals(null, issueRowToReturn(listOf(1, 2), null, 0))
    }

    @Test fun aSeerrThatDoesNotAnswerKeepsItsConnection() {
        assertEquals("Sitzung aktiv", tvSeerrStanding(true, true, LinkState.SIGNED_IN))
        assertEquals("Seerr nicht erreichbar", tvSeerrStanding(false, true, LinkState.UNREACHABLE))
        assertEquals(null, tvSeerrStanding(false, false, LinkState.UNREACHABLE))
        assertEquals(null, tvSeerrStanding(false, true, LinkState.NEEDS_PASSWORD))
    }

    @Test fun aStoredSeerrConnectionCanAlwaysBeDisconnected() {
        fun parts(own: Boolean, byEngine: Boolean, connected: Boolean, state: LinkState) =
            tvSeerrParts(tvSeerrStanding(connected, own, state), own, byEngine)
        // Refused and stored: sign in again, or let it go.
        assertEquals(setOf(TvSeerrPart.FORM, TvSeerrPart.DISCONNECT), parts(true, false, false, LinkState.FAILED))
        assertEquals(setOf(TvSeerrPart.FORM, TvSeerrPart.DISCONNECT), parts(true, false, false, LinkState.NEEDS_PASSWORD))
        // Nothing stored: nothing to disconnect.
        assertEquals(setOf(TvSeerrPart.FORM), parts(false, false, false, LinkState.FAILED))
        // The Engine answers with the account's session.
        assertEquals(setOf(TvSeerrPart.EDIT_ADDRESS), parts(false, true, true, LinkState.SIGNED_IN))
        // Standing connections keep their button.
        assertEquals(setOf(TvSeerrPart.DISCONNECT), parts(true, false, true, LinkState.SIGNED_IN))
        assertEquals(setOf(TvSeerrPart.DISCONNECT), parts(true, false, false, LinkState.UNREACHABLE))
    }

    @Test fun everyAccountOfTheServerInUseNamesItsKind() {
        fun account(id: String, address: String, active: Boolean) = ProfilePickerRule.Entry(id, id, null, "Server", active, address)
        val active = account("a", "https://one", true)
        assertTrue(tvOnServerOf(active, active))
        assertTrue(tvOnServerOf(account("b", "https://one", false), active))
        assertFalse(tvOnServerOf(account("c", "https://two", false), active))
        assertFalse(tvOnServerOf(account("c", "https://two", false), null))
    }

    @Test fun managementNeedsAConnectedSeerr() {
        assertTrue(tvManagementShows(seerrRow = true, connected = true))
        assertFalse(tvManagementShows(seerrRow = true, connected = false))
        assertFalse(tvManagementShows(seerrRow = false, connected = true))
    }

    @Test fun theFrameRateStandsWithThePicture() {
        fun row(key: String) = SettingsTreeRow(key, key, key, null, null, SettingsRowControl.Info(""), true, SettingsShowsOn(true, true, true, true), false)
        fun section(title: String, vararg keys: String) = SettingsTreeSection(title, title, keys.map { row(it) }, null, null)
        val page = SettingsPage(PageId.PLAYBACK, "Wiedergabe", "Wiedergabe", null, listOf(
            section("Bild und Ton", "quality", "qualityMobile", "tonSprache", "subtitles", "utAussehen"),
            section("Ablauf", "naechsteAuto", "introAbspannAuto", "naechsteKnopfAus", "skip"),
            section("Im Player", "endzeitImPlayer", "bildrateAnpassen")), SettingsPageLoad.Ready)
        val groups = tvSettingsGroups(page, null)
        assertEquals(listOf("Bild und Ton", "Ablauf", "Im Player"), groups.map { it.title })
        assertEquals(listOf(listOf("quality", "tonSprache", "subtitles", "utAussehen", "bildrateAnpassen"),
            listOf("naechsteAuto", "introAbspannAuto", "naechsteKnopfAus", "skip"), listOf("endzeitImPlayer")), groups.map { g -> g.rows.map { it.key } })
    }

    @Test fun aSupporterReadsThePlanAndTheDay() {
        assertEquals(listOf("Monatlich", "Jährlich", "Für immer", "Einfach Danke ☕", "Einfach Danke ☕"), listOf("monthly", "yearly", "lifetime", "", null).map(::tvSupportWord))
        assertEquals("26. Dezember 2026", tvSupportSince(1_798_243_200_000L, "de", ZoneOffset.UTC))
    }

    @Test fun eachCodePageSaysWhatItsCodeIsFor() {
        assertEquals("Fehler melden", tvCodeTexts("fehler").first)
        assertEquals("Swiftly hat einen Discord", tvCodeTexts("discord").first)
    }
}
