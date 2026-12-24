package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AlphabetEntry
import de.paulherter.swiftly.rustcore.AlphabetPart
import de.paulherter.swiftly.rustcore.Sorting
import org.junit.Assert.assertEquals
import org.junit.Assert.fail
import org.junit.Test

/** The letter strip stands complete or not at all: never the few letters of the first page. */
class StripLettersTest {
    private fun part(vararg keys: String) =
        AlphabetPart(keys.mapIndexed { i, k -> AlphabetEntry(k, (i * 10).toULong(), k, false) }, 100uL, Sorting.NAME, false, keys.size > 1)

    @Test fun theKnownStripStandsAtOnce() {
        val letters = stripLetters(part("A", "M", "Z"), answered = false) { fail("asked the loaded titles"); part() }
        assertEquals(listOf(LetterEntry("A", 0), LetterEntry("M", 10), LetterEntry("Z", 20)), letters)
    }

    @Test fun theFirstPageAloneShowsNoStrip() {
        assertEquals(emptyList<LetterEntry>(), stripLetters(null, answered = false) { part("A", "B") })
    }

    @Test fun afterARefusedFetchTheLoadedTitlesServe() {
        assertEquals(listOf("A", "B"), stripLetters(null, answered = true) { part("A", "B") }.map { it.letter })
    }
}
