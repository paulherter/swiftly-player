package de.paulherter.swiftly.support

import java.util.Calendar
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SeasonReturnTest {
    private val seasons = SeasonReturn(mapOf("winter" to true, "halloween" to true, "original" to false, "gift" to false))
    private val ordinary = """{"icon":false,"look":"original"}"""
    private val winter = """{"look":"winter"}"""
    private val halloween = """{"look":"halloween"}"""

    private fun day(month: Int, date: Int) = Calendar.getInstance().apply {
        clear()
        set(2027, month - 1, date, 12, 0)
    }.timeInMillis

    @Test fun onlyEnteringFromAnOrdinarySelectionSavesTheReturnChoice() {
        assertEquals(SeasonReturn.Change.Enter, seasons.change(ordinary, winter))
        assertEquals(SeasonReturn.Change.None, seasons.change(winter, """{"icon":false,"look":"winter"}"""))
        assertEquals(SeasonReturn.Change.None, seasons.change(winter, halloween))
        assertEquals(SeasonReturn.Change.Leave, seasons.change(halloween, ordinary))
    }

    @Test fun aColdStartAfterTheLastDayRestoresIconPreferenceToo() {
        assertNull(seasons.restore(winter, day(12, 24)) { error("still active") })
        assertNull(seasons.restore(winter, day(1, 15)) { error("inclusive") })
        assertEquals(ordinary, seasons.restore(winter, day(1, 16)) { ordinary })
        assertNull(seasons.restore(halloween, day(11, 2)) { error("inclusive") })
        assertEquals(ordinary, seasons.restore(halloween, day(11, 3)) { ordinary })
    }

    @Test fun oldMissingOrSeasonalReturnsFallBackAndOrdinaryGiftsAreUntouched() {
        for (prior in listOf(null, "broken", halloween, """{"look":"removed"}""")) {
            assertEquals("""{"look":"original"}""", seasons.restore(winter, day(6, 1)) { prior })
        }
        assertNull(seasons.restore("""{"look":"gift"}""", day(6, 1)) { error("ordinary gift") })
    }
}
