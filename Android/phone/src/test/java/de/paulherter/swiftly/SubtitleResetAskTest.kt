package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** SP-083: "Zurücksetzen" on the subtitle look page asks first. */
class SubtitleResetAskTest {
    @Test fun nothingIsResetBeforeTheYes() {
        var resets = 0
        val yes = subtitleResetEntries { resets++ }.single()
        assertEquals(0, resets)
        assertEquals("Zurücksetzen", yes.title)
        assertTrue(yes.destructive)
        yes.action()
        assertEquals(1, resets)
    }
}
