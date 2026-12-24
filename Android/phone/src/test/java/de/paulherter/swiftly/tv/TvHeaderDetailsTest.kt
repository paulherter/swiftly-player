package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.TileDetails
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The TV header has its facts in the first frame (tvOS `HomePageModel.headerDetails`), and the server's answer still wins. */
class TvHeaderDetailsTest {
    private fun facts(id: String, line: String, stars: Double? = null, age: String? = null, logo: String? = null) =
        TileDetails(id = id, detailsLine = line, overview = null, rating = null, ageRating = age, remaining = null, episodeName = null, year = null,
                    runtimeSeconds = null, communityRating = stars, officialRating = null, resumeSeconds = null, logoImageTag = logo, parentLogoImageTag = null)

    @Test fun keptFactsShowAtOnceAndAreStillAskedFor() {
        val header = TvHeaderDetails().withKept(mapOf("a" to facts("a", "2015 · Drama")))
        assertEquals("2015 · Drama", header.shown["a"]?.detailsLine)
        assertEquals(listOf("a", "b"), header.toAsk(listOf("a", "b")))
    }

    @Test fun theServersAnswerReplacesKeptFactsAndIsNotAskedAgain() {
        val header = TvHeaderDetails().withKept(mapOf("a" to facts("a", "alt"))).withAnswer(mapOf("a" to facts("a", "neu")))
        assertEquals("neu", header.shown["a"]?.detailsLine)
        assertEquals(listOf("b"), header.toAsk(listOf("a", "b")))
    }

    @Test fun anUnansweredTitleKeepsItsFactsAndIsAskedAgain() {
        val header = TvHeaderDetails().withKept(mapOf("a" to facts("a", "alt"))).withAnswer(emptyMap())
        assertEquals("alt", header.shown["a"]?.detailsLine)
        assertEquals(listOf("a"), header.toAsk(listOf("a")))
    }

    @Test fun anEpisodeReadsTheKeptFactsOfItsSeries() {
        assertNull(seriesFactsOf(null) { _, _ -> null })
        assertEquals(TvSeriesFacts(8.1, "FSK 12", "s1/L", null), seriesFactsOf(facts("s1", "2022", 8.1, "FSK 12", "L")) { id, tag -> "$id/$tag" })
    }
}
