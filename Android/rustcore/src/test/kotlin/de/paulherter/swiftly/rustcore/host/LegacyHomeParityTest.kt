package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Badge
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HomeIntent
import de.paulherter.swiftly.rustcore.HomeLibraryChoice
import de.paulherter.swiftly.rustcore.HomePrefs
import de.paulherter.swiftly.rustcore.HomeVm
import de.paulherter.swiftly.rustcore.ImageKind
import de.paulherter.swiftly.rustcore.RailKind
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.Status
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import javax.crypto.spec.SecretKeySpec

/**
 * Old against new for the Home group: the answers of the Swift `Kern.home` (written by `Android/golden`, `swift run
 * golden <fixture> <folder>`) against the shared model every Start page reads (`Core.homeVmWith`), same fixture server, same
 * choices. Every row, every tile and every value of a tile the recorded answer has is compared; what is different on purpose
 * is named in [rule] and nowhere else. Needs `SWIFTLY_FIXTURE_URL` (cargo xtask fixture-server --port 8099) and
 * `SWIFTLY_GOLDEN_DIR`; skipped without them.
 */
class LegacyHomeParityTest {
    @get:org.junit.Rule val fresh = FreshFixture()

    private val url = System.getenv("SWIFTLY_FIXTURE_URL")
    private val golden = System.getenv("SWIFTLY_GOLDEN_DIR")

    private object Mem : StringPrefs {
        val m = HashMap<String, String>()
        override fun get(key: String) = m[key]
        override fun put(key: String, value: String) { m[key] = value }
        override fun remove(key: String) { m.remove(key) }
    }

    private val libraries = listOf(HomeLibraryChoice("lib-movies", "Filme", false), HomeLibraryChoice("lib-shows", "Serien", false))

    /** The page of the shared model in the keys of the recorded answers. */
    private suspend fun page(vm: HomeVm, hidden: List<String>): JSONObject {
        var seen = vm.version()
        vm.send(HomeIntent.Load)
        withTimeout(60_000) { while (vm.status().let { it.status != Status.READY || it.refreshing }) seen = vm.changed(seen).version }
        val rails = vm.rails().rails.filter { it.id !in hidden }
        val details = vm.tileDetailsMany(rails.flatMap { r -> vm.tiles(r.id, 0u, r.count).map { it.id } }.distinct()).associateBy { it.id }
        return JSONObject().put("gestoert", false).put("reihen", JSONArray(rails.map { r ->
            JSONObject().put("quer", r.kind == RailKind.CONTINUE_WATCHING).put("sammlung", false).apply {
                if (r.titleKey.isNotEmpty()) put("titelSchluessel", r.titleKey) else put("name", r.title)
                if (r.id.startsWith("library:")) put("bibliothek", r.id.removePrefix("library:"))
                when (r.kind) { RailKind.NEW_MOVIES -> "movies"; RailKind.NEW_SERIES -> "tvshows"; else -> null }?.let { put("sprungArt", it).put("sprungSortierung", "neueste") }
            }.put("kacheln", JSONArray(vm.tiles(r.id, 0u, r.count).map { t ->
                val d = details.getValue(t.id)
                val watched = t.badges.any { it is Badge.Watched }
                val open = t.badges.firstNotNullOfOrNull { (it as? Badge.Unplayed)?.count }
                // The facts line as the app builds it (`HomeVmFeed.tileOf`): an episode's code, then the year.
                val code = if (t.facts.kind == "Episode") "S${t.facts.seasonNumber} · E${t.facts.episodeNumber}" else null
                val facts = listOfNotNull(code, t.facts.year?.toString()).joinToString(" · ").ifEmpty { null }
                val seasons = t.badges.firstNotNullOfOrNull { (it as? Badge.Seasons)?.count }
                JSONObject().put("id", t.id).put("name", t.title).put("typ", t.facts.kind).put("gesehen", watched)
                    .put("markenzahl", (if (watched) 0u else open ?: seasons ?: 0u).toInt())
                    .putOpt("marke", if (watched) "gesehen" else if (open != null) "offen" else if (seasons != null) "staffeln" else null)
                    .putOpt("unterzeile", t.subtitle).putOpt("angabenzeile", facts).putOpt("fortschritt", t.progress?.toDouble())
                    .putOpt(if (t.image?.kind == ImageKind.BACKDROP) "quer" else "plakat", t.image?.address)
                    .putOpt("kulisse", vm.heroImage(t.id, 1600u)?.address)
                    .putOpt("beschreibung", d.overview).putOpt("bewertung", d.communityRating).putOpt("freigabe", d.ageRating)
                    .putOpt("laufzeitSekunden", d.runtimeSeconds).putOpt("positionSekunden", d.resumeSeconds)
                    .putOpt("folgenname", d.episodeName)
            }))
        }))
    }

