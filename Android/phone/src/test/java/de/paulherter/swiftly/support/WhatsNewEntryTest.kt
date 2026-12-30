package de.paulherter.swiftly.support

import de.paulherter.swiftly.shared.Glyph
import org.junit.Assert.assertEquals
import org.junit.Test

class WhatsNewEntryTest {
    @Test fun everyMarkOf120HasAGlyphOfItsOwn() {
        assertEquals(Glyph.PlayTv, whatsNewGlyph("play.tv"))
        assertEquals(Glyph.Palette, whatsNewGlyph("paintpalette"))
        assertEquals(Glyph.Laptop, whatsNewGlyph("laptopcomputer"))
        assertEquals(Glyph.FastForward, whatsNewGlyph("goforward"))
        assertEquals("an unknown one keeps the checkmark", Glyph.Checkmark, whatsNewGlyph("something.new"))
    }
}
