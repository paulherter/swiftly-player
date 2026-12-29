package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** r12-r8: a refused token on a page (the core says `abgelehnt: ...`) is not "Server ist abgetaucht". */
class PageFailureTest {
    @Test fun theCoresWordIsReadFromTheMessage() {
        assertEquals("abgelehnt", pageFailureWord("abgelehnt: NotAuthenticated"))
        assertEquals("offline", pageFailureWord("offline: Network { code: -1001 }"))
        assertNull(pageFailureWord("Http { status: 401 }"))
        assertNull(pageFailureWord(null))
    }

    /** Icon and sign-in button follow the state, not a word comparison at the call site. */
    @Test fun theStateDecidesIconAndSignIn() {
        assertEquals(PageFailure.Refused, PageFailure.of("abgelehnt"))
        assertEquals(PageFailure.Unreadable, PageFailure.of("unlesbar"))
        assertEquals(PageFailure.Server, PageFailure.of("server"))
        assertEquals(PageFailure.Offline, PageFailure.of(null))
        assertEquals(Glyph.Padlock, PageFailure.Refused.glyph)
        assertTrue(PageFailure.Refused.offersSignIn)
        assertEquals(PageAction.SignInAgain, PageFailure.Refused.primary)
        assertEquals(PageAction.Retry, PageFailure.Refused.quiet)
        PageFailure.entries.filter { it != PageFailure.Refused }.forEach {
            assertFalse(it.offersSignIn)
            assertEquals(PageAction.Retry, it.primary)
            assertNull(it.quiet)
            assertEquals(if (it == PageFailure.Forbidden) Glyph.Padlock else Glyph.WlanDisruption, it.glyph)
        }
    }

    /** A server that says it is starting: the core's words, only in the place of "Server ist abgetaucht". */
    @Test fun aStartingServerIsNotGone() {
        val words = de.paulherter.swiftly.rustcore.ServerStartWords("startet", "gleich")
        val engine = "http://nas:8097"
        val says = { it: String -> if (it == engine) words else null }
        for (cause in listOf("offline", "server", null)) {
            assertEquals("startet" to "gleich", homeTrouble("nas", cause, engine, starting = says))
            // Another server on the same machine, and a page that names another server.
            assertEquals(translated("Server ist abgetaucht"), homeTrouble("nas", cause, "http://nas:8096", starting = says).first)
            assertEquals(translated("Server ist abgetaucht"), homeTrouble("nas", cause, starting = says).first)
        }
        assertEquals(translated("Anmeldung abgelehnt"), homeTrouble("nas", "abgelehnt", engine, starting = { words }).first)
        assertEquals(translated("Antwort unlesbar"), homeTrouble("nas", "unlesbar", engine, starting = { words }).first)
        assertNull("no server has said so", de.paulherter.swiftly.rustcore.serverStartWords(engine))
    }

    /** A 403 answers a good sign-in (a child outside its hours): our own sentence for the reason and a retry, never "Neu anmelden". */
    @Test fun a403SaysWhyInOurWordsAndOnlyRetries() {
        assertEquals("verwehrt", pageFailureWord("verwehrt: Http { status: 403 }"))
        assertEquals(PageFailure.Forbidden, PageFailure.of("verwehrt"))
        assertEquals("Zu dieser Zeit nicht.", homeTrouble("nas", "verwehrt") { "Zu dieser Zeit nicht." }.second)
        assertEquals(translated("Das hat nicht geklappt."), homeTrouble("nas", "verwehrt") { null }.second)
        // The three reasons the core knows are texts of the app in every language (`refusal.rs`); a missing one would show German.
        val texts = listOf("shared/src/main/assets/texts", "../shared/src/main/assets/texts").map { java.io.File(it) }.first { it.isDirectory }
        for (key in listOf("Zu dieser Zeit darfst du nicht auf Swiftly zugreifen.", "Von diesem Gerät aus darfst du dich nicht anmelden.",
                           "Du bist schon auf so vielen Geräten angemeldet, wie erlaubt ist."))
            for (lang in listOf("de", "en", "ru")) {
                val said = org.json.JSONObject(java.io.File(texts, "$lang.json").readText()).optString(key)
                assertEquals("$lang: $key ($said)", lang == "de", said == key)
                assertFalse("$lang: $key", said.isEmpty())
            }
    }
}

