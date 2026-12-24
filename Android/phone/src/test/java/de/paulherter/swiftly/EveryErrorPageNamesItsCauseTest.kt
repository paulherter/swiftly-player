package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * A 403 (a child outside its hours) read "Server ist abgetaucht" on Filme and Serien: the page kept only "disturbed yes/no" of the
 * core's answer and the error page guessed the reason from the last call of the whole app. Every error page gets the cause of its own load.
 */
class EveryErrorPageNamesItsCauseTest {
    private val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly")
        .map(::File).first { it.isDirectory }

    private val call = Regex("""(?<!fun )\b(PageDisruption|TvDisruption|DisturbHint)\(""")
    private val cause = Regex("""\b\w*([cC]ause|failure)\b""")

    /** The arguments of the call that opens at [from], up to its closing parenthesis. */
    private fun arguments(text: String, from: Int): String {
        var depth = 1
        var at = from
        while (depth > 0 && at < text.length) { when (text[at]) { '(' -> depth++; ')' -> depth-- }; at++ }
        return text.substring(from, at)
    }

    @Test fun everyErrorPageIsGivenTheCauseOfItsOwnLoad() {
        var calls = 0
        val blind = folder.walk().filter { it.extension == "kt" }.flatMap { file ->
            val text = file.readText()
            call.findAll(text).filter { m -> text.lastIndexOf('\n', m.range.first).let { !text.substring(it + 1, m.range.first).trimStart().startsWith("*") } }
                .onEach { calls++ }
                .map { arguments(text, it.range.last + 1) }
                // Seerr's own address: its answers carry no reason of the media server.
                .filter { "seerrAddress" !in it && (!cause.containsMatchIn(it) || "cause = null" in it) }
                .map { "${file.name}: (${it.take(60)}" }.toList()
        }.toList()
        assertTrue("the scan still finds the calls", calls >= 20)
        assertEquals("error pages without the cause of their own load", emptyList<String>(), blind)
    }

    @Test fun noPageAsksForTheLastFailureOfTheWholeApp() {
        assertEquals(emptyList<String>(), folder.walk().filter { it.extension == "kt" && "lastFailure" in it.readText() }.map { it.name }.toList())
    }
}
