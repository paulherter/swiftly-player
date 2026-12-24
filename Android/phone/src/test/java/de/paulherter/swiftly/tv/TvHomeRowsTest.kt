package de.paulherter.swiftly.tv

import de.paulherter.swiftly.HomeVmFeed
import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HomeLibraryChoice
import de.paulherter.swiftly.rustcore.HomePrefs
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.URI
import java.net.URLDecoder
import javax.crypto.spec.SecretKeySpec

/**
 * Which rows the TV's Start page has ([tvHomeRows]). The TV had a calculation of its own that never got the product rules of 6 December:
 * an automatic row from three titles on, one row for a small server, at most eight rows. The Apple TV has them; both now read the same model.
 */
class TvHomeRowsTest {
    private class Mem : StringPrefs {
        val m = HashMap<String, String>()
        override fun get(key: String) = m[key]
        override fun put(key: String, value: String) { m[key] = value }
        override fun remove(key: String) { m.remove(key) }
    }

    /** A server with so many films and series, one started film, one next episode, and libraries with their own number of titles. */
    private class Server(val films: Int, val series: Int, val shelves: Map<String, Int> = emptyMap(), val newEpisode: Boolean = false) : HttpClient {
        private fun list(items: List<String>) = """{"Items":[${items.joinToString(",")}],"TotalRecordCount":${items.size}}"""
        private fun films(prefix: String, n: Int) = (1..n).map { """{"Id":"$prefix$it","Name":"$prefix$it","Type":"Movie","ProductionYear":2015}""" }

        private val episode = """{"Id":"e3","Name":"Der Hafen","SeriesName":"S","SeriesId":"s9","Type":"Episode","ParentIndexNumber":1,"IndexNumber":3}"""

        override suspend fun send(request: NetRequest): NetResponse {
            val uri = URI(request.url)
            val asked = uri.rawQuery.orEmpty().split('&').filter { '=' in it }
                .associate { it.substringBefore('=') to URLDecoder.decode(it.substringAfter('='), "UTF-8") }
            val types = asked["IncludeItemTypes"].orEmpty().split(',')
            val body = when {
                uri.path.endsWith("UserItems/Resume") -> list(listOf("""{"Id":"r1","Name":"r1","Type":"Movie"}"""))
                uri.path.endsWith("Shows/NextUp") -> list(listOf("""{"Id":"n1","Name":"n1","SeriesName":"S","SeriesId":"s1","Type":"Episode"}"""))
                uri.path.endsWith("UserViews") -> list(emptyList())
                !uri.path.endsWith("/Items") -> "{}"
                // Every title the server listed can be asked for by its id, as on a real one: the new titles come as a slim list first
                // and are then fetched in full (`last_added` in the core).
                "Ids" in asked -> list(asked.getValue("Ids").split(',').map {
                    if (it == "e3") episode else if (it in shelves) """{"Id":"$it","Name":"Reihe $it","Type":"BoxSet"}"""
                    else """{"Id":"$it","Name":"$it","Type":"${if (it.startsWith("s")) "Series" else "Movie"}","ProductionYear":2015}"""
                })
                asked["ParentId"] in shelves -> list(films("${asked["ParentId"]}-", shelves.getValue(asked.getValue("ParentId"))))
                "Movie" in types -> list(films("f", films) + listOfNotNull(episode.takeIf { newEpisode && "Episode" in types }))
                "Series" in types || "Episode" in types -> list((1..series).map { """{"Id":"s$it","Name":"s$it","Type":"Series"}""" })
                else -> list(emptyList())
            }
            return NetResponse(200u.toUShort(), listOf(NetHeader("Content-Type", "application/json")), body.toByteArray(), null)
        }
    }

    private fun rows(server: Server, disconnected: Boolean = false, hidden: Set<String> = emptySet(), order: List<String> = emptyList()) = runBlocking {
        val core = Core(AndroidPlatform("Test", null) {}, AndroidSecretStore(Mem(), GcmSealer { SecretKeySpec(ByteArray(32), "AES") }),
            AndroidKeyValueStore(Mem()), server)
        val account = AccountRef("http://tv.example.test", "u1", "TOKEN", ServerKind.JELLYFIN, "device")
        val answer = tvHomeRows(core, account, HomeVmFeed.Wish(HomePrefs(disconnected, false, emptyList(), false, null, false),
            libraries = server.shelves.keys.map { HomeLibraryChoice(it, "", true) }, order = order, hidden = hidden))
        assertEquals("the server answered", null, answer.failure)
        answer.rails
    }

