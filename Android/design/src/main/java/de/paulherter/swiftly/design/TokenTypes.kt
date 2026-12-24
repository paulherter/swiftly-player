// Twin of Packages/SwiftlyDesign/Sources/SwiftlyDesign/TokenTypes.swift: the value types the generated tokens use.
package de.paulherter.swiftly.design

import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI

/** A colour as 0xRRGGBB plus alpha; the app is dark only, so [color] is the dark value. */
data class ColorToken(val light: Int, val dark: Int, val alpha: Float) {
    val color: Color get() = Color(red = (dark shr 16 and 0xFF) / 255f, green = (dark shr 8 and 0xFF) / 255f, blue = (dark and 0xFF) / 255f, alpha = alpha)
    fun color(alpha: Float): Color = color.copy(alpha = alpha)
}

enum class TypeWeight(val fontWeight: FontWeight) {
    Regular(FontWeight.Normal), Medium(FontWeight.Medium), Semibold(FontWeight.SemiBold), Bold(FontWeight.Bold), Extrabold(FontWeight.ExtraBold)
}

/** Size and line height in points (sp on Android), tracking in points (converted to em by [SwiftlyType]). */
data class TypeToken(val size: Float, val weight: TypeWeight, val tracking: Float, val lineHeight: Float)

/**
 * A SwiftUI spring `spring(response:dampingFraction:)`. Compose wants stiffness and damping ratio:
 * stiffness = (2π / response)², dampingRatio = damping (same mass 1). [exitResponse] is the faster spring for leaving.
 */
data class MotionToken(val response: Float, val damping: Float, val exitResponse: Float? = null, val scale: Float? = null) {
    fun <T> spec(exit: Boolean = false, visibilityThreshold: T? = null): FiniteAnimationSpec<T> {
        val r = if (exit) exitResponse ?: response else response
        if (r <= 0f) return spring(stiffness = Spring.StiffnessHigh * 100, visibilityThreshold = visibilityThreshold)
        val stiffness = ((2 * PI / r) * (2 * PI / r)).toFloat()
        return spring(dampingRatio = damping, stiffness = stiffness, visibilityThreshold = visibilityThreshold)
    }
}

data class ShadowToken(val color: Int, val alpha: Float, val blur: Float, val y: Float) {
    val colorToken: ColorToken get() = ColorToken(color, color, alpha)
    val blurDp: Dp get() = blur.dp
}

data class ToneStop(val at: Float, val alpha: Float)

/** A blur: radius in points, the edge blur's height, layers and mask ramp, and the tone gradient laid over it. */
data class BlurToken(val radius: Float, val saturate: Float, val height: Float, val layers: Int, val maskRamp: Float, val tone: List<ToneStop>)

data class BackdropStop(val at: Float, val alpha: Float)

/** Points to dp: on Android 1 pt of the iPhone design is 1 dp. */
val Float.pt: Dp get() = this.dp

/** Zero length without typing a number in a part: `Dp.Zero`. */
val Dp.Companion.Zero: Dp get() = Dp(0f)
