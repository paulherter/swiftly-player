package de.paulherter.swiftly.tv

import de.paulherter.swiftly.Settings
import de.paulherter.swiftly.SettingsBacking
import de.paulherter.swiftly.livePlayerPrefs
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.LookCardPart
import de.paulherter.swiftly.rustcore.PageId
import de.paulherter.swiftly.rustcore.RuleNetworkKind
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.SettingsAddable
import de.paulherter.swiftly.rustcore.SettingsAppFactsNow
import de.paulherter.swiftly.rustcore.SettingsHomeEdit
import de.paulherter.swiftly.rustcore.SettingsIntent
import de.paulherter.swiftly.rustcore.SettingsLibrary
import de.paulherter.swiftly.rustcore.SettingsRowControl
import de.paulherter.swiftly.rustcore.SettingsVm
import de.paulherter.swiftly.rustcore.host.AndroidHttpClient
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.AndroidSettingsStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.maxBitrate
import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The quality chosen on the TV's page is the one a film starts with (F-559): the real core writes, the app's [Settings] read. */
class TvQualityTest {
    /** The one preference file both sides use. */
    private class File(vararg values: Pair<String, String>) : StringPrefs, SettingsBacking {
        val map = linkedMapOf(*values)
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun keys(): Set<String> = map.keys
        override fun rememberValue(key: String) = map[key]
        override fun remember(key: String, value: String) { map[key] = value }
    }

    private val address = "https://Media.example.de/"
    private val server = "https://media.example.de"
    private val core = Core(AndroidPlatform("Test", null) {}, AndroidSecretStore(File(), GcmSealer { SecretKeySpec(ByteArray(32) { 9 }, "AES") }),
        AndroidKeyValueStore(File()), AndroidHttpClient())

    /** The model a TV page gets, exactly as the page builds it. */
    private fun vm(file: File, page: PageId, libraries: List<SettingsLibrary> = emptyList(), watchers: Boolean = false, accountNext: Boolean? = null): SettingsVm =
        core.settingsVmNative(AndroidSettingsStore(file), "de",
            tvSettingsFacts(address, tvPageForEveryServer(page), "Server", "10.10.0", converts = true, seerrOn = false, watchers = watchers, accountNext = accountNext).copy(libraries = libraries))

    private fun page(vm: SettingsVm, id: PageId) = checkNotNull(vm.page(id, core.settingsTreeInputNow(SettingsAppFactsNow(
        kind = ServerKind.JELLYFIN, liveTv = false, look = LookCardPart.NoLook, accountName = "tester", isAdministrator = false, hub = null, downloadsRunning = 0u,
        version = "1", supporter = false, cloudAvailable = false, addable = SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null,
        diskTotalBytes = 0L, newLayout = true, severalServers = false), "de")))

    private fun quality(vm: SettingsVm) = page(vm, PageId.PLAYBACK).sections.flatMap { it.rows }.first { it.key == "quality" }.control as SettingsRowControl.Choice
    private fun choose(file: File, label: String) {
        val vm = vm(file, PageId.PLAYBACK)
        vm.send(SettingsIntent.SetChoice("quality", quality(vm).options.first { it.label == label }.value))
    }
    private fun label(file: File) = quality(vm(file, PageId.PLAYBACK)).shown
    /** What `qualityReport` asks for at a film's start: direct play and the limit in bit/s. */
    private fun start(file: File) = Settings(file).let { it.alwaysDirectPlay to
        maxBitrate(RuleNetworkKind.WIFI, it.alwaysDirectPlay, it.bitratesLimit.toLong(), it.bitratesLimitMobile.toLong()) }
    private val unlimited = maxBitrate(RuleNetworkKind.WIFI, true, 0L, -1L)

    @Test fun aChosenLimitIsTheOneTheFilmStartsWith() {
        val file = File()
        choose(file, "8 Mbit/s")
        val settings = Settings(file)
        assertFalse(settings.alwaysDirectPlay)
        assertEquals(8, settings.bitratesLimit)
        assertEquals(false to 8_000_000L, start(file))
        assertEquals("8 Mbit/s", label(file))
        // Live TV starts with the same two values.
        assertEquals(false to 8L, livePlayerPrefs(settings, nextAutomatic = false).let { it.directPlay to it.bitrateLimit })
    }

    @Test fun originalAfterALimitOf1111IsUnlimitedAgain() {
        val file = File("immerDirectPlay" to "0", "bitratenGrenze" to "8")
        assertEquals("8 Mbit/s", label(file))
        choose(file, "Original")
        assertEquals("Original", label(file))
        assertEquals(true to unlimited, start(file))
    }

