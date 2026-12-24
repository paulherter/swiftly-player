package de.paulherter.swiftly.tv

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Names under the cast pictures: up to two lines, broken by words, as on the Apple TV. One letter is one unit wide here. */
class TvCastNameTest {
    private fun fit(name: String, width: Int = 9) = wordFit(name, 2, width.toFloat()) { it.length.toFloat() }

    @Test fun aShortNameStaysOnOneLine() = assertEquals("Tom Hall", fit("Tom Hall"))

    @Test fun aNameTooWideForOneLineTakesTwo() = assertEquals("Natalie\nPortman", fit("Natalie Portman"))

    @Test fun aSecondLineThatDoesNotFitEndsAfterAWholeWord() = assertEquals("Catherine\nZeta…", fit("Catherine Zeta Jones Smith"))

    @Test fun aDoubleNameBreaksAtItsHyphen() = assertEquals("Anna\u2011\nKatharina", fit("Anna-Katharina"))

    @Test fun aWordWiderThanTheColumnIsLeftToTheTextSystem() = assertNull(fit("Wolfeschlegelstein"))

    @Test fun anEmptyNameIsLeftAlone() = assertNull(fit(""))
}
