package de.paulherter.swiftly.rustcore.host

import org.json.JSONArray
import org.json.JSONObject

/**
 * Structural comparison of two JSON documents, old facade answer against new adapter answer: same keys, same
 * order of arrays, equal strings and booleans, numbers equal within 1e-6 (the old side wrote Doubles from Swift, the
 * new one from Rust). Returns the first difference as a path, or `null` if they are the same.
 */
object JsonParity {
    /**
     * Fields the new core adds on top of the old facade answer, each only at the JSON path where it appears (array indices written as `[]`;
     * read from the real answers of a run, so a key at any other path still fails): screen state, list row identity, header block, season
     * arrow, season number, version default flag, Plex remaining time of a title page. Every key the old answer had is still compared.
     */
    private val additivePaths = setOf(
        "$.aehnliche[].row_key", "$.darsteller[].row_key", "$.extras[].row_key", "$.fassungen[].standard", "$.kopf",
        "$.reihen[].kacheln[].row_key", "$.reihen[].kennung", "$.restzeit", "$.idle", "$.tickMs", "$.staffeln[].nummer", "$.staffelpfeil",
        "$.stand.kopf", "$.stand.restzeit", "$.titel[].row_key", "$.zustand", "$[].kopf", "$[].row_key", "$[].titel[].row_key",
        // December: the hold-menu line of a tile (1319de705), the Continue Watching line, the runtime of a stream without a length
        // (dfd2deeee), the TMDB id and share link of a title page (f8fa7c449), the number of seasons (9a3bd5ddf).
        "$.aehnliche[].menuezeile", "$.titel[].menuezeile", "$[].menuezeile", "$[].titel[].menuezeile", "$.reihen[].kacheln[].menuezeile",
        "$.reihen[].kacheln[].weiterschauenzeile", "$.dauer", "$.tmdb", "$.teilenLink", "$.staffelzahl",
        // "Gesehen von": the episode counts and the core's finished text.
        "$[].watchedCount", "$[].totalCount", "$[].progressText",
    )

    fun diff(old: String, new: String): String? = diff(parse(old).also(::dropZeroMinutes), parse(new), "$")

    /** Like [diff], plus one named intended change applied to the old answer first (see [Changes]); a change that finds nothing to change fails. */
    fun diffWith(old: String, new: String, change: (Any) -> Unit): String? {
        val a = parse(old)
        try { change(a) } catch (e: IllegalStateException) { return e.message }
        dropZeroMinutes(a)
        return diff(a, parse(new), "$")
    }

    /**
     * Core commit a6fee2ef2e: a runtime under one minute stays out of every text line. The old answer wrote "0 min" in the lines of year and
     * runtime ("2015 · 0 min", "S1 · E1 · 0 min"), alone as `unterzeile` of an episode, or in the middle ("2024 · 0 min · Drama").
     */
    private val lineKeys = setOf("jahrLaufzeit", "angabenzeile", "nebenzeile", "unterzeile")
    private fun dropZeroMinutes(x: Any?) {
        if (x is JSONArray) for (i in 0 until x.length()) dropZeroMinutes(x.get(i))
        if (x !is JSONObject) return
        for (k in x.keys().asSequence().toList()) {
            val v = x.get(k)
            if (k == "laufzeitMin" && v is Number && v.toDouble() == 0.0) x.remove(k)
            else if (k in lineKeys && v is String) {
                if (v == "0 min") x.remove(k) else x.put(k, v.replace(" · 0 min", "").replace(Regex("""^0 min · """), ""))
            } else dropZeroMinutes(v)
        }
    }

