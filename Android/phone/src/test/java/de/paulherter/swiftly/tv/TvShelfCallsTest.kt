package de.paulherter.swiftly.tv

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * F-496: the two places that call the shelf. `onCreate` needs a Keystore and billing and the page a whole app, so neither runs here;
 * this reads that the calls stand where they belong. What they do is in `ProfileSwitchSyncTest` and [TvContinueWatchingShelfTest].
 */
class TvShelfCallsTest {
    private val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly")
        .map(::File).first { it.isDirectory }

    /** The code from [opening] to the next [closing], without comment lines. */
    private fun code(file: String, opening: String, closing: String): String {
        val text = File(folder, file).readText()
        val from = text.indexOf(opening)
        assertTrue("$opening is in $file", from >= 0)
        val to = text.indexOf(closing, from)
        assertTrue("$opening ends in $file", to > from)
        return text.substring(from, to).lines().filterNot { it.trimStart().startsWith("//") }.joinToString("\n")
    }

    private fun inOrder(code: String, vararg calls: String) {
        val places = calls.map { call -> code.indexOf(call).also { assertTrue("$call is missing", it >= 0) } }
        assertEquals("the order of ${calls.toList()}", places.sorted(), places)
    }

    @Test fun theStartOfTheAppChecksTheRow() =
        inOrder(code("SwiftlyApplication.kt", "    override fun onCreate() {", "\n    }\n"), "store = Store(this)", "tvShelfStart()")

    /** Whose rows they are is taken before the server is asked. */
    @Test fun everyHomeLoadHandsItsRowsOver() =
        inOrder(code("tv/TvStart.kt", "    suspend fun load(quiet: Boolean", "\n    }\n"),
            "val shelfTurn = app.tvShelfTurn()", "tvHomeRows(", "if (!disrupted) app.tvShelfUpdate(shelfTurn, list)")
}
