package de.paulherter.swiftly.support

import de.paulherter.swiftly.KernRules
import org.json.JSONObject

/** The same selection boundary as LookStore, for Android's JSON preferences. */
internal class SeasonReturn(private val seasonal: Map<String, Boolean>) {
    enum class Change { Enter, Leave, None }

    private fun id(selection: String) = JSONObject(selection).optString("look", "original")

    fun change(before: String, after: String): Change {
        val was = seasonal[id(before)] == true
        val now = seasonal[id(after)] == true
        return when {
            was == now -> Change.None
            now -> Change.Enter
            else -> Change.Leave
        }
    }

    fun restore(saved: String, nowMs: Long, previous: () -> String?): String? {
        val worn = id(saved)
        if (seasonal[worn] != true || KernRules.looksSeasonActive(worn, nowMs)) return null
        val before = KernRules.looksNormalize(previous().orEmpty())
        return if (seasonal[id(before)] == false) before else KernRules.looksSwitch("original")
    }
}
