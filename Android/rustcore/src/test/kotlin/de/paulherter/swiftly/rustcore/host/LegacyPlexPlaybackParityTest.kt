package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.LegacyPlayback
import de.paulherter.swiftly.rustcore.LegacyTickReading
import de.paulherter.swiftly.rustcore.LegacyTracksSelect
import de.paulherter.swiftly.rustcore.ServerKind
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.URL
import javax.crypto.spec.SecretKeySpec

/**
 * Old against new for the playback of a **Plex account**: the scripted calls of `Android/golden` (`plpx-*`) on the fixture's small
 * Plex, answers and the order of the timeline reports (`/fixture/reports`) compared.
 */
class LegacyPlexPlaybackParityTest {
    @get:org.junit.Rule val fresh = FreshFixture()

    private val url = System.getenv("SWIFTLY_FIXTURE_URL")
    private val golden = System.getenv("SWIFTLY_GOLDEN_DIR")

    private object Mem : StringPrefs {
        val m = HashMap<String, String>()
        override fun get(key: String) = m[key]
        override fun put(key: String, value: String) { m[key] = value }
        override fun remove(key: String) { m.remove(key) }
    }

    private fun reportsNow(): List<String> {
        val a = JSONArray(URL("$url/fixture/reports").readText())
        return (0 until a.length()).map { a.getString(it) }
    }

