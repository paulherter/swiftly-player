package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.SettingsRowControl
import de.paulherter.swiftly.rustcore.SettingsShowsOn
import de.paulherter.swiftly.rustcore.SettingsTreeRow
import org.junit.Assert.assertEquals
import org.junit.Test

/** A step from the area list into an area lands on its first row that can hold the focus. */
class TvProfileEntryRowTest {
    private fun row(key: String, control: SettingsRowControl) =
        SettingsTreeRow(key, key, key, null, null, control, true, SettingsShowsOn(true, true, true, true), false)

    @Test fun aStepInLandsOnTheFirstRowThatHoldsTheFocus() {
        val switch = row("einstellungenSync", SettingsRowControl.Switch(true))
        val shown = row("version", SettingsRowControl.Info("1"))
        assertEquals(0, tvEntryRow(listOf(row("serverInfo", SettingsRowControl.Info("")), switch)))
        assertEquals(1, tvEntryRow(listOf(shown, switch)))
        assertEquals(-1, tvEntryRow(listOf(shown)))
    }
}
