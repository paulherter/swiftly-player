package de.paulherter.swiftly.tv

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/** "Wähl deinen Look" on the television against `TVLooks.swift`: the page had stayed on an older state than the Apple TV's. */
class TvLooksPageTest {
    private val page = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvLooks.kt") }.first { it.isFile }.readText()
        .substringAfter("private fun TvLooksPage(").substringBefore("// MARK: - Buy page (Play)")

    @Test fun theGlowOffersNoneDynamicAndColour() {
        for ((id, name) in listOf("none" to "Aus", "off" to "Dynamisch", "soft" to "Farbe")) assertTrue(name, "\"$id\" to \"$name\"" in page)
        assertTrue("no older names", listOf("Kräftig", "Sanft").none { "\"$it\"" in page })
    }

    @Test fun theSeasonsExtraCanBeSwitched() {
        assertTrue("looks.seasonActive(look)" in page)
        assertTrue("looks.setEffects(!looks.effectsOn.value)" in page)
    }

    @Test fun theLockIsTheSolidOneOfThePhone() {
        assertTrue(Regex("""Symbol\(Glyph\.Padlock[^\n]*filled = true""").containsMatchIn(page))
    }

    @Test fun aFocusedListRowIsWhiteWithDarkType() {
        val style = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvStyle.kt") }.first { it.isFile }.readText()
        val row = style.substringAfter("fun TvRow(").substringBefore("\n}\n")
        assertTrue("the surface", "tvRowSurface(focus)" in row)
        assertTrue("the ink", "tvRowInk(focus, textColor)" in row)
    }
}