    @Test fun plexPlayback() = runBlocking {
        assumeTrue("no fixture", url != null && golden != null)
        val core = Core(AndroidPlatform("Golden", null) {}, AndroidSecretStore(Mem, GcmSealer { SecretKeySpec(ByteArray(32), "AES") }),
            AndroidKeyValueStore(Mem), AndroidHttpClient())
        val account = AccountRef(url!!, "pu1", "plex-token", ServerKind.PLEX, "golden-device")
        val failures = ArrayList<String>()
        val offerCards: Map<String, Array<Triple<String, Any, Any>>> = mapOf(
            "plpx-t04" to arrayOf(Triple("einblendung", "nichts", "karte"), Triple("countdown", 0, 0.5 / 7.0)),
            // 5a7090913: with no card on screen the controls carry the plain offer again, so from the jump on the recorded answers stand as they are.
        )
        fun same(name: String, new: String) {
            File("/tmp/andplex-new-$name.json").writeText(new)
            val old = GoldenSince.old(name, File(golden!!, "$name.json").readText(), url!!)
                .replace("\"ergebnis\":\"switched\"", "\"ergebnis\":\"gewechselt\"")
                .replace("\"ergebnis\":\"failed\"", "\"ergebnis\":\"gescheitert\"")
                .replace("\"ergebnis\":\"locked\"", "\"ergebnis\":\"gesperrt\"")
                .replace("\"ergebnis\":\"cancelled\"", "\"ergebnis\":\"abgebrochen\"")
            fun expand(text: String): String = runCatching {
                org.json.JSONObject(text).also { o -> o.optString("spielplan").takeIf { it.startsWith("{") }?.let { o.put("spielplan", org.json.JSONObject(it)) } }.toString()
            }.getOrDefault(text)
            val t = old.trimStart()
            val diff = when {
                name.contains("switch") || name.contains("quality") -> JsonParity.diff(expand(old), expand(new))
                // d4a6c31a9c, f6dbd1e228: the closing card offers the next episode in the last seconds of a file no outro reaches the end of (values from a real core run)
                name in offerCards && t.startsWith("{") -> JsonParity.diffWith(old, new, JsonParity.Changes.fields(
                    Triple("angebot", "keiner", "naechste"), Triple("angebotstext", "", "Next episode"), *offerCards.getValue(name)))
                t.startsWith("{") || t.startsWith("[") -> JsonParity.diff(old, new)
                old == new -> null
                old.toDoubleOrNull() != null && new.toDoubleOrNull() != null && Math.abs(old.toDouble() - new.toDouble()) < 1e-6 -> null
                else -> "text old '$old' new '$new'"
            }
            if (diff != null) failures += "$name: $diff"
        }
        // The queue coalesces progress reports, so repeats of one state count once; the order of the states is the contract.
        fun shape(name: String, newList: List<String>) {
            fun squash(l: List<String>) = l.map { it.replace("\\/", "/") }.fold(ArrayList<String>()) { acc, s -> if (acc.lastOrNull() != s) acc += s; acc }
            var old: List<String> = JSONArray(File(golden!!, "$name.json").readText()).let { a -> squash((0 until a.length()).map { a.getString(it) }) }
            // u9a-3 (786a05fd8e, cf6f9e1701): a pause is reported once at the pause; the old queue let the quick resume swallow it
            if (name == "plpx-reports") {
                if (old.lastOrNull() != "/:/timeline/stopped" || "/:/timeline/paused" in old) failures += "$name: the old reports do not end in stopped without a pause"
                else old = old.dropLast(1) + "/:/timeline/paused" + "/:/timeline/playing" + old.last() // the pause stands until it left the queue, then the resume is its own report
            }
            val new = squash(newList)
            File("/tmp/andplex-new-$name.json").writeText(JSONArray(new).toString())
            if (old != new) failures += "$name: old $old new $new"
        }
        fun fresh(): LegacyPlayback = core.legacyPlayback(account, "en").also { it.playbackSelection(true, 0) }
        fun tick(p: LegacyPlayback, name: String, d: Double, pos: Double, image: Boolean = true, audio: Boolean = true) =
            same("plpx-$name", p.playbackTick(LegacyTickReading(d, pos, image, true, audio, false, false)))

        run {
            val p = fresh()
            val before = reportsNow().size
            same("plpx-open", p.open("31", ""))
            p.nextAutomaticSet(true)
            tick(p, "t01-loading", 12.0, 0.0, image = false, audio = false)
            tick(p, "t02-first", 12.0, 0.5)
            tick(p, "t03-start", 12.0, 1.0)
            same("plpx-select", p.tracksSelect(LegacyTracksSelect("[]", "[]", -1, "", "", false, "{}", "{}", "")))
            tick(p, "t04", 12.0, 5.0)
            same("plpx-controls-open", p.controlsChanged(true))
            same("plpx-jump", p.jumpReported(9.5))
            tick(p, "t05-after-jump", 12.0, 9.6)
            tick(p, "t06-card", 12.0, 10.5)
            same("plpx-display", p.displayTime(10.7, false).toString())
            same("plpx-prebuffer", p.prebufferDue(9.0, 12.0, true).toString())
            // The report queue replaces an unsent progress by the next one, so a resume that comes before the pause left swallows the pause
            // (by design). Whether it left depends on the drain thread, so the test waits until the fixture has seen it: that is the
            // case it checks (a pause that stands for a while is reported), not the race.
            val seen = reportsNow().size
            p.runStateReported(false, 10.7)
            val deadline = System.nanoTime() + 5_000_000_000L
            while (reportsNow().drop(seen).none { it == "/:/timeline/paused" } && System.nanoTime() < deadline) Thread.yield()
            p.runStateReported(true, 10.7)
            // The resume is a report of its own too, for the same reason: the end right after it must not swallow it.
            while (reportsNow().drop(seen).dropWhile { it != "/:/timeline/paused" }.none { it == "/:/timeline/playing" } && System.nanoTime() < deadline) Thread.yield()
            tick(p, "t07-end", 12.0, 11.95)
            same("plpx-end", p.playbackEnd(11.5))
            same("plpx-end-twice", p.playbackEnd(11.5))
            Thread.sleep(1500)
            shape("plpx-reports", reportsNow().drop(before))
        }
        run {
            val p = fresh()
            val before = reportsNow().size
            p.open("31", "")
            tick(p, "s01-first", 12.0, 0.5)
            tick(p, "s02-start", 12.0, 1.0)
            same("plpx-switch", p.episodeSwitch("", 5.0))
            tick(p, "s03-new-first", 12.0, 0.2)
            same("plpx-quality", p.qualitySwitch(3.0))
            same("plpx-end2", p.playbackEnd(4.0))
            Thread.sleep(1500)
            shape("plpx-reports2", reportsNow().drop(before))
        }
        run {
            val p = fresh()
            same("plpx-open-movie", p.open("10", ""))
            tick(p, "g01-first", 12.0, 0.5)
            same("plpx-tech", p.techFixed(false))
            p.playbackEnd(2.0)
        }
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }
}
