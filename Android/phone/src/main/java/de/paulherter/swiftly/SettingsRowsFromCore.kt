package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.SettingsControl
import de.paulherter.swiftly.rustcore.SettingsFacts
import de.paulherter.swiftly.rustcore.SettingsPlatform
import de.paulherter.swiftly.rustcore.SettingsRow
import de.paulherter.swiftly.rustcore.SettingsSections
import de.paulherter.swiftly.rustcore.host.AndroidSettingsStore
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.shared.Texts

/**
 * **The "Darstellung" rows that the core owns** (new arrivals, "Wiederholungen", "Ausblenden nach"): wording, second
 * line and picker come from `SettingsVm.sections()`, as on iPhone, iPad and Apple TV (`SettingsRowsFeed`). The page only
 * writes the values (through `Settings`, which also syncs); it carries no copy of the text, the day levels or their labels.
 */
class StartRowsFromCore(
    val separate: SettingsRow?,
    val oneRow: SettingsRow?,
    val rewatch: SettingsRow?,
    val maxDays: SettingsRow?,
) {
    /** The picker of a choice row: the core's options and the selected value. */
    class Picker(val title: String, val value: String, val entries: List<Choice>, val selected: String)

    fun picker(row: SettingsRow?): Picker? {
        val choice = row?.control as? SettingsControl.Choice ?: return null
        return Picker(row.title, choice.shown, choice.options.map { Choice(it.value, it.label) }, choice.selected)
    }

    fun on(row: SettingsRow?): Boolean = (row?.control as? SettingsControl.Switch)?.on ?: false

    companion object {
        fun read(sections: SettingsSections): StartRowsFromCore {
            val rows = sections.sections.flatMap { it.rows }.associateBy { it.key }
            return StartRowsFromCore(rows["neuGetrennt"], rows["weiterschauenEineReihe"], rows["naechsteWiederschauen"], rows["naechsteMaxTage"])
        }

        /** The rows for the current stored values; `null` when the core did not start (the rows are then left out, no fallback text). */
        fun of(app: SwiftlyApplication): StartRowsFromCore? = runCatching {
            val prefs = SharedStringPrefs(app.getSharedPreferences("swiftly", android.content.Context.MODE_PRIVATE))
            val facts = SettingsFacts(
                platform = if (app.isTv) SettingsPlatform.TV else SettingsPlatform.PHONE, seerr = false, settingsSync = true,
                downloads = false, server = "", serverName = null, serverVersion = null, canConvert = false, watchersPlugin = false, landscapeLockPossible = false,
                seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
                accountNextAuto = null, libraries = emptyList(),
            )
            read(app.rk.core().settingsVmNative(AndroidSettingsStore(prefs), Texts.language, facts).sections())
        }.getOrNull()
    }
}
