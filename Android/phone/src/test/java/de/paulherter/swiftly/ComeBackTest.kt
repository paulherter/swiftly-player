package de.paulherter.swiftly

import de.paulherter.swiftly.ComeBack.Shown.BROKEN
import de.paulherter.swiftly.ComeBack.Shown.OTHER
import de.paulherter.swiftly.ComeBack.Shown.PLAYS
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.ServerSocket
import kotlin.concurrent.thread

/** F-651: a film whose stream broke off goes on by itself. The same cases as `PlayerComeBackTests` (Apple) and `come_back.rs`. */
class ComeBackTest {
    private fun broken() = ComeBack().apply { brokeOff(plays = true) }

    /** The seconds of the tries in [length] seconds of a break that began at 0, [answers] telling when the server does. */
    private fun ComeBack.tries(length: Int, answers: (Int) -> Boolean): List<Int> = (0..length).filter { t ->
        (due(BROKEN, t.toDouble()) && answers(t)).also { if (it) tried(t.toDouble()) }
    }

    @Test fun itWaitsForTheServerAndTriesAtOnceWhenItAnswers() {
        assertEquals(listOf(25, 30), broken().tries(60) { it >= 25 }.take(2))
        assertEquals(emptyList<Int>(), broken().tries(200) { false })
    }

    @Test fun theGapsGrowAndTheTriesEnd() {
        assertEquals(listOf(0, 5, 15, 35, 75, 135, 195, 255), broken().tries(900) { true })
        assertEquals("a server that comes back after the limit starts nothing", emptyList<Int>(), broken().tries(900) { it > ComeBack.LIMIT })
    }

    @Test fun aPictureThatRunsEndsTheBreak() {
        val c = broken()
        assertFalse(c.due(OTHER, 0.0))
        assertTrue(c.due(BROKEN, 1.0))
        c.tried(1.0)
        // Two seconds of picture are no way out of the growing gaps.
        assertFalse(c.due(PLAYS, 2.0))
        assertFalse(c.due(PLAYS, 4.0))
        assertFalse(c.due(BROKEN, 5.0))
        assertTrue(c.due(BROKEN, 6.0))
        c.tried(6.0)
        for (t in 7..37) assertFalse(c.due(PLAYS, t.toDouble()))
        assertTrue("a new break", c.due(BROKEN, 38.0))
    }

    @Test fun afterAnHourOfSleepOnlyTheButtonPlays() {
        val c = broken()
        assertFalse(c.due(PLAYS, 0.0))
        assertFalse(c.due(BROKEN, 3600.0))
    }

    @Test fun aPausedOrLeftFilmStaysStill() {
        val paused = ComeBack().apply { brokeOff(plays = false) }
        assertEquals(emptyList<Int>(), paused.tries(300) { true })
        val left = broken()
        assertTrue(left.due(BROKEN, 0.0))
        left.staysStill()
        assertEquals(emptyList<Int>(), left.tries(300) { true })
        // The viewer pressed the button and it broke off again.
        left.brokeOff(plays = true)
        assertTrue(left.due(BROKEN, 299.0))
    }

    @Test fun onlyTheServersAddressIsAsked() {
        assertEquals("https://host:8920/System/Info/Public", StreamServer.question("https://name:word@host:8920/base/Videos/1/stream?api_key=x#y").toString())
        assertNull(StreamServer.question("file:///film.mkv"))
        assertNull(StreamServer.question("nothing"))
    }

    @Test fun aRefusalIsAnAnswerAndSilenceIsNone() {
        val server = ServerSocket(0, 5, java.net.InetAddress.getLoopbackAddress())
        val address = "http://127.0.0.1:${server.localPort}/Videos/1/stream?api_key=x"
        val asked = mutableListOf<String>()
        val answering = thread {
            server.accept().use { s ->
                val lines = s.getInputStream().bufferedReader()
                asked += lines.readLine()
                while (lines.readLine().orEmpty().isNotEmpty()) Unit
                s.getOutputStream().write("HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
            }
        }
        assertTrue(StreamServer.answers(address))
        answering.join(5_000)
        server.close()
        assertEquals(listOf("GET /System/Info/Public HTTP/1.1"), asked)
        assertFalse(StreamServer.answers(address))
    }

    /** The player itself needs an engine and a server, so its own lines are read. */
    @Test fun thePlayerFollowsIt() {
        val dir = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly") }.first { it.isDirectory }
        val code = File(dir, "PlayerPage.kt").readLines().filter { !it.trimStart().startsWith("//") }.joinToString(" ").replace(Regex("\\s+"), " ")
        fun body(head: String) = code.substringAfter(head, "").take(700).also { assertTrue("missing: $head", it.isNotEmpty()) }
        assertTrue("every tick looks", code.contains("streamCheck() comeBackCheck()"))
        assertTrue("the wish is read before the engine stops", body("private fun streamGivesUp(").let {
            it.indexOf("val wanted = player.wantsPlay") in 0 until it.indexOf("stopNow(") && it.contains("midGivesUp(comesBack = wanted)") })
        assertTrue("a pause keeps it still", body("fun halt()").startsWith(" { comeBack.staysStill()"))
        assertTrue("leaving keeps it still", body("fun screenLeft()").startsWith(" { away = true; comeBack.staysStill()"))
        assertTrue("a paused film waits for Play when the network returns", body("private fun newConnect(").contains("if (homeHeld || !player.wantsPlay) {"))
        // Between the break and the page the engine rests: a pause must go by the wish, or it is lost and the film starts into a call.
        assertTrue("the wish decides", body("private fun quiet()").startsWith(" { comeBack.staysStill(); if (player.wantsPlay) player.pause() }"))
        assertTrue("sound taken away", body("AudioManager.AUDIOFOCUS_LOSS ->").substringBefore("AUDIOFOCUS_GAIN").let { it.contains("{ quiet() }") && it.contains("playerFree && player.wantsPlay") })
        assertTrue("headphones unplugged", body("Ausgang weg, angehalten").take(120).contains("{ quiet() }"))
        assertTrue("lock screen", code.contains("override fun onPause() { pauseAsked() }"))
        assertTrue("dashboard", code.contains("\"pause\" -> pauseAsked()"))
        assertTrue("handing over", body("suspend fun handOver(").contains("{ quiet() }") && body("private suspend fun handIn(").contains("{ quiet() }"))
        assertFalse("no pause asks the resting engine", code.contains("if (player.isPlaying) player.pause() }"))
        val television = File(dir, "tv/TvPlayer.kt").readText()
        assertTrue("the remote keeps a focus when the page goes by itself", television.contains("if (midFailedBefore[0] && !mediaWork.midFailed) barTake()"))
    }
}
