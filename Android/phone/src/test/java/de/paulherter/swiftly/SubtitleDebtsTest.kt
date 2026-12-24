package de.paulherter.swiftly

import androidx.compose.ui.test.junit4.createComposeRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** F-432: a download's missing subtitles came only when the app was opened anew, not when the server was back. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class SubtitleDebtsTest {
    @get:Rule val rule = createComposeRule()

    private fun SubtitleDebts.fetch(id: String, silent: Boolean) { began(); ended(id, silent) }

    @Test fun aSilentServerIsAskedAgainUntilItAnswers() {
        val debts = SubtitleDebts()
        assertFalse(debts.wait(listOf("a", "b")))
        debts.fetch("a", silent = true)
        assertTrue(debts.wait(listOf("a", "b")))
        debts.fetch("b", silent = false)
        assertTrue("another title's answer settles nothing", debts.wait(listOf("a", "b")))
        assertFalse("a removed title waits for nothing", debts.wait(listOf("b")))
        debts.fetch("a", silent = false)
        assertFalse(debts.wait(listOf("a", "b")))
    }

    @Test fun oneFetchAtATime() {
        val debts = SubtitleDebts()
        debts.began(); debts.began()
        assertTrue(debts.busy)
        debts.ended("a", silent = true)
        assertTrue(debts.busy)
        debts.ended("b", silent = true)
        assertFalse(debts.busy)
    }

    @Test fun everyReturnOfTheServerCatchesUpOnce() {
        var asked = 0
        ServerReturn.happened()
        rule.setContent { AfterServerReturn { asked++ } }
        fun pass(ms: Long): Int { rule.waitForIdle(); rule.mainClock.advanceTimeBy(ms); rule.waitForIdle(); return asked }
        assertEquals("a return from before this view", 0, pass(5000))
        ServerReturn.happened(); ServerReturn.happened()
        assertEquals("several signs of one return", 1, pass(1500))
        assertEquals(1, pass(60_000))
        ServerReturn.happened()
        assertEquals("the next return as well", 2, pass(1500))
    }

    private fun entry(id: String, state: String, more: String = "") =
        """{"id":"$id","konto":"anna","art":"film","titel":"T","container":"mkv","bytes":10,"geladen":10,"stand":"$state","gesehen":false,"angelegt":788000000.25,"nochAufDemServer":true$more}"""

    /** Up to 1.1.1.1 a silent server settled a title as "has no subtitles" for good. */
    @Test fun finishedTitlesWithoutASubtitleFileAreOpenAgain() {
        val folder = java.nio.file.Files.createTempDirectory("reopen").toFile()
        try {
            val list = java.io.File(folder, "liste.json")
            assertTrue("a new install has nothing to go over", ReopenedSubtitles.run(folder))
            list.writeText("[" + listOf(entry("none", "fertig"), entry("has", "fertig"), entry("facts", "fertig"),
                entry("waits", "wartet"), entry("open", "fertig", ""","untertitelOffen":true""")).joinToString(",") + "]")
            java.io.File(folder, "anna-has.mkv.untertitel").mkdirs()
            java.io.File(folder, "anna-has.mkv.untertitel/2.srt").writeText("1")
            java.io.File(folder, "anna-facts.mkv.untertitel").mkdirs()
            java.io.File(folder, "anna-facts.mkv.untertitel/info.json").writeText("[]")
            assertTrue(ReopenedSubtitles.run(folder))
            val after = org.json.JSONArray(list.readText())
            val open = (0 until after.length()).map { after.getJSONObject(it) }.filter { it.optBoolean("untertitelOffen") }.map { it.getString("id") }
            assertEquals(listOf("none", "facts", "open"), open)
            assertEquals("still finished, so still playable", "fertig", after.getJSONObject(0).getString("stand"))
            assertEquals(788000000.25, after.getJSONObject(0).getDouble("angelegt"), 0.0)
            assertFalse(java.io.File(folder, "liste.json.neu").exists())
        } finally { folder.deleteRecursively() }
    }

    @Test fun anUnreadableListIsLeftToTheCore() {
        val folder = java.nio.file.Files.createTempDirectory("reopen").toFile()
        try {
            val list = java.io.File(folder, "liste.json").apply { writeText("[{broken") }
            assertFalse(ReopenedSubtitles.run(folder))
            assertEquals("[{broken", list.readText())
        } finally { folder.deleteRecursively() }
    }
}
