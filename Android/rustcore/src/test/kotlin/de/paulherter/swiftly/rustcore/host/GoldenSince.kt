package de.paulherter.swiftly.rustcore.host

import org.json.JSONArray
import org.json.JSONObject

/**
 * **What the core (or the fixture server) answers differently on purpose since the goldens were recorded**, one entry per value: case, path,
 * recorded value, value now, and the commit that changed it. [old] puts the new value into the recorded answer; everything around it is
 * compared as before. An entry must find exactly its recorded value, else the test fails, so a stale entry cannot hide anything.
 * Every case here was red with the same difference on bfb2acd6a, before the Android branch was merged.
 */
object GoldenSince {
    private object Gone { override fun toString() = "<gone>" }
    private class Change(val path: List<Any>, val was: String, val now: Any)

    private fun at(vararg path: Any, was: Any?, now: Any) = Change(path.toList(), canon(was), now)
    /** One text whatever the key order. */
    private fun canon(x: Any?): String = when (x) {
        null -> "<missing>"
        is JSONObject -> x.keys().asSequence().sorted().joinToString(",", "{", "}") { it + ":" + canon(x.get(it)) }
        is JSONArray -> (0 until x.length()).joinToString(",", "[", "]") { canon(x.get(it)) }
        is Number -> x.toDouble().toString()
        else -> x.toString()
    }

    // The fixture's episodes carry an outro (5297abae5) that ends with the file (da56015a3): two more marks on the seek bar, one more section.
    private val marks = JSONArray("[2,5]") to JSONArray("[2,5,8,12]")
    // Every film and episode of the fixture has a German SRT (42b0f2196).
    private val subtitles = listOf(at("datei", "hatUntertitel", was = false, now = true), at("datei", "untertitel", was = "None", now = "German"))
    private val techSubtitleRow = JSONObject("""{"kopf":false,"text":"SRT · German","art":"","schluessel":"Untertitel"}""")
    // One season is counted in the season line, never named on its own (9a3bd5ddf).
    private val noSeasonLine = listOf(at("staffelzeile", was = "Staffel 1", now = Gone))
    // The English text has a singular (551823995).
    private fun oneSeason(row: Int, year: Int) = listOf(at(row, "unterzeile", was = "Series · $year · 1 seasons", now = "Series · $year · 1 season"))

    private fun changes(name: String, url: String): List<Change> = when (name) {
        "pl-open-e1", "pl-open-e2", "pl-run-open", "slab-lookup-offline" -> listOf(at("marken", was = marks.first, now = marks.second))
        "pl-run-switch", "pl-run-switch-none", "pl-run-quality" -> listOf(at("spielplan", "marken", was = marks.first, now = marks.second))
        "dl-sections" -> listOf(at(1, was = null, now = JSONObject("""{"Type":"Outro","StartTicks":80000000,"EndTicks":120000000}""")))
        "title-m0", "title-m1", "title-series" -> subtitles
        "series-s1", "series-from-episode", "plex-series", "plex-series-from-episode" -> noSeasonLine
        "search-nord", "search-series", "search-padded" -> oneSeason(1, 2020)
        "plex-search" -> oneSeason(3, 2019)
        // A series tile counts its seasons, not "new episodes" (93272974f).
        "home-disconnected" -> listOf(at("reihen", 2, "kacheln", 0, "unterzeile", was = "1 new episode", now = "1 season"))
        // The fixture answers /Genres (9c3707515).
        "genres" -> listOf(at(0, was = null, now = "Drama"), at(1, was = null, now = "Krimi"), at(2, was = null, now = "Komödie"))
        // An extra is the core's poster tile: primary picture and year line, no runtime (d943b99d8).
        "title-field-m0" -> listOf(at("extras", 0, "laufzeit", was = "10 min", now = Gone),
            at("extras", 0, "bild", was = "$url/Items/x1/Images/Backdrop?tag=bx1&maxWidth=600&quality=90&ApiKey=fixture-token",
                now = "$url/Items/x1/Images/Primary?tag=px1&maxHeight=480&quality=90&ApiKey=fixture-token"))
        else -> emptyList()
    }

