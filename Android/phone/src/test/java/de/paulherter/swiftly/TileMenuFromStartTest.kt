package de.paulherter.swiftly

import android.app.Application
import android.content.Context
import android.content.pm.PackageManager
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** "Von vorn" in the menu of a held tile: the real list of entries, on the phone and on the television, and where it starts. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class TileMenuFromStartTest {
    private fun Any.put(field: String, value: Any) = javaClass.getDeclaredField(field).apply { isAccessible = true }.set(this, value)

    /** The app without `onCreate`; the list only asks it for the settings and the devices in reach. */
    private fun app(tv: Boolean): SwiftlyApplication {
        de.paulherter.swiftly.shared.Texts.put("language", "de")
        val context = RuntimeEnvironment.getApplication()
        shadowOf(context.packageManager).setSystemFeature(PackageManager.FEATURE_LEANBACK, tv)
        val app = SwiftlyApplication()
        android.content.ContextWrapper::class.java.getDeclaredMethod("attachBaseContext", Context::class.java)
            .apply { isAccessible = true }.invoke(app, context)
        app.put("settings", Settings(Store(context)))
        app.settings.watchlist = false
        assertEquals(tv, app.isTv)
        return app
    }

    private fun tile(type: String, at: Double? = 1200.0, continues: Boolean = false, inPlayer: Boolean = false) =
        TileMenuRequest("t1", "Titel", type, null, false, null, continueWatching = continues, resumeSeconds = at, runtimeSeconds = 5400.0,
                        inPlayer = inPlayer, watchKnown = true)

    private fun words(tv: Boolean, w: TileMenuRequest) = tileMenuEntries(app(tv), w).map { it.second }

    @Test fun aBegunFilmOrEpisodeOffersItRightUnderResume() {
        for (tv in listOf(false, true)) for (type in listOf("Movie", "Episode")) {
            assertEquals("$type tv=$tv", listOf("Fortsetzen", "Von vorn", "Als gesehen markieren"), words(tv, tile(type)).take(3))
            assertEquals("$type tv=$tv, Weiterschauen", listOf("Fortsetzen", "Von vorn", "Zur Übersicht"), words(tv, tile(type, continues = true)).take(3))
        }
    }

    @Test fun nothingBegunASeriesAndThePlayerDoNot() {
        for (tv in listOf(false, true)) for (w in listOf(tile("Movie", at = null), tile("Episode", at = null), tile("Series"), tile("Episode", inPlayer = true)))
            assertFalse("${w.type} tv=$tv", "Von vorn" in words(tv, w))
    }

    @Test fun itStartsAtZeroWhateverTheServerRemembers() {
        assertEquals(0.0, tileStart(fromStart = true, remembered = 1200.0)!!, 0.0)
        assertEquals(1200.0, tileStart(fromStart = false, remembered = 1200.0)!!, 0.0)
        assertEquals(null, tileStart(fromStart = false, remembered = null))
        val menu = source("TileMenu.kt")
        assertTrue("\"abspielen\", MORE_FROM_START ->" in menu)
        assertTrue("continueWatchingAsking(app, id, fromStart = was == MORE_FROM_START)" in menu)
        assertTrue("playDefault(app, id, tileStart(fromStart, loaded.resumeFrom), loaded.head)" in source("StartPage.kt"))
    }

    /** A tile only offers it when its page hands over the place: the season's episodes and the grids, on the phone and on the television. */
    @Test fun thePagesHandOverThePlace() {
        val k = GridTile("t1", "Titel", "Movie", null, null, 0.2, null, 0, runTimeTicks = 54_000_000_000, positionTicks = 12_000_000_000)
        assertEquals(1200.0, k.positionSeconds!!, 0.0)
        assertEquals(5400.0, k.runtimeSeconds!!, 0.0)
        assertTrue("positionTicks = t.facts.positionTicks" in source("LibraryVmBridge.kt"))
        for (page in listOf("SeriesPage.kt", "tv/TvSeries.kt")) assertTrue(page, "resumeSeconds = f.since" in source(page))
        for (page in listOf("LibraryPage.kt", "tv/TvPages.kt"))
            assertTrue(page, "resumeSeconds = k.positionSeconds, runtimeSeconds = k.runtimeSeconds" in source(page))
    }

    private fun source(name: String) = File("src/main/java/de/paulherter/swiftly/$name").readText()
}
