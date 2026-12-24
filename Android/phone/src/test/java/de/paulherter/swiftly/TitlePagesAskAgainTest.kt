package de.paulherter.swiftly

import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** F-433: "Server ist abgetaucht" stayed on film and series pages after the server was back; only Start and the libraries asked again. */
class TitlePagesAskAgainTest {
    private val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly")
        .map(::File).first { it.isDirectory }

    @Test fun everyTitlePageAsksASilentServerAgain() {
        // A title page is what asks the core for the similar titles; `RustKern` is the call itself.
        val pages = folder.walk().filter { it.extension == "kt" && it.name != "RustKern.kt" && "rk.titleField(" in it.readText() }.toList()
        assertEquals("the scan still finds the pages", 4, pages.size)
        assertEquals("title pages that wait for a press", emptyList<String>(),
                     pages.filter { "AsksWhenServerSilent(" !in it.readText() }.map { it.name })
    }

    @Test fun onePartWithoutAnAnswerIsEnough() {
        assertFalse(partsSilent())
        assertFalse("every part answered", partsSilent(null, null, null))
        assertTrue(partsSilent(null, "offline"))
        assertTrue(partsSilent("server", null, null))
        assertFalse("a refusal stays what it is", partsSilent("abgelehnt", "verwehrt", "unlesbar"))
        assertFalse("silence from before the refusal", partsSilent("abgelehnt", "server"))
    }

    /** The core answers `titleField` also when it got nothing; only its two marks tell silence, refusal and "nothing similar" apart. */
    @Test fun missingSimilarTitlesSayWhy() {
        fun field(marks: String, extras: String = "") = TitleField.read(JSONObject("""{"aehnliche":[],"extras":[$extras]$marks}"""))

        val none = field("")
        assertEquals("nothing similar is an answer", emptyList<GridTile>(), none.similar)
        assertEquals(emptyList<Extra>(), none.extras)
        assertFalse(partsSilent(none.cause))

        val silent = field(""","aehnlicheFehlt":true,"schweigt":true""")
        assertNull("the row keeps what it shows and offers the retry", silent.similar)
        assertNull("the extras stay", silent.extras)
        assertTrue("the page asks by itself", partsSilent(silent.cause))

        val refused = field(""","aehnlicheFehlt":true""", """{"id":"x","name":"Interview"}""")
        assertNull(refused.similar)
        assertEquals("what did arrive is shown", listOf("x"), refused.extras?.map { it.id })
        assertFalse("only the button asks", partsSilent(refused.cause))
        assertFalse(partsSilent(TitleField.failed(Exception("anything")).cause))
    }
}
