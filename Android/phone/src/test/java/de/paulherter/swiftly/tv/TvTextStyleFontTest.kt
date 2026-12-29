package de.paulherter.swiftly.tv

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/** A text with a style of its own does not take over the surrounding one: without a family it is in the system's font, not in the app's.
 * All of the app, not only `tv/`: the "next episode" card and the handover are drawn on the TV too. */
class TvTextStyleFontTest {
    @Test fun everyStyleBuiltInTheAppNamesItsFont() {
        val built = Regex("""(?<![\w])TextStyle\(([^)]*)\)""")
        val found = File("src/main/java/de/paulherter/swiftly").walk().filter { it.extension == "kt" }.sortedBy { it.path }.toList()
            .flatMap { f -> built.findAll(f.readText()).filter { "fontFamily" !in it.value }.map { "${f.name}: ${it.value}" } }
        assertEquals("styles without a font family", emptyList<String>(), found)
    }
}