    private fun check(name: String, order: List<String> = emptyList(), hidden: List<String> = emptyList(), disconnected: Boolean = false,
                      genres: List<String> = emptyList(), chips: Boolean = false, libs: List<HomeLibraryChoice> = emptyList(),
                      intended: Intended) = runBlocking {
        assumeTrue("no SWIFTLY_FIXTURE_URL / SWIFTLY_GOLDEN_DIR", url != null && golden != null)
        val core = Core(AndroidPlatform("Golden", null) {}, AndroidSecretStore(Mem, GcmSealer { SecretKeySpec(ByteArray(32), "AES") }),
            AndroidKeyValueStore(Mem), AndroidHttpClient())
        core.setTileImageSizes(480u, 600u) // the sizes of the recorded answers
        val vm = core.homeVmWith(AccountRef(url!!, "u1", "fixture-token", ServerKind.JELLYFIN, "golden-device"), "en",
            HomePrefs(disconnected, chips, genres, false, null, false))
        vm.setStartLibraries(libs)
        vm.setRowOrder(order)
        val new = try { page(vm, hidden) } finally { core.setTileImageSizes(0u, 0u) }
        File("/tmp/andscr-new-$name.json").writeText(new.toString())
        val old = JSONObject(GoldenSince.old(name, File(golden!!, "$name.json").readText(), url))
        assertEquals("$name: the intended differences, each by name", intended, rule(old))
        tiles(new).forEach { (_, t) -> assertTrue("$name: ${t.getString("id")} carries exactly one picture", t.has("plakat") != t.has("quer")) }
        val all = ArrayList<String>().also { differences(old, new, "$", it) }
        assertNull("$name, every difference (an episode's series poster is judged by the comparison itself): $all", compare(old, new))
        // Anything else that differs is red: one changed, one missing and one extra value on the last tile.
        for (change in listOf<(JSONObject) -> Unit>({ it.put("unterzeile", "1999") }, { it.remove("angabenzeile") }, { it.put(if (it.has("quer")) "plakat" else "quer", "http://x/y") })) {
            val other = JSONObject(new.toString()); change(tiles(other).last().second)
            assertNotNull("$name: a further difference must be found", compare(old, other))
        }
    }

    private fun compare(old: JSONObject, new: JSONObject) = JsonParity.diffHomeEpisodeTilesShowTheSeriesPoster(old.toString(), new.toString(), "s1")

    /** The differences meant for one case: rows that go, rows whose films and series gain their year, titles without a wide picture ("row/id"). */
    private data class Intended(val gone: List<String>, val year: List<String>, val noWide: List<String>)

    private fun title(r: JSONObject) = r.optString("titelSchluessel").ifEmpty { r.optString("name") }
    /** Every tile of an answer with its row. */
    private fun tiles(page: JSONObject): List<Pair<JSONObject, JSONObject>> = page.getJSONArray("reihen").let { rows ->
        (0 until rows.length()).map { rows.getJSONObject(it) }.flatMap { r -> r.getJSONArray("kacheln").let { ts -> (0 until ts.length()).map { r to ts.getJSONObject(it) } } }
    }

    /** Every difference of two answers, so that one run names them all. */
    private fun differences(a: Any?, b: Any?, path: String, out: MutableList<String>) {
        when {
            a is JSONObject && b is JSONObject -> (a.keys().asSequence() + b.keys().asSequence()).toSortedSet().forEach { differences(a.opt(it), b.opt(it), "$path.$it", out) }
            a is JSONArray && b is JSONArray && a.length() == b.length() -> (0 until a.length()).forEach { differences(a.get(it), b.get(it), "$path[$it]", out) }
            a is Number && b is Number -> if (a.toDouble() != b.toDouble()) out.add("$path old $a new $b")
            a?.toString()?.replace(" · 0 min", "") != b?.toString() -> out.add("$path old $a new $b")
        }
    }

    /**
     * What the shared model answers differently on purpose, put into the recorded answer; the names of the rows that go are returned.
     * - An automatic row other than the two personal ones needs three titles (product rule of 6 December); a genre or library the user
     *   chose shows from its first title on (30de223e51, F-57), as in the recorded answer. Chosen rows carry a name, automatic ones a key.
     * - A tile carries the one picture it draws: the wide one on "Weiterschauen", the poster on every other row (the old answer had both).
     * - The second line of a film or series is its year on every row, as on Apple; the old answer left it out on some. It must be the
     *   recorded facts line's year.
     * - A title with nothing landscape has no wide picture; the app then takes the poster at the head's size (`headPicture`, TvHomeRowsTest),
     *   which is what the old answer named.
     */
    private fun rule(old: JSONObject): Intended {
        val rows = old.getJSONArray("reihen"); val gone = ArrayList<String>(); val year = LinkedHashSet<String>(); val noWide = ArrayList<String>()
        for (i in rows.length() - 1 downTo 0) {
            val r = rows.getJSONObject(i)
            if (!r.has("titelSchluessel") || title(r) in setOf("Weiterschauen", "Nächste Folge") || r.getJSONArray("kacheln").length() >= 3) continue
            gone.add(0, title(r)); rows.remove(i)
        }
        for ((r, t) in tiles(old)) {
            t.remove(if (r.optBoolean("quer")) "plakat" else "quer")
            if (t.getString("typ") == "Episode") continue
            if (!t.has("unterzeile")) { t.put("unterzeile", t.getString("angabenzeile").substringBefore(" · ")); year.add(title(r)) }
            if (t.optString("kulisse").let { "/Images/Primary" in it && "maxHeight=1200" in it }) { t.remove("kulisse"); noWide.add("${title(r)}/${t.getString("id")}") }
        }
        return Intended(gone, year.toList(), noWide)
    }

    @Test fun homeDefault() = check("home-default", intended = Intended(emptyList(), listOf("Weiterschauen"), emptyList()))
    @Test fun homeDisconnectedWithOrderAndHidden() =
        check("home-disconnected", order = listOf("neueFilme", "weiterschauen"), hidden = listOf("naechsteFolge"), disconnected = true,
              intended = Intended(listOf("Zuletzt hinzugefügte Serien"), listOf("Weiterschauen"), emptyList()))
    @Test fun homeGenreRowsAndOwnLibraries() = check("home-genres-libraries", genres = listOf("Drama"), libs = libraries,
        intended = Intended(emptyList(), listOf("Weiterschauen", "Filme", "Serien", "Drama"), listOf("Serien/s1", "Drama/s1")))
    @Test fun homeGenreChipsGiveNoRows() = check("home-chips", genres = listOf("Drama"), chips = true, intended = Intended(emptyList(), listOf("Weiterschauen"), emptyList()))
}
