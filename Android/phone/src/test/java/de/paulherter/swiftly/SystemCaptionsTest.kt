package de.paulherter.swiftly

import android.view.accessibility.CaptioningManager
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** "Wie im System": Android's caption settings turned into the facts the player and the preview draw from. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class SystemCaptionsTest {
    private fun saved() = JSONObject("""{"style":"system","rgb":16777215,"raised":true,"keepFileStyle":false,"background":true,"boxAlpha":128}""")

    @Test fun theSystemsColoursEdgeAndSizeAreTaken() {
        val f = SystemCaptions.resolve(saved(), 0.05, 82, 1.5f, SystemCaptions.Style(
            CaptioningManager.CaptionStyle.EDGE_TYPE_DROP_SHADOW, 0xFFFFFF00.toInt(), 0xC0000080.toInt(), 0))
        assertEquals(0xFFFF00, f.getInt("rgb"))
        assertEquals("shadow", f.getString("edge"))
        assertTrue(f.getBoolean("shadow"))
        assertEquals(0.075, f.getDouble("fraction"), 1e-6)
        assertEquals(123, f.getInt("percent"))
        assertEquals(0xC0, f.getInt("boxAlpha"))
        assertEquals(0x000080, f.getInt("boxRgb"))
        // Position and the file switch stay the saved ones.
        assertTrue(f.getBoolean("raised"))
        assertFalse(f.getBoolean("keepFileStyle"))
    }

    @Test fun anOpenValueFallsBackAndAClearBoxIsNone() {
        val f = SystemCaptions.resolve(saved(), 0.05, 82, 1f, SystemCaptions.Style(null, null, 0x00FFFFFF, null))
        assertEquals(0xFFFFFF, f.getInt("rgb"))
        assertEquals("outline", f.getString("edge"))
        assertFalse(f.getBoolean("background"))
    }

    @Test fun theCaptionWindowCountsWhereTheBoxIsClear() {
        val f = SystemCaptions.resolve(saved(), 0.05, 82, 1f, SystemCaptions.Style(
            CaptioningManager.CaptionStyle.EDGE_TYPE_NONE, null, 0, 0xFF101010.toInt()))
        assertTrue(f.getBoolean("background"))
        assertEquals(255, f.getInt("boxAlpha"))
        assertEquals("none", f.getString("edge"))
        assertEquals("off", f.getString("outline"))
    }
}
