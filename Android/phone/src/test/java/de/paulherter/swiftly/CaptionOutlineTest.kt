package de.paulherter.swiftly

import android.content.Context
import android.graphics.Color
import androidx.test.core.app.ApplicationProvider
import org.json.JSONObject
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Thin letters inside a thick outline (reported again after the Apple fix): the Latin outline pass was drawn over the
 * fill, so its inner half covered the letters. The outline must lie outside the letters: the fill keeps (nearly) all of its
 * pixels whatever the outline thickness.
 */
@RunWith(RobolectricTestRunner::class)
// Native graphics run in a sandbox of their own: with the real application it would load the core a second time and take the callbacks
// of every test that comes after in the other sandbox (whether they went red depended on the order).
@Config(sdk = [34], application = android.app.Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class CaptionOutlineTest {
    private fun fillPixels(thickness: Int, line: String): Int {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val view = TextCaptionView(context)
        view.apply(JSONObject().put("edge", if (thickness > 0) "outline" else "none").put("thickness", thickness)
            .put("rgb", 0xFFFFFF).put("fraction", 0.08))
        view.setCues(listOf(line))
        val bmp = view.renderOn(Color.rgb(40, 90, 160), 1280, 720)
        var white = 0
        for (y in 0 until bmp.height) for (x in 0 until bmp.width) {
            val c = bmp.getPixel(x, y)
            if (Color.red(c) > 245 && Color.green(c) > 245 && Color.blue(c) > 245) white++
        }
        return white
    }

    @Test fun aThickOutlineLeavesTheLettersWhole() {
        for (line in listOf("Hörst du das auch?", "Il bambino mangia", "Why don't we go to...")) {
            val plain = fillPixels(0, line)
            assertTrue("no letters drawn for '$line'", plain > 500)
            for (thickness in listOf(3, 6, 10)) {
                val outlined = fillPixels(thickness, line)
                assertTrue("'$line' outline $thickness: $outlined of $plain fill pixels left", outlined >= plain * 0.95)
            }
        }
    }
}