    /** Wording changed on purpose (recorded, now), for every place of a case that has it. Each must be in the recorded answer. */
    private fun wording(name: String): List<Pair<String, String>> = when (name) {
        // The English unit is written "Mbps" (32879058d8, 95d4812721).
        "dl-qualities", "dl-badge-720", "pl-tech-g1b", "pl-tech-measure-g1b", "plpx-tech" -> listOf("Mbit/s" to "Mbps")
        // One unit text for the progress and the size beside it (175ffa194c, F-312).
        "dl-progress-kb" -> listOf("231 KB" to "231 kB")
        // English writes hours one way (f22c9f689d).
        "plex-home-default", "plex-home-genres" -> listOf("1 hr 20 min left" to "1 h 20 min left")
        // Log lines are English (a502d32b2f).
        "pl-run-log" -> listOf(
            "Spuren: Ton Datei · Untertitel off · Vorgaben —/— · Zuordnung Ton [] Untertitel [] · Kennungen []" to
                "Spuren: audio Datei · subtitle off · defaults —/— · matched audio [] subtitle [] · ids []",
            "sofort: Pause bei 10 s" to "sofort: Pause at 10 s", "sofort: weiter bei 10 s" to "sofort: weiter at 10 s")
        "pl-run-log2" -> listOf("Qualität switched → e2 bei 3 s" to "quality switched → e2 at 3 s")
        else -> emptyList()
    }

    /** The recorded answer [text] of case [name] with the named changes put in. */
    fun old(name: String, text: String, url: String): String = values(name, worded(name, text), url)

    private fun worded(name: String, text: String): String {
        val list = wording(name)
        if (list.isEmpty()) return text
        return list.fold(text.replace("\\/", "/")) { t, (was, now) ->
            check(was in t) { "$name: the recorded answer has no \"$was\"" }
            t.replace(was, now)
        }
    }

    private fun values(name: String, text: String, url: String): String {
        val tech = name in setOf("pl-tech-m0", "pl-tech-measure-m0", "pl-tech-e1", "pl-tech-measure-e1")
        val list = changes(name, url)
        if (list.isEmpty() && !tech) return text
        val t = text.trim().replace("\\/", "/")
        val root: Any = if (t.startsWith("[")) JSONArray(t) else JSONObject(t)
        for (c in list) put(name, root, c.path, c)
        if (!tech) return root.toString()
        // The new row stands between "Ton" and "Datei".
        val rows = root as JSONArray
        val at = (0 until rows.length()).indexOfFirst { rows.getJSONObject(it).optString("schluessel") == "Datei" }
        check(at == 3 && (0 until rows.length()).none { rows.getJSONObject(it).optString("schluessel") == "Untertitel" }) { "$name: the recorded rows are not the expected ones" }
        return JSONArray((0 until at).map { rows.get(it) } + techSubtitleRow + (at until rows.length()).map { rows.get(it) }).toString()
    }

    private fun put(name: String, node: Any, path: List<Any>, c: Change) {
        val key = path.first()
        val have = when (node) { is JSONObject -> node.opt(key as String); is JSONArray -> node.opt(key as Int); else -> error("$name: nothing at ${c.path}") }
        if (path.size > 1) {
            // The plan of a switch travels as a string inside the answer.
            if (have is String && have.startsWith("{")) { val inner = JSONObject(have); put(name, inner, path.drop(1), c); (node as JSONObject).put(key as String, inner.toString()) }
            else put(name, checkNotNull(have) { "$name: nothing at ${c.path}" }, path.drop(1), c)
            return
        }
        check(canon(have) == c.was) { "$name: recorded ${c.path} is ${canon(have)}, not ${c.was}" }
        when {
            c.now === Gone -> (node as JSONObject).remove(key as String)
            node is JSONObject -> node.put(key as String, c.now)
            else -> (node as JSONArray).put(key as Int, c.now)
        }
    }

    /** The memory of hand-picked tracks is kept per account and title, no longer per title alone (2204dddf5, 72a354481): the one key of the recorded memory. */
    fun trackMemory(memory: JSONObject, account: String): JSONObject {
        check(memory.keys().asSequence().toList() == listOf("g1")) { "the recorded memory holds ${memory.keys().asSequence().toList()}, not g1 alone" }
        return JSONObject().put("$account|g1", memory.get("g1"))
    }
}