    /** Intended changes of single cases, each citing its core commit; each fails when the old answer has nothing it would change. */
    object Changes {
        /** f91961e490: only the name order has an A-Z strip; the old answer carried a strip for year, rating and latest. */
        val noLetterStrip: (Any) -> Unit = { a ->
            val o = a as JSONObject
            check(o.optJSONArray("buchstaben")?.length() ?: 0 > 0) { "noLetterStrip: the old answer has no letter strip to drop" }
            o.put("buchstaben", JSONArray())
        }
        /**
         * One case where the new core answers differently on purpose: each triple is (key, what the old answer carried, what the core answers now),
         * read from a real core run. The old answer must carry exactly that old value (so a rule that no longer bites fails), and only these keys change.
         */
        fun fields(vararg changes: Triple<String, Any, Any>): (Any) -> Unit = { a ->
            val o = a as JSONObject
            for ((key, was, now) in changes) {
                val have = o.opt(key)
                val same = if (have is Number && was is Number) Math.abs(have.toDouble() - was.toDouble()) < 1e-9 else have == was
                check(same) { "fields: old $key is $have, not $was" }
                o.put(key, now)
            }
        }
    }

    /**
     * For the language pickers only: the new list is the old one plus more languages (core commit 6a5f2b135c, the full ISO 639-1
     * table, 205 entries for 34): every stored value (`wert`) of the old list must still be offered (the order changed: names are sorted in the interface language), and it must not be shorter.
     */
    fun diffExtendedList(old: String, new: String): String? {
        val a = JSONArray(old.trim()); val b = JSONArray(new.trim())
        val offered = (0 until b.length()).map { b.getJSONObject(it).getString("wert") }.toSet()
        for (i in 0 until a.length()) {
            val v = a.getJSONObject(i).getString("wert")
            if (v !in offered) return "stored value '$v' of the old list is no longer offered"
        }
        return null
    }

    /**
     * For a grid of tiles that holds episodes: the tile is named after the series ("Hafenlichter", "S1 · E1"), so since core commit
     * 90f7c78513 its picture is the series poster, not the episode's 16:9 still the old Swift rule picked when the server named no
     * series poster tag. Every episode tile of the new answer must show the poster of `seriesId`; all else is compared as usual.
     */
    fun diffEpisodeTilesShowTheSeriesPoster(old: String, new: String, seriesId: String): String? {
        val a = JSONObject(old.trim()); val b = JSONObject(new.trim())
        val tiles = a.getJSONArray("titel"); val fresh = b.getJSONArray("titel")
        if (tiles.length() != fresh.length()) return "\$.titel length old ${tiles.length()} new ${fresh.length()}"
        for (i in 0 until tiles.length()) {
            val tile = tiles.getJSONObject(i)
            if (tile.optString("typ") != "Episode") continue
            val poster = fresh.getJSONObject(i).optString("plakat")
            if ("/Items/$seriesId/Images/Primary" !in poster) return "\$.titel[$i].plakat is not the poster of series $seriesId: $poster"
            tile.put("plakat", poster)
        }
        return diff(a.toString(), b.toString())
    }

