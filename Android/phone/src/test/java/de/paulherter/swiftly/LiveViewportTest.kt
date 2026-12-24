package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Which rows the core is told to fetch programmes for while a long channel list scrolls. */
class LiveViewportTest {
    private val order = (0 until 200).map { "c$it" }

    @Test fun rowsFarDownAreToldAsTheyAre() {
        val port = LiveViewport.of((156..164).map { "c$it" }, order)!!
        assertEquals(156, port.first)
        assertEquals(true, 160 in port.first until port.first + port.count)
        assertEquals(9 + LiveViewport.AHEAD, port.count)
    }

    @Test fun theLastRowsNeverReachPastTheList() {
        assertEquals(LiveViewport(195, 5), LiveViewport.of((195..199).map { "c$it" }, order))
    }

    /** Favourites stand on top of the list but keep their own place in the core's order. */
    @Test fun aFavouritesSectionDoesNotShiftTheRows() {
        assertEquals(LiveViewport(0, 131 + LiveViewport.AHEAD), LiveViewport.of(listOf("c130", "c0", "c1"), order))
    }

    @Test fun nothingOnScreenTellsNothing() {
        assertNull(LiveViewport.of(emptyList(), order))
        assertNull(LiveViewport.of(listOf("gone"), order))
    }
}
