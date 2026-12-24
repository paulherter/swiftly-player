package de.paulherter.swiftly.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.LocalSwiftlyDevice
import de.paulherter.swiftly.design.parts.LocalSwiftlyHaze
import de.paulherter.swiftly.design.parts.LocalSwiftlyOverVideo
import de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerPicture
import de.paulherter.swiftly.design.parts.SwiftlyDevice
import de.paulherter.swiftly.design.parts.SwiftlyGlass
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture
import de.paulherter.swiftly.design.parts.swiftlyGlass
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeSource
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import kotlin.math.abs

/**
 * Glass over a film (twin of Apple's `SwiftlyVideoGlass`): one dark tint and no blend layers. The video is a surface of its own, so the
 * group the glass fades in is a see-through layer with nothing behind it; blend layers paint their bare grey there (F-241).
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-port-night-420dpi")
class VideoGlassTest {
    @get:Rule val rule = createComposeRule()

    /** Grey 0x29 at 0.82, the tint without a blur, on [ground] (0..255). */
    private fun tinted(ground: Float, presence: Float = 1f) = ground + (0x29 - ground) * 0.82f * presence

    private fun assertNear(expected: Float, actual: Int, what: String) =
        assertTrue("$what: expected $expected but was $actual", abs(expected - actual) <= 3f)

    @Test fun overAnyFilmTheGlassIsOneDarkTint() {
        val films = listOf(0, 128, 255)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv, LocalSwiftlyOverVideo provides true) {
                Row(Modifier.size(180.dp, 60.dp).testTag("scene")) {
                    for (f in films) Box(Modifier.size(60.dp).background(Color(f, f, f))) {
                        Box(Modifier.size(60.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                            .swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape))
                    }
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        films.forEachIndexed { i, f ->
            assertNear(tinted(f.toFloat()), image[image.width * (2 * i + 1) / 6, image.height / 2].toArgb() shr 16 and 0xFF, "film $f")
        }
    }

    /** Fades out, turns round half way, comes back and goes: [glass] in a see-through layer with nothing behind it, over black. */
    private fun fades(device: SwiftlyDevice, glass: Modifier.() -> Modifier) {
        val presence = mutableFloatStateOf(1f)
        val noCopy = mutableStateOf<SwiftlyPlayerPicture?>(null)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides device, LocalSwiftlyOverVideo provides true,
                LocalSwiftlyPlayerPicture provides (if (device == SwiftlyDevice.Tv) null else noCopy)) {
                Box(Modifier.size(120.dp).background(Color.Black).testTag("scene")) {
                    Box(Modifier.size(120.dp).graphicsLayer { alpha = presence.floatValue; compositingStrategy = CompositingStrategy.Offscreen }) {
                        Box(Modifier.size(120.dp).glass())
                    }
                }
            }
        }
        fun plate(p: Float): Int {
            presence.floatValue = p
            rule.waitForIdle()
            val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
            return image[image.width / 2, image.height / 2].toArgb() shr 16 and 0xFF
        }
        val rest = plate(1f)
        for (p in listOf(0.9f, 0.7f, 0.5f, 0.3f, 0.5f, 0.8f, 1f, 0.6f, 0.4f, 0.2f, 0.1f, 0.02f)) {
            val seen = plate(p)
            assertTrue("presence $p: $seen is lighter than at rest ($rest)", seen <= rest)
            assertNear(tinted(0f, p), seen, "presence $p")
        }
        assertEquals("gone", 0, plate(0f))
    }

    @Test fun theTvsButtonFadesOnOneCurve() = fades(SwiftlyDevice.Tv) { swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape) }

    @Test fun thePhonesButtonFadesOnOneCurve() = fades(SwiftlyDevice.Phone) { swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape, overPicture = true) }

    /** The hand-over box in the player before the first copy of the picture: the blend layers read "nothing" and drew an opaque plate. */
    @Test fun aBoxInThePlayerFadesOnOneCurve() = fades(SwiftlyDevice.Phone) { swiftlyGlass(SwiftlyGlass.Level.Menue, RectangleShape) }

    /** Tabs and chips on the phone player's sheet: they blur the sheet's copy of the picture and take the lighter tint; on a page all stays. */
    @Test fun aChipOnThePlayersSheetIsPlainToo() {
        rule.setContent {
            val haze = remember { HazeState() }
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Phone, LocalSwiftlyHaze provides haze) {
                Box(Modifier.size(120.dp, 60.dp).testTag("scene")) {
                    Box(Modifier.size(120.dp, 60.dp).hazeSource(haze).background(Color.Black))
                    Row {
                        CompositionLocalProvider(LocalSwiftlyOverVideo provides true) { Box(Modifier.size(60.dp).swiftlyGlass(SwiftlyGlass.Level.Chip, RectangleShape)) }
                        Box(Modifier.size(60.dp).swiftlyGlass(SwiftlyGlass.Level.Chip, RectangleShape))
                    }
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        fun at(x: Int) = image[x, image.height / 2].toArgb() shr 16 and 0xFF
        assertNear(0x29 * 0.675f, at(image.width / 4), "chip in the player")
        assertNear(GlassRecipeTest.recipe(0f) { (it.dark shr 16 and 0xFF) / 255f } * 255, at(image.width * 3 / 4), "chip on a page")
    }
}
