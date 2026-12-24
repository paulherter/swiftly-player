package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The row keys of the channel lists: a channel listed twice must not use a key twice. */
class UniqueRowKeysTest {
    @Test fun differentChannelsKeepTheirIds() = assertEquals(listOf("a", "b", "c"), uniqueRowKeys(listOf("a", "b", "c")))

    @Test fun aRepeatGetsItsOwnKeyAndTheFirstKeepsTheId() = assertEquals(listOf("a", "b", "a#2", "a#3"), uniqueRowKeys(listOf("a", "b", "a", "a")))

    @Test fun anIdThatLooksLikeARepeatIsNotUsedTwice() = assertEquals(listOf("a", "a#3", "a#2"), uniqueRowKeys(listOf("a", "a", "a#2")))

    /** The list with "Favoriten" on top: whichever row is on screen, the core hears the channel's own id. */
    @Test fun everyRowLeadsBackToItsChannel() {
        val keys = RowKeys(listOf("x", "x", "y", "y"), listOf("x", "x", "ay", "ay"))
        assertEquals(listOf("x", "x#2", "ay", "ay#2"), List(keys.size) { keys[it] })
        assertEquals(listOf("x", "x", "y", "y"), List(keys.size) { keys.channel(keys[it]) })
        assertNull(keys.channel("h-all"))
    }
}