    private val personal = listOf("weiterschauen", "naechsteFolge")

    @Test fun aChosenRowShowsFromOneTitleOn() {
        val got = rows(Server(films = 20, series = 20, shelves = linkedMapOf("null" to 0, "eins" to 1, "zwei" to 2, "drei" to 3)))
        assertEquals(personal + listOf("neuzugaenge", "library:eins", "library:zwei", "library:drei"), got.map { it.id })
        assertEquals("Reihe drei", got.last().title)
        assertEquals(3, got.last().tiles.size)
    }

    @Test fun aRowOfNewTitlesNeedsThreeTitlesToo() {
        assertEquals(personal + "neueFilme", rows(Server(films = 20, series = 2), disconnected = true).map { it.id })
        assertEquals(personal + listOf("neueFilme", "neueSerien"), rows(Server(films = 20, series = 3), disconnected = true).map { it.id })
    }

    @Test fun aSmallServerHasOneRowWithEverything() {
        val got = rows(Server(films = 2, series = 0))
        assertEquals(listOf("Weiterschauen", "Nächste Folge", "Deine Filme"), got.map { it.key })
        assertEquals(2, got.last().tiles.size)
    }

    /** The year stands under the tile and in the head, as on Apple TV. */
    @Test fun aFilmSaysItsYearUnderTheTileAndInTheHead() {
        val tile = rows(Server(films = 20, series = 20)).first { it.id == "neuzugaenge" }.tiles.first { it.type == "Movie" }
        assertEquals("2015", tile.subline)
        assertEquals("2015", homeFacts(tile, null))
    }

    /** Apple TV's head names the episode on every row ("S1 · F3 · Der Hafen"), also where the line under the tile says the season. */
    @Test fun aNewEpisodeSaysItsCodeInTheHead() {
        val tile = rows(Server(films = 5, series = 5, newEpisode = true)).first { it.id == "neuzugaenge" }.tiles.first { it.type == "Episode" }
        assertEquals("S1 · F3 · Der Hafen", homeFacts(tile, null))
        assertEquals("the long-press menu", "S1 · F3 · Der Hafen", de.paulherter.swiftly.tileMenuRow(tile))
    }

    @Test fun aPosterInTheHeadIsAskedForAtTheHeadsHeight() {
        val tile = rows(Server(films = 20, series = 20)).first { it.id == "neuzugaenge" }.tiles.first()
            .copy(poster = "http://s/Items/a/Images/Primary?tag=t&maxHeight=600&quality=90", landscape = null)
        assertEquals("http://s/Items/a/Images/Primary?tag=t&maxHeight=1200&quality=90", headAddress(null, tile))
        assertEquals("a wide picture wins", "http://s/w", headAddress("http://s/w", tile))
        assertEquals(null, headAddress(null, tile.copy(poster = null)))
    }

    @Test fun everyChosenRowShowsPastTheLimitOfEight() {
        val chosen = (1..6).associate { "wahl$it" to 3 }
        val got = rows(Server(films = 20, series = 20, shelves = chosen)).map { it.id }
        // The limit is for the automatic rows only (`start_rails.rs`).
        assertEquals(personal + "neuzugaenge" + chosen.keys.map { "library:$it" }, got)
    }

    @Test fun aRowSwitchedOffStaysAwayAndTheStoredOrderCounts() {
        val got = rows(Server(films = 20, series = 20, shelves = mapOf("drei" to 3)), hidden = setOf("naechsteFolge"),
            order = listOf("library:drei", "weiterschauen", "naechsteFolge", "neuzugaenge")).map { it.id }
        assertEquals(listOf("library:drei", "weiterschauen", "neuzugaenge"), got)
        assertTrue("naechsteFolge" !in got)
    }
}
