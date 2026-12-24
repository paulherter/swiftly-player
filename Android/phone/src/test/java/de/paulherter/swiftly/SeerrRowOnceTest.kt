package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.SeerrTileCard
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** #91: Seerr lists a title twice; a lazy row throws on the second use of a key, so the TV app closed as soon as the row was drawn. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class SeerrRowOnceTest {
    @get:Rule val rule = createComposeRule()

    private fun card(tmdb: Long, art: String = "movie") = SeerrTileCard(art, tmdb, "Titel $tmdb", 2026, null, null, null, false, "")
    private val twice = listOf(card(1), card(2), card(1), card(1, "tv"))

    @Test fun aTitleListedTwiceStandsOnceAndTheOrderStays() {
        assertEquals(listOf("movie" to 1L, "movie" to 2L, "tv" to 1L), twice.eachOnce().map { it.art to it.tmdb })
    }

    @Test fun theRowDrawsAListWithATitleTwice() {
        rule.setContent { LazyRow { items(twice.eachOnce(), key = { it.key }) { Box(Modifier.size(20.dp).testTag("tile")) } } }
        rule.onAllNodesWithTag("tile").assertCountEquals(3)
    }

    /** Every Seerr row of the TV pages takes its titles through [eachOnce]; a new row that forgets it fails here. */
    @Test fun everySeerrRowOnTvUsesIt() {
        val dir = java.io.File("src/main/java/de/paulherter/swiftly/tv")
        for ((file, call) in mapOf("TvTitle.kt" to "list.eachOnce()",
                                   "TvSeerr.kt" to "i.similar.eachOnce()", "TvSearch.kt" to "rail.tiles.eachOnce()"))
            assertTrue("$file: $call", java.io.File(dir, file).readText().contains(call))
        // The series page has no Seerr row (Apple TV has none there either); one that comes back takes its titles once.
        val series = java.io.File(dir, "TvSeries.kt").readText()
        assertTrue("TvSeries.kt", !series.contains("SeerrTileCard") && !series.contains("seerrSimilar") || series.contains("seerrSimilar.eachOnce()"))
    }

    /** The same rows on phone and tablet, and Start's "Meine Anfragen" (two requests can belong to one series). */
    @Test fun everySeerrRowOnThePhoneUsesIt() {
        val dir = java.io.File("src/main/java/de/paulherter/swiftly")
        for ((file, call) in mapOf("TitlePage.kt" to "items(seerrSimilar.eachOnce()", "SearchPage.kt" to "items(st.seerr.eachOnce()",
                                   "StartSeerr.kt" to "items(h.rail.eachOnce()"))
            assertTrue("$file: $call", java.io.File(dir, file).readText().contains(call))
        assertFalse(java.io.File(dir, "StartSeerr.kt").readText().contains("items(h.rail,"))
    }
}
