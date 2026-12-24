package de.paulherter.swiftly

import de.paulherter.swiftly.tv.channelNumberOrder
import org.junit.Assert.assertEquals
import org.junit.Test

/** The order of "Sender bearbeiten" on the TV: by channel number, the way people count. */
class ChannelNumberOrderTest {
    private fun sorted(vararg numbers: String) = numbers.toList().sortedWith(channelNumberOrder)

    @Test fun numbersCountUpInsteadOfSpellingUp() = assertEquals(listOf("1", "2", "9", "10", "100"), sorted("100", "10", "9", "2", "1"))

    @Test fun subchannelsStayBehindTheirChannel() = assertEquals(listOf("5", "5.1", "5.2", "5.10", "6"), sorted("5.10", "6", "5.2", "5", "5.1"))

    @Test fun aMissingNumberComesFirstAndLettersBreakNothing() = assertEquals(listOf("", "7", "7a", "HD1"), sorted("HD1", "7a", "", "7"))
}
