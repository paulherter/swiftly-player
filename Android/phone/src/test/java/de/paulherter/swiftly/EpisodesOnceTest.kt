package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** #62: a series whose list names an episode twice opens; the TV strip would close the app on a key used twice. */
class EpisodesOnceTest {
    private fun episode(id: String, title: String) = """{"id":"$id","titel":"$title","unterzeile":null,"bild":null,"name":"$title","nummer":1,"laufzeitMin":24}"""

    @Test fun anEpisodeNamedTwiceStandsOnce() {
        val read = episodesRead("[${episode("a", "One")},${episode("b", "Two")},${episode("a", "One")}]")
        assertEquals(listOf("a", "b"), read.map { it.id })
    }
}
