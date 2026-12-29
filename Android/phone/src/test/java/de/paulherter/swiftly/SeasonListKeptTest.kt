package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The server refused the season list (429): the core still answers the series, without seasons. The season button must stay (seen on a Pixel). */
class SeasonListKeptTest {
    private fun series(id: String, seasons: String, selected: String?) = seriesRead(
        """{"id":"$id","name":"Probe","knopftext":"Abspielen","staffeln":[$seasons],"darsteller":[]${selected?.let { ",\"gewaehlt\":\"$it\"" }.orEmpty()}}""")
    private val two = """{"id":"s1","name":"Staffel 1","nummer":1},{"id":"s2","name":"Probe in London","nummer":2}"""

    @Test fun anAnswerWithoutSeasonsKeepsTheKnownOnes() {
        val kept = series("a", "", null).keepingSeasons(series("a", two, "s2"))
        assertEquals(listOf("s1", "s2"), kept.seasons.map { it.id })
        assertEquals("s2", kept.selected)
    }

    @Test fun anAnswerWithSeasonsWins() {
        val new = series("a", """{"id":"s3","name":"Staffel 3","nummer":3}""", "s3").keepingSeasons(series("a", two, "s2"))
        assertEquals(listOf("s3"), new.seasons.map { it.id })
        assertEquals("s3", new.selected)
    }

    private fun raw(more: String) = seriesRead(
        """{"id":"a","name":"Probe","knopftext":"Abspielen","staffeln":[{"id":"s2","name":"Staffel 2","nummer":2}],"darsteller":[]$more}""")
    private val all = ""","staffelnPlayer":[$two]"""

    /** Season 1 holds no episode: the page leaves it out, the player offers it like the iPhone's. */
    @Test fun thePlayerOffersSeasonsWithoutEpisodesThePageDoesNot() {
        assertEquals(listOf("s2"), raw(all).seasons.map { it.id })
        assertEquals(listOf("s1", "s2"), raw(all).playerSeasons.map { it.id })
        assertEquals("the stored copy has no list for the player", listOf("s2"), raw("").playerSeasons.map { it.id })
    }

    @Test fun aRefusedListKeepsThePlayersToo() {
        val kept = raw(""","staffelnFehlen":true""").keepingSeasons(raw(all))
        assertEquals(listOf("s1", "s2"), kept.playerSeasons.map { it.id })
        assertTrue("the open layer asks again", kept.seasonsMissing)
    }

    @Test fun neverAnotherSeriesSeasons() {
        assertTrue(series("b", "", null).keepingSeasons(series("a", two, "s2")).seasons.isEmpty())
        assertTrue(series("b", "", null).keepingSeasons(null).seasons.isEmpty())
    }
}
