package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.BarReader
import de.paulherter.swiftly.rustcore.PictureBars
import de.paulherter.swiftly.rustcore.pictureZoom
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** "Bild: Zoomen" finds the bars burnt into a film and grows the picture by just that much (iOS `LetterboxDetector`; the core's `letterbox`). */
class PictureZoomTest {
    private val none = PictureBars(0.0, 0.0)

    /** A small picture in the host's own colours: [top] and [bottom] black rows of 100, the rest grey of [level]. */
    private fun picture(top: Int, bottom: Int, level: Int = 180): IntArray =
        IntArray(WIDTH * 100) { val y = it / WIDTH; (if (y < top || y >= 100 - bottom) 16 else level) * 0x010101 or (0xFF shl 24) }

    /** What the reader says after these pictures, one every twenty seconds. */
    private fun bars(vararg pictures: IntArray): PictureBars? {
        val reader = BarReader()
        pictures.forEachIndexed { i, p ->
            check(reader.ask(i * 20.0, false)) { "picture $i was not wanted" }
            reader.add(greyPicture(p), WIDTH.toUInt())
        }
        return reader.bars()
    }

    @Test fun barsAreWhatEveryPictureHasInCommon() {
        assertEquals(PictureBars(0.12, 0.13), bars(picture(12, 13), picture(30, 13), picture(12, 40)))
    }

    @Test fun tooFewPicturesOrABlackOneProveNothing() {
        assertNull(bars(picture(12, 12)))
        assertNull(bars(picture(12, 12), picture(12, 12), picture(0, 0, level = 16)))
    }

    @Test fun aHairlineIsNoBarAndADarkSceneIsCapped() {
        assertEquals(none, bars(picture(1, 1), picture(1, 1), picture(1, 1)))
        assertEquals(PictureBars(0.35, 0.35), bars(picture(45, 45), picture(48, 45), picture(45, 45)))
    }

    @Test fun theGreyPictureKeepsWhiteBlackAndTheWeightOfTheColours() {
        val grey = greyPicture(intArrayOf(-1, 0xFF shl 24, 0xFFFF0000.toInt(), 0xFF00FF00.toInt(), 0xFF0000FF.toInt()))
        assertEquals(listOf(255, 0, 76, 149, 28), grey.map { it.toInt() and 0xff })
    }

    @Test fun thePictureGrowsUntilASideOrTheHeightTouches() {
        // 2.39:1 inside 16:9: on a 20:9 phone the sides touch first; on a wider screen the height fills and the sides keep a margin.
        val bars = PictureBars(0.128, 0.128)
        val z = pictureZoom(16 / 9.0, 2400.0, 1080.0, bars)
        assertEquals(2400.0 / 1920.0, z.scale, 1e-9)
        assertEquals(0.0, z.shift, 1e-9)
        val wider = pictureZoom(16 / 9.0, 2700.0, 1080.0, bars)
        assertEquals(1 / 0.744, wider.scale, 1e-9)
    }

    @Test fun nothingGrowsWhereTheSidesTouchAlready() {
        val bars = PictureBars(0.12, 0.12)
        assertEquals(1.0, pictureZoom(16 / 9.0, 1920.0, 1080.0, bars).scale, 1e-9)
        assertEquals(1.0, pictureZoom(16 / 9.0, 1000.0, 1400.0, bars).scale, 1e-9)
        assertEquals(wholePicture, pictureZoom(16 / 9.0, 2400.0, 1080.0, none))
    }

    @Test fun unevenBarsMoveThePictureToTheMiddle() {
        val z = pictureZoom(16 / 9.0, 2700.0, 1080.0, PictureBars(0.20, 0.0))
        assertEquals(1.25, z.scale, 1e-9)
        assertEquals(-0.1 * 1080 * 1.25, z.shift, 1e-6)
    }

    private companion object { const val WIDTH = 64 }
}
