package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * With the device in English some labels stayed German: the design parts carry German words as defaults, and a place in the app that
 * leaves one out shows (or speaks) it in every language. Texts on screen are checked by `Android/tools/english_sweep.py`.
 */
class NoGermanLabelIsLeftOutTest {
    private val android = listOf("..", ".").map(::File).first { File(it, "design/src/main/java").isDirectory }
    private val parts = File(android, "design/src/main/java").walk().filter { it.extension == "kt" }.toList()
    private val app = listOf("phone/src/main/java", "shared/src/main/java").flatMap { File(android, it).walk().filter { f -> f.extension == "kt" }.toList() }

    /** The text from [from] up to the parenthesis that closes the one before it. */
    private fun inside(text: String, from: Int): String {
        var depth = 1; var at = from
        while (depth > 0 && at < text.length) { when (text[at]) { '(' -> depth++; ')' -> depth-- }; at++ }
        return text.substring(from, at)
    }

    @Test fun theAppHandsEveryWordToThePartsItBuilds() {
        val words = Regex("""val (\w+): String = """")
        val looks = parts.flatMap { f ->
            val t = f.readText()
            Regex("""data class (Swiftly\w+)\(""").findAll(t).map { it.groupValues[1] to words.findAll(inside(t, it.range.last + 1)).map { w -> w.groupValues[1] }.toList() }.toList()
        }.filter { it.second.isNotEmpty() }
        assertTrue("$looks", looks.any { it.first == "SwiftlyMiniLook" } && looks.any { it.first == "SwiftlyMenuLook" })
        val left = app.flatMap { f ->
            val t = f.readText()
            looks.flatMap { (name, fields) -> Regex("""\b$name\(""").findAll(t).flatMap { m ->
                val call = inside(t, m.range.last + 1)
                fields.filter { !Regex("""\b$it = translated\(""").containsMatchIn(call) }.map { "${f.name}: $name.$it" }
            }.toList() }
        }
        assertEquals("words a part would show in German", emptyList<String>(), left)
    }

    @Test fun noPartSpeaksAFixedWord() {
        val fixed = Regex("""CustomAccessibilityAction\("|(contentDescription|stateDescription|onClickLabel) = "[A-ZÄÖÜ]""")
        assertEquals(emptyList<String>(), parts.flatMap { f -> f.readLines().filter { fixed.containsMatchIn(it) }.map { "${f.name}: ${it.trim().take(90)}" } })
    }

    @Test fun theNotificationChannelIsTranslated() =
        assertEquals(emptyList<String>(), app.filter { Regex("""NotificationChannel\([^,]+, """").containsMatchIn(it.readText()) }.map { it.name })
}
