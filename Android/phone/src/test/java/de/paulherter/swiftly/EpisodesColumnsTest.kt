package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** One or two columns of episodes, and how wide the list gets: the same numbers as on the iPad. */
class EpisodesColumnsTest {
    @Test fun twoColumnsOnlyWithRoomForTheWords() {
        assertEquals(1, EpisodesColumnWidth.columns(839f, 1f))
        assertEquals(2, EpisodesColumnWidth.columns(840f, 1f))
    }

    @Test fun largerTextNeedsMoreRoomAndSmallerTextNoLess() {
        assertEquals(1, EpisodesColumnWidth.columns(1091f, 1.3f))
        assertEquals(2, EpisodesColumnWidth.columns(1093f, 1.3f))
        assertEquals(1, EpisodesColumnWidth.columns(839f, 0.85f))
    }

    @Test fun oneColumnIsForReadingAndTwoStopAtAThousand() {
        assertEquals(600f, EpisodesColumnWidth.list(600f, 1f), 0f)
        assertEquals(700f, EpisodesColumnWidth.list(800f, 1f), 0f)
        assertEquals(900f, EpisodesColumnWidth.list(900f, 1f), 0f)
        assertEquals(1000f, EpisodesColumnWidth.list(1400f, 1f), 0f)
        assertEquals(700f, EpisodesColumnWidth.list(1000f, 1.3f), 0f)
    }
}
