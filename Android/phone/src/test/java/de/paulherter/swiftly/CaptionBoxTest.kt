package de.paulherter.swiftly

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import androidx.test.core.app.ApplicationProvider
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * The caption box is ONE surface (iPhone: `SubtitleOverlay.boxPath`): two lines that meet leave no darker or lighter seam between them
 * and the corners are round.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class CaptionBoxTest {
    /** Two letters far apart: the middle of the line is empty, so a column there meets only the box (the corners round off at the ends). */
    private val GAP = "I" + " ".repeat(40) + "I"
    private val ground = Color.rgb(200, 120, 40)
    private val w = 1280
    private val h = 720

    private fun render(lines: List<String>): Bitmap {
        val view = TextCaptionView(ApplicationProvider.getApplicationContext<Context>())
        view.apply(JSONObject().put("edge", "none").put("rgb", 0xFFFFFF).put("fraction", 0.0625 * 0.82).put("background", true).put("boxAlpha", 128))
        view.setCues(listOf(lines.joinToString("\n")))
        return view.renderOn(ground, w, h)
    }

    private fun Bitmap.changedColumn(x: Int): List<Int> = (0 until height).filter { getPixel(x, it) != ground }

    @Test fun twoLinesAreOneBoxWithoutASeam() {
        val bmp = render(listOf(GAP, GAP))
        val size = h * 0.0625f * 0.82f
        // The middle column of the picture: inside the box, between the two letters.
        val at = w / 2
        val column = bmp.changedColumn(at)
        val run = column.last() - column.first() + 1
        assertEquals("the box has a hole in it: $run rows spanned, ${column.size} painted", run, column.size)
        assertTrue("one line high only ($run rows)", run > size * 1.9f)
        // The middle half (the seam is in it); the top and bottom rows carry the edge's anti-aliasing.
        val middle = column.subList(column.size / 4, column.size * 3 / 4)
        val colours = middle.map { y -> y to Integer.toHexString(bmp.getPixel(at, y)) }
        assertEquals("one colour all the way down: $colours", 1, colours.map { it.second }.toSet().size)
        // The box is black at 50 %: half way between the ground and black.
        val c = bmp.getPixel(at, column[column.size / 2])
        assertEquals(100.0, Color.red(c).toDouble(), 2.0)
    }

    @Test fun theCornersAreRound() {
        val bmp = render(listOf("Hörst du das auch?"))
        val left = (0 until w).first { bmp.changedColumn(it).isNotEmpty() }
        val size = h * 0.0625f * 0.82f
        val edge = bmp.changedColumn(left).size
        val inside = bmp.changedColumn(left + (size * 0.3f).toInt()).size
        assertTrue("the box edge is as tall as its body ($edge against $inside): square corners", edge < inside * 0.85f)
    }
}