    /**
     * For a home page whose first row is "Weiterschauen": since core commit 305d1904c3 a watched episode in that row gives way to the
     * Next Up episode of the same series (one card per series). The old answer's tile `droppedId` must be gone from the new first
     * row, the "Nächste Folge" row must carry a tile of the same series (same tile name), and the rest of the page is compared as usual.
     * One more intended change is applied to the old answer: its `restzeit` is the untranslated German catalogue key ("Noch 80 Min.", the old
     * Swift test run found no English entry); the core now localizes it and words more than an hour as hours and minutes ("1 h 20 min left" for "en", "Noch 1 Std. 20 Min." for "de").
     */
    fun diffContinueYieldsToNextUp(old: String, new: String, droppedId: String): String? {
        val a = JSONObject(old.trim())
        val rows = a.getJSONArray("reihen")
        val first = rows.getJSONObject(0)
        if (first.optString("titelSchluessel") != "Weiterschauen") return "first row of the old answer is not Weiterschauen"
        val tiles = first.getJSONArray("kacheln"); val kept = JSONArray()
        var series: String? = null
        for (i in 0 until tiles.length()) {
            val t = tiles.getJSONObject(i)
            if (t.getString("id") == droppedId) series = t.getString("name") else kept.put(t)
        }
        if (series == null) return "old Weiterschauen row has no tile $droppedId"
        val next = (0 until rows.length()).map { rows.getJSONObject(it) }.firstOrNull { it.optString("titelSchluessel") == "Nächste Folge" }
            ?: return "old answer has no Nächste Folge row"
        val nextTiles = next.getJSONArray("kacheln")
        if ((0 until nextTiles.length()).none { nextTiles.getJSONObject(it).optString("name") == series }) return "Nächste Folge has no episode of $series"
        first.put("kacheln", kept)
        dropZeroMinutes(a)
        val germanRest = Regex("""^Noch (\d+) Min\.$""")
        for (r in 0 until rows.length()) {
            val ts = rows.getJSONObject(r).getJSONArray("kacheln")
            for (i in 0 until ts.length()) {
                val t = ts.getJSONObject(i)
                germanRest.find(t.optString("restzeit"))?.let {
                    val total = it.groupValues[1].toInt(); val h = total / 60; val m = total % 60
                    // The core words more than an hour as hours and minutes ("1 h 20 min left", "2 h left").
                    t.put("restzeit", if (h == 0) "$m min left" else if (m == 0) "$h h left" else "$h h $m min left")
                }
            }
        }
        return diff(a, parse(new), "$")
    }

    /**
     * For a home page: an episode tile is named after the series, so since core commit 90f7c78513 its picture is the series poster. Every
     * episode tile whose poster differs from the old answer must show the poster of `seriesId`; all else is compared as usual.
     */
    fun diffHomeEpisodeTilesShowTheSeriesPoster(old: String, new: String, seriesId: String): String? {
        val a = JSONObject(old.trim()); val b = JSONObject(new.trim())
        val rows = a.getJSONArray("reihen"); val fresh = b.getJSONArray("reihen")
        for (r in 0 until minOf(rows.length(), fresh.length())) {
            val tiles = rows.getJSONObject(r).getJSONArray("kacheln"); val now = fresh.getJSONObject(r).getJSONArray("kacheln")
            for (i in 0 until minOf(tiles.length(), now.length())) {
                val tile = tiles.getJSONObject(i)
                if (tile.optString("typ") != "Episode") continue
                val poster = now.getJSONObject(i).optString("plakat")
                if (poster == tile.optString("plakat")) continue
                if ("/Items/$seriesId/Images/Primary" !in poster) return "\$.reihen[$r].kacheln[$i].plakat is not the poster of series $seriesId: $poster"
                tile.put("plakat", poster)
            }
        }
        return diff(a.also(::dropZeroMinutes), b, "$")
    }

    private fun parse(text: String): Any = text.trim().let { if (it.startsWith("[")) JSONArray(it) else JSONObject(it) }

    private fun diff(a: Any?, b: Any?, path: String): String? {
        if (a is JSONObject && b is JSONObject) {
            val ka = a.keys().asSequence().toSet(); val kb = b.keys().asSequence().toSet()
            (ka - kb).firstOrNull()?.let { return "$path.$it missing in new (old: ${short(a.get(it))})" }
            (kb - ka).firstOrNull { "$path.$it".replace(Regex("""\[\d+]"""), "[]") !in additivePaths }?.let { return "$path.$it extra in new (new: ${short(b.get(it))})" }
            for (k in ka.sorted()) diff(a.get(k), b.get(k), "$path.$k")?.let { return it }
            return null
        }
        if (a is JSONArray && b is JSONArray) {
            if (a.length() != b.length()) return "$path length old ${a.length()} new ${b.length()}"
            for (i in 0 until a.length()) diff(a.get(i), b.get(i), "$path[$i]")?.let { return it }
            return null
        }
        if (a is Number && b is Number) return if (Math.abs(a.toDouble() - b.toDouble()) <= 1e-6) null else "$path old $a new $b"
        return if (a == b) null else "$path old ${short(a)} new ${short(b)}"
    }

    private fun short(x: Any?) = x.toString().take(120)
}
