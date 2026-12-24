package de.paulherter.swiftly.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.LocalSwiftlyDevice
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlassGround
import de.paulherter.swiftly.design.parts.LocalSwiftlyOverVideo
import de.paulherter.swiftly.design.parts.SwiftlyDevice
import de.paulherter.swiftly.design.parts.SwiftlyGlass
import de.paulherter.swiftly.design.parts.swiftlyGlass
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
 * The one glass (twin of Glass.swift): the recipe's tint, multiply, bright knee, darken cap and light breath, read from real pixels of the
 * glass over a flat backdrop. Drawn for the TV device, whose glass has no blur and so shows the layers over the page as they are.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-port-night-420dpi")
class GlassRecipeTest {
    @get:Rule val rule = createComposeRule()

    companion object {
        /** Glass over a film without a blur: grey 0x29 at 0.82, nothing else (`SwiftlyVideoGlass`). */
        fun overFilm(film: Float) = film + (0x29 / 255f - film) * 0.82f

        /** The recipe on one channel (0..1) of a backdrop, the Swift way: the blur material's grey, tint over it, multiply, the bright knee (color dodge, overlay), darken to the cap, then the light breath. */
        fun recipe(backdrop: Float, knee: Boolean = true, channel: (ColorToken) -> Float): Float {
            val tint = SwiftlyTokens.Colors.glassButton
            val a = tint.alpha
            val material = SwiftlyGlass.glassMaterial
            val lit = material.red * material.alpha + backdrop * (1 - material.alpha)
            var v = channel(tint) * a + lit * (1 - a)
            v *= channel(SwiftlyTokens.Colors.glassMultiply)
            if (knee) {
                v = minOf(1f, v / (1 - channel(SwiftlyTokens.Colors.glassBrightScale)))
                val k = channel(SwiftlyTokens.Colors.glassBrightKnee)
                v = if (v <= 0.5f) 2 * v * k else 1 - 2 * (1 - v) * (1 - k)
            }
            v = minOf(v, channel(SwiftlyTokens.Colors.glassDarkenCap))
            val lift = SwiftlyTokens.Colors.glassLift
            return channel(lift) * lift.alpha + v * (1 - lift.alpha)
        }
    }

    private fun red(t: ColorToken) = (t.dark shr 16 and 0xFF) / 255f

