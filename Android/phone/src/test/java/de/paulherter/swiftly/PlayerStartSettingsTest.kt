package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.PlayerIntent
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuLevel
import de.paulherter.swiftly.rustcore.PlayerPictureMode
import de.paulherter.swiftly.rustcore.PlayerPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What the player gets when it starts comes from the settings, never from a fixed value. */
class PlayerStartSettingsTest {
    private class MapBacking(vararg values: Pair<String, String>) : SettingsBacking {
        val map = hashMapOf(*values)
        override fun rememberValue(key: String) = map[key]
        override fun remember(key: String, value: String) { map[key] = value }
    }

    @Test fun theLivePlayerGetsEverySetting() {
        val settings = Settings(MapBacking("zurueckSek" to "15", "vorSek" to "30", "introAbspannAuto" to "1", "immerDirectPlay" to "0", "bitratenGrenze" to "8"))
        settings.convertAllowedAccount = "0"
        assertEquals(
            PlayerPrefs(backSeconds = 15, forwardSeconds = 30, autoSkip = true, nextAutomatic = true, networkFavorable = false,
                directPlay = false, bitrateLimit = 8, convertAllowed = false),
            livePlayerPrefs(settings, nextAutomatic = true))
    }

    @Test fun untouchedSettingsGiveTheDefaults() {
        assertEquals(
            PlayerPrefs(backSeconds = 10, forwardSeconds = 10, autoSkip = false, nextAutomatic = false, networkFavorable = false,
                directPlay = true, bitrateLimit = 0, convertAllowed = true),
            livePlayerPrefs(Settings(MapBacking()), nextAutomatic = false))
    }

    @Test fun aQualityChoiceNeverReachesTheCoreOfAChannel() {
        assertFalse(liveCarriesOut(PlayerMenuAction.Player(PlayerIntent.Quality(8))))
        assertFalse(liveCarriesOut(PlayerMenuAction.Player(PlayerIntent.Quality(null))))
        assertTrue(liveCarriesOut(PlayerMenuAction.Player(PlayerIntent.Fill(true))))
        assertTrue(liveCarriesOut(PlayerMenuAction.Open(PlayerMenuLevel.Quality)))
        assertTrue(liveCarriesOut(PlayerMenuAction.TechBadge(true)))
    }

    @Test fun theRememberedPictureFormatDecides() {
        assertEquals(PlayerPictureMode.FILL, pictureMode("fill", null))
        assertEquals(PlayerPictureMode.ORIGINAL, pictureMode("original", "1"))
        assertEquals(PlayerPictureMode.ZOOM, pictureMode("zoom", "1"))
        assertEquals(PlayerPictureMode.FILL, pictureMode(null, "1"))
        assertEquals(PlayerPictureMode.ORIGINAL, pictureMode(null, null))
        for (mode in PlayerPictureMode.entries) assertEquals(mode, pictureMode(pictureWord(mode), null))
    }

    /** Phone and TV build the live player from the one place, and a film starts in the remembered picture format. */
    @Test fun phoneAndTvUseTheOnePlace() {
        val dir = java.io.File("src/main/java/de/paulherter/swiftly")
        for (file in listOf("LiveStore.kt", "tv/TvLive.kt")) {
            val source = java.io.File(dir, file).readText()
            assertTrue(file, source.contains("livePlayerPrefs(app.settings)"))
            assertFalse(file, Regex("[^e]PlayerPrefs\\(").containsMatchIn(source))
        }
        assertTrue(java.io.File(dir, "PlayerPage.kt").readText().contains("init { player.pictureSet(picture) }"))
        assertTrue(java.io.File(dir, "PlayerMenus.kt").readText().contains("PlayerIntent.Picture -> mediaWork.pictureSet(i.mode)"))
    }

    @Test fun multichannelSoundFollowsTheSettingInLive() {
        assertFalse(liveMultichannel(Settings(MapBacking())))
        assertTrue(liveMultichannel(Settings(MapBacking("mehrkanalTon" to "1"))))
        val dir = java.io.File("src/main/java/de/paulherter/swiftly")
        assertTrue(java.io.File(dir, "LiveStore.kt").readText().contains("multichannel = liveMultichannel(app.settings)"))
        assertTrue(java.io.File(dir, "tv/TvLive.kt").readText().contains("TvLiveEngine(app) { liveMultichannel(app.settings) }"))
        assertTrue(java.io.File(dir, "tv/TvLiveEngine.kt").readText().contains("stereoDownmix = !multichannelBuilt"))
    }

    /** A channel lists no speed: the sheet opens on its first row instead of on choices without a row (and, on TV, without focus). */
    @Test fun theSettingsSheetOpensOnTheFirstRow() {
        val open = { level: PlayerMenuLevel -> PlayerMenuAction.Open(level) }
        assertEquals(PlayerMenuLevel.Sleep, firstPick(listOf(open(PlayerMenuLevel.Sleep), open(PlayerMenuLevel.Picture))))
        assertEquals(PlayerMenuLevel.Speed, firstPick(listOf(open(PlayerMenuLevel.Speed), open(PlayerMenuLevel.Sleep))))
        assertEquals(PlayerMenuLevel.Picture, firstPick(listOf(PlayerMenuAction.StartTogether, open(PlayerMenuLevel.Picture))))
    }
}
