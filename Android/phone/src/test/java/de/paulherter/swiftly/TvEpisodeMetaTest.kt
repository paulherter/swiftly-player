package de.paulherter.swiftly

import de.paulherter.swiftly.tv.tvEpisodeMetaLine
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/**
 * r12-r9: the TV player header read "S1 · F4 · S1 • E4 • Name" (a literal German "F" plus the core's context line, which already
 * carries season and episode). It is the core's one season/episode line plus the episode's name, nothing else.
 * The line is joined by [tvEpisodeMetaLine]; the text itself (`translated("S%lld · F%lld")`) needs the app's texts table.
 */
class TvEpisodeMetaTest {
    @Test fun theHeaderIsTheSharedSeasonEpisodeLineAndTheName() {
        val line = tvEpisodeMetaLine("S1 · F4", "Lange Serie")
        assertEquals("S1 · F4 · Lange Serie", line)
        assertFalse(line, line.contains("•"))
        assertEquals(1, Regex("S1").findAll(line).count())
    }

    @Test fun anEmptyNameLeavesNoDanglingSeparator() {
        assertEquals("S2 · F11", tvEpisodeMetaLine("S2 · F11", ""))
    }
}
