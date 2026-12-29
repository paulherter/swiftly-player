package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.LookCardPart
import de.paulherter.swiftly.rustcore.PageId
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.SettingsAddable
import de.paulherter.swiftly.rustcore.SettingsAppFactsNow
import de.paulherter.swiftly.rustcore.SettingsIntent
import de.paulherter.swiftly.rustcore.SettingsRowControl
import de.paulherter.swiftly.rustcore.SettingsVm
import de.paulherter.swiftly.rustcore.host.AndroidHttpClient
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.AndroidSettingsStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.tv.tvSettingsFacts
import java.io.File
import javax.crypto.spec.SecretKeySpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rows 1.1.1 had and phone and tablet lost while their stored values kept working: 5.1, pass-through, Dolby Vision 7 and the buffer. */
class AdvancedPlaybackRowsTest {
    private val folder = File("src/main/java/de/paulherter/swiftly")
    /** The one preference file the core's tree and the app's [Settings] share. */
    private class Prefs(vararg values: Pair<String, String>) : StringPrefs, SettingsBacking {
        val map = linkedMapOf(*values)
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun keys(): Set<String> = map.keys
        override fun rememberValue(key: String) = map[key]
        override fun remember(key: String, value: String) { map[key] = value }
    }
    private val core = Core(AndroidPlatform("Test", null) {}, AndroidSecretStore(Prefs(), GcmSealer { SecretKeySpec(ByteArray(32) { 9 }, "AES") }),
        AndroidKeyValueStore(Prefs()), AndroidHttpClient())
    private fun vm(prefs: Prefs): SettingsVm = core.settingsVmNative(AndroidSettingsStore(prefs), "de",
        tvSettingsFacts("https://media.example.de", true, "Server", "10.10.0", converts = true, seerrOn = false, watchers = false, accountNext = null))
    private fun row(vm: SettingsVm) = checkNotNull(vm.page(PageId.ADVANCED, core.settingsTreeInputNow(SettingsAppFactsNow(
        kind = ServerKind.JELLYFIN, liveTv = false, look = LookCardPart.NoLook, accountName = "tester", isAdministrator = false, hub = null, downloadsRunning = 0u,
        version = "1", supporter = false, cloudAvailable = false, addable = SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null,
        diskTotalBytes = 0L, newLayout = true, severalServers = false), "de"))).sections.flatMap { it.rows }.first { it.key == BUFFER_KEY }
    private fun shown(vm: SettingsVm) = row(vm).control as SettingsRowControl.Choice

    /** A level sent to the tree is the one the player reads (`Settings.bufferLevel`). */
    @Test fun theChosenLevelReachesThePlayer() {
        val prefs = Prefs(); val settings = Settings(prefs); val vm = vm(prefs)
        assertEquals("normal", settings.bufferLevel)
        vm.send(SettingsIntent.SetChoice(BUFFER_KEY, "schlecht"))
        settings.reloadAll()
        assertEquals("schlecht", settings.bufferLevel)
        assertEquals("schlecht", shown(vm).selected)
    }

    /**
     * The third level of 1.1.1, still stored, is named as itself and all three stand to choose from. That the Android build offers it from
     * the start is the core's (`very_bad_buffer_offered`, on only in a core built for Android; this one is built for the test machine).
     */
    @Test fun theStoredThirdLevelIsTheOneShown() {
        val now = shown(vm(Prefs(BUFFER_KEY to "sehrSchlecht")))
        assertEquals("sehrSchlecht" to "Sehr schlechte Verbindung", now.selected to now.shown)
        assertEquals(listOf("normal", "schlecht", "sehrSchlecht"), now.options.map { it.value })
    }

    /** The three rows stand on the page phone and tablet share, and write the setting the player reads. */
    @Test fun thePlaybackPageOffersSurroundAndDolbyVision() {
        val page = File(folder, "ProfilePage.kt").readText().substringAfter("fun PlaybackSettingsPage(").substringBefore("private val playbackKeys")
        for (write in listOf("e.multiChannelAudio = it", "e.passthrough = it", "e.dolbyVision7 = it")) assertTrue(write, write in page)
    }

    /** Both pages send the choice to the core's tree and offer the levels it names. */
    @Test fun bothServerPagesUseTheTreesRow() {
        val phone = File(folder, "ProfilePage.kt").readText().substringAfter("private fun ServerSyncWide(").substringBefore("fun GenreSelectionPage(")
        assertTrue("sent to the tree", "SettingsIntent.SetChoice(BUFFER_KEY, it)" in phone)
        assertTrue("the tree's levels", "choice.options.map" in phone)
        for (page in listOf(phone, File(folder, "tv/TvProfile.kt").readText())) assertFalse("written past the tree", "bufferLevel =" in page)
    }
}
