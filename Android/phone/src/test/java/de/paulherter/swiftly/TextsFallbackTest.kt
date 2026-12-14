package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Texts
import org.junit.Assert.assertEquals
import org.junit.Test

/** A key the device language lacks shows the English text, never the German key. */
class TextsFallbackTest {
    private val english = mapOf(
        "Abspielen" to "Play",
        "Neu" to "New",
        "%d Folgen" to "%d episodes",
        "%d Folgen#eins" to "%d episode",
    )

    @Test fun missingKeyFallsBackToEnglish() {
        Texts.install(english, mapOf("Abspielen" to "Играть"))
        assertEquals("Играть", Texts.text("Abspielen"))
        assertEquals("New", Texts.text("Neu"))
    }

    @Test fun englishPluralFormsDoNotMixIntoALanguageThatHasTheText() {
        Texts.install(english, mapOf("%d Folgen" to "%d серий"))
        // The plural lookup for a count finds no `#eins` of English next to the Russian text.
        assertEquals("5 серий", Texts.text("%lld Folgen", 5))
    }

    @Test fun englishAloneStillWorks() {
        Texts.install(english, emptyMap())
        assertEquals("3 episodes", Texts.text("%lld Folgen", 3))
    }

    @Test fun keyIsTheLastResort() {
        Texts.install(english, emptyMap())
        assertEquals("Unbekannt", Texts.text("Unbekannt"))
    }
}