    private fun glassPixel(level: SwiftlyGlass.Level, backdrop: Color): Int {
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv) {
                Box(Modifier.size(120.dp).background(backdrop).testTag("scene")) {
                    Box(Modifier.size(120.dp).swiftlyGlass(level, RectangleShape))
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        // The middle of the box, far from the rim.
        return image[image.width / 2, image.height / 2].toArgb() shr 16 and 0xFF
    }

    private fun assertNear(expected: Float, actual: Int, what: String) =
        assertTrue("$what: expected ${(expected * 255).toInt()} but was $actual", abs(expected * 255 - actual) <= 3f)

    @Test fun glassOverWhiteIsTamedByTheCap() {
        val got = glassPixel(SwiftlyGlass.Level.Knopf, Color.White)
        assertNear(recipe(1f, channel = ::red), got, "button glass over white")
        // The cap, not the tint, decides over a bright page: nowhere near the white backdrop.
        assertTrue(got < 120)
    }

    @Test fun glassOverBlackStandsOutByTheLift() {
        val got = glassPixel(SwiftlyGlass.Level.Chip, Color.Black)
        assertNear(recipe(0f, channel = ::red), got, "chip glass over black")
        assertTrue("a button must lift off a black page", got > 20)
    }

    @Test fun glassOverABrightHeaderIsNoDarkHole() {
        // The bright header of the Apple measurement (backdrop 233: button 91 without the knee and with the old cap, 114 with it).
        val got = glassPixel(SwiftlyGlass.Level.Knopf, Color(233, 233, 233))
        assertNear(recipe(233 / 255f, channel = ::red), got, "button glass over a bright header")
        assertTrue("the knee must let a bright header through (was $got)", got >= 110)
    }

    @Test fun glassMatchesTheIPhoneMeasurements() {
        // iPhone 17, 21.12.: backdrop to glass, 0..255.
        val measured = listOf(9 to 36, 19 to 39, 144 to 66, 233 to 114)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv) {
                Row(Modifier.size(240.dp, 60.dp).testTag("scene")) {
                    for ((b, _) in measured) Box(Modifier.size(60.dp).background(Color(b, b, b))) {
                        Box(Modifier.size(60.dp).swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape))
                    }
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        measured.forEachIndexed { i, (b, glass) ->
            assertNear(glass / 255f, image[image.width * (2 * i + 1) / 8, image.height / 2].toArgb() shr 16 and 0xFF, "iPhone, backdrop $b")
        }
    }

    @Test fun kneeLeavesAMediumBackdropAlone() {
        // Just below the knee: the two layers cancel out, the pixel is the recipe without them.
        val backdrop = 128
        val got = glassPixel(SwiftlyGlass.Level.Knopf, Color(backdrop, backdrop, backdrop))
        assertNear(recipe(backdrop / 255f, knee = false, channel = ::red), got, "button glass over a medium backdrop")
    }

    @Test fun whiteTextOnTheBrightestGlassIsReadable() {
        val got = glassPixel(SwiftlyGlass.Level.Knopf, Color.White) / 255f
        val linear = if (got <= 0.04045f) got / 12.92f else Math.pow((got + 0.055) / 1.055, 2.4).toFloat()
        val contrast = 1.05f / (linear + 0.05f)
        assertTrue("white on glass over white: $contrast", contrast >= 4.5f)
    }

    @Test fun overAVideoSurfaceThePictureShowsThrough() {
        // The player's window is see-through, the video lies under it: the glass draws into a transparent layer of its own.
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv, LocalSwiftlyOverVideo provides true) {
                Row(Modifier.size(240.dp, 120.dp).testTag("scene")) {
                    for (video in listOf(Color.Black, Color(128, 128, 128))) Box(Modifier.size(120.dp).background(video)) {
                        Box(Modifier.size(120.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
                            .swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape))
                    }
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        fun at(x: Int) = image[x, image.height / 2].toArgb() shr 16 and 0xFF
        assertNear(overFilm(0f), at(image.width / 4), "glass over a dark video")
        assertNear(overFilm(128 / 255f), at(image.width * 3 / 4), "glass over a medium video")
    }

    @Test fun withoutACopyOfThePictureTheGlassHasNoEdgeWhereTheVideoEnds() {
        // 22.12.: the bar's first pill was darker on its left, up to the edge of the video, and the hand-over button lighter than the X beside
        // the video. The player's window is black beside the video and see-through over it; a black video has no copy to blur.
        val copy = androidx.compose.runtime.mutableStateOf<de.paulherter.swiftly.design.parts.SwiftlyPlayerPicture?>(null)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Phone,
                de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerPicture provides copy) {
                Box(Modifier.size(240.dp, 120.dp).background(Color.Black).testTag("scene")) {
                    Box(Modifier.size(240.dp, 120.dp).graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
                        Box(Modifier.size(120.dp).background(Color.Black))
                        Box(Modifier.size(240.dp, 120.dp).swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape, overPicture = true))
                    }
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        fun at(x: Int) = image[x, image.height / 2].toArgb() shr 16 and 0xFF
        assertNear(overFilm(0f), at(image.width / 4), "glass beside the video")
        assertNear(overFilm(0f), at(image.width * 3 / 4), "glass over a black video")
    }

    @Test fun oneGlassSameForButtonsAndMenus() {
        // Both levels side by side in one scene (a rule takes one setContent per test).
        val backdrop = Color(0.1f, 0.1f, 0.1f)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv) {
                Row(Modifier.size(240.dp, 120.dp).background(backdrop).testTag("scene")) {
                    Box(Modifier.size(120.dp).swiftlyGlass(SwiftlyGlass.Level.Knopf, RectangleShape))
                    Box(Modifier.size(120.dp).swiftlyGlass(SwiftlyGlass.Level.Menue, RectangleShape))
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        val button = image[image.width / 4, image.height / 2].toArgb() shr 16 and 0xFF
        val menu = image[image.width * 3 / 4, image.height / 2].toArgb() shr 16 and 0xFF
        assertEquals("buttons, chips, menus and sheets share one recipe", button.toFloat(), menu.toFloat(), 1f)
    }

    @Test fun aCardUnderTheGlassIsABackdropLikeAnyOther() {
        // On touch, glass on a card (a sheet from below) and glass on the player's picture take the same material and recipe as on a page.
        val card = Color(28, 28, 30)
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Phone, LocalSwiftlyGlassGround provides card) {
                Row(Modifier.size(240.dp, 120.dp).background(card).testTag("scene")) {
                    Box(Modifier.size(120.dp).swiftlyGlass(SwiftlyGlass.Level.Chip, RectangleShape))
                    Box(Modifier.size(120.dp).swiftlyGlass(SwiftlyGlass.Level.Blatt, RectangleShape))
                }
            }
        }
        rule.waitForIdle()
        val image = rule.onNodeWithTag("scene").captureToImage().toPixelMap()
        fun at(x: Int) = image[x, image.height / 2].toArgb() shr 16 and 0xFF
        assertNear(recipe(28 / 255f, channel = ::red), at(image.width / 4), "chip on a card")
        assertNear(recipe(28 / 255f, channel = ::red), at(image.width * 3 / 4), "sheet on a card")
    }

    @Test fun levelsShareTheOneTint() {
        val one = SwiftlyTokens.Colors.glassButton
        for (level in listOf(SwiftlyGlass.Level.Knopf, SwiftlyGlass.Level.Chip, SwiftlyGlass.Level.Menue, SwiftlyGlass.Level.Blatt)) {
            assertEquals(level.name, one, level.tint)
            assertTrue(level.name, level.shared)
        }
        // Only the player's full-screen menu keeps the sheet tint and none of the backdrop layers.
        assertEquals(SwiftlyTokens.Colors.glassSheet, SwiftlyGlass.Level.Vollbild.tint)
        assertTrue(!SwiftlyGlass.Level.Vollbild.shared)
    }

    @Test fun textOnGlassIsPureWhite() {
        val t = SwiftlyTokens.Colors.textOnGlass
        assertEquals(0xFFFFFF, t.dark)
        assertEquals(1f, t.alpha, 0f)
    }

    @Test fun radiiFollowTheTokens() {
        assertEquals(22f, SwiftlyTokens.Radius.group, 0f)
        assertEquals(22f, SwiftlyTokens.Radius.field, 0f)
        assertEquals(36f, SwiftlyTokens.TV.Radius.group, 0f)
        assertEquals(36f, SwiftlyTokens.TV.Radius.field, 0f)
    }

    @Test fun rimIsHalfADpOnTouchAndOneDpOnTv() {
        var touch = 0f; var tv = 0f
        rule.setContent {
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Phone) { touch = SwiftlyGlass.rimWidth().value }
            CompositionLocalProvider(LocalSwiftlyDevice provides SwiftlyDevice.Tv) { tv = SwiftlyGlass.rimWidth().value }
        }
        rule.waitForIdle()
        assertEquals(0.5f, touch, 0f)
        // tvOS 2 pt, halved for Android TV's dp.
        assertEquals(1f, tv, 0f)
    }

    @Test fun focusMotionHasItsOwnShortReducedFade() {
        assertEquals(0.14f, SwiftlyMotion.token(SwiftlyMotion.Role.Focus).response, 0f)
        assertEquals(0.1f, SwiftlyLook.Motion.tvFocus.reduced?.response)
    }
}