    @Test fun nothingChosenIsOriginal() {
        assertEquals("Original", label(File()))
        assertEquals(true to unlimited, start(File()))
    }

    /** A test version kept the choice per server; it never applied, so it neither shows nor starts now, and stays where it is. */
    @Test fun anOldValuePerServerChangesNeitherTheRowNorTheStart() {
        val file = File("immerDirectPlay|$server" to "0", "bitratenGrenze|$server" to "4")
        assertEquals("Original", label(file))
        assertEquals(true to unlimited, start(file))
        choose(file, "20 Mbit/s")
        assertEquals("20 Mbit/s", label(file))
        assertEquals(false to 20_000_000L, start(file))
        assertEquals("0", file.map["immerDirectPlay|$server"])
        assertEquals("4", file.map["bitratenGrenze|$server"])
    }

    /** The areas on the left name the quality too: from the same model as the page. */
    @Test fun theAreaOnTheLeftNamesTheSameQuality() {
        val file = File("immerDirectPlay|$server" to "0", "bitratenGrenze|$server" to "4", "immerDirectPlay" to "0", "bitratenGrenze" to "8")
        assertEquals("8 Mbit/s", tvPlaybackValue(page(vm(file, PageId.PLAYBACK), PageId.PROFILE)))
    }

    /** The limit for mobile data is no row of the TV. */
    @Test fun theTvHasNoRowForMobileData() {
        val rows = page(vm(File(), PageId.PLAYBACK), PageId.PLAYBACK).sections.flatMap { it.rows }
        assertTrue(rows.filter { it.key == "bitratenGrenzeMobil" }.none { it.showsOn.tv })
    }

    @Test fun homeRowsAndHiddenLibrariesStayPerServer() {
        for (page in PageId.entries) assertEquals(page.name, page == PageId.PLAYBACK, tvPageForEveryServer(page))
        val file = File()
        val home = vm(file, PageId.HOME, listOf(SettingsLibrary("l1", "Filme", "movies"), SettingsLibrary("l2", "Serien", "tvshows")))
        val rows = page(home, PageId.HOME).sections.flatMap { it.rows }.firstNotNullOf { it.control as? SettingsRowControl.Reorder }.items
        home.send(SettingsIntent.Home(SettingsHomeEdit.Shift(rows[0].id, 1)))
        home.send(SettingsIntent.SetLibrary("l1", false))
        assertTrue(file.map.keys.toString(), "startReihenfolge|$server" in file.map)
        assertTrue(file.map.keys.toString(), "bibliothekenAus|$server" in file.map)
        assertFalse("startReihenfolge" in file.map || "bibliothekenAus" in file.map)
    }

    private fun switch(vm: SettingsVm, id: PageId, key: String) =
        page(vm, id).sections.flatMap { it.rows }.firstOrNull { it.key == key }?.let { (it.control as SettingsRowControl.Switch).on }

    /** Until something is chosen here the row says what the player does: the account's own setting, then on. */
    @Test fun nextEpisodeShowsTheAccountsChoiceUntilOneIsMadeHere() {
        fun shown(file: File, account: Boolean?) = switch(vm(file, PageId.PLAYBACK, accountNext = account), PageId.PLAYBACK, "naechsteAuto")
        for ((stored, account) in listOf("" to false, "" to true, "" to null, "1" to false, "0" to true)) {
            val file = if (stored.isEmpty()) File() else File("naechsteAuto" to stored)
            val settings = Settings(file).also { it.nextAutomaticAccount = when (account) { true -> "1"; false -> "0"; null -> "" } }
            assertEquals(account, settings.nextAutomaticOfAccount)
            assertEquals("stored '$stored', account $account", settings.nextAutomatic, shown(file, account))
        }
        val file = File()
        vm(file, PageId.PLAYBACK, accountNext = false).send(SettingsIntent.SetSwitch("naechsteAuto", true))
        assertEquals(true, shown(file, false))
        assertTrue(Settings(file).nextAutomatic)
    }

    /** "Gesehen von" is there with the plugin, so a choice made in 1.1.1.1 can be taken back. */
    @Test fun seenByIsARowWhereTheServerHasThePlugin() {
        val file = File("gesehenVonAn" to "0")
        assertEquals(null, switch(vm(file, PageId.TILES), PageId.TILES, "gesehenVonAn"))
        val vm = vm(file, PageId.TILES, watchers = true)
        assertEquals(false, switch(vm, PageId.TILES, "gesehenVonAn"))
        vm.send(SettingsIntent.SetSwitch("gesehenVonAn", true))
        assertTrue(Settings(file).watchersShow)
    }
}
