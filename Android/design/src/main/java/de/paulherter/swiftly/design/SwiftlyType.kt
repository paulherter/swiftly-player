// Twin of Fonts.swift and AppFont.onestTracking: Onest (variable) for every text, set from a TypeToken.
package de.paulherter.swiftly.design

import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

object SwiftlyType {
    private val weights = listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold, FontWeight.ExtraBold)

    /** One variable file, one instance per weight the tokens use (Compose picks by weight). */
    val onest: FontFamily = FontFamily(weights.map { w ->
        Font(R.font.onest_variable, weight = w, variationSettings = FontVariation.Settings(FontVariation.weight(w.weight)))
    })

    /** Tracking in points becomes em at the token's size (SwiftUI `.tracking` is absolute points). */
    private fun tracking(t: TypeToken): TextUnit = if (t.size == 0f) 0.em else (t.tracking / t.size).em

    /**
     * The text style of a token. [fixed] (tiles, bars, player) ignores the system font scale like `swiftlyTextFixed`;
     * the default grows with it like `swiftlyText` (Dynamic Type). A fixed size goes through [density]: from Android 14 on the system
     * enlarges big text less than small text, so dividing by the font scale drew the 33 pt page title at about 29 with a scale of 1.15.
     */
    fun style(t: TypeToken, fixed: Boolean = false, density: Density = Density(1f)): TextStyle {
        fun size(points: Float): TextUnit = if (fixed) with(density) { points.dp.toSp() } else points.sp
        return TextStyle(
            fontFamily = onest, fontWeight = t.weight.fontWeight,
            fontSize = size(t.size), letterSpacing = tracking(t),
            lineHeight = size(t.lineHeight),
            lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
        )
    }

    /** A plain size and weight (the app's `Font.app(size, weight)`), with the Onest tracking of the token of that size and weight. */
    fun plain(size: Float, weight: TypeWeight, fixed: Boolean = false, density: Density = Density(1f)): TextStyle {
        val match = SwiftlyTokens.TypeScale.all.firstOrNull { it.size == size && it.weight == weight }
        return style(match ?: TypeToken(size, weight, 0f, Math.round(size * 1.21f).toFloat()), fixed, density)
    }
}

/** Every type token, for the tracking lookup (same list as AppFont.onestTracking). */
val SwiftlyTokens.TypeScale.all: List<TypeToken>
    get() = listOf(titlePerson, titleLarge, headingSection, headingRail, headingState, headingCategory, headingStateInline,
        labelField, labelAccount, labelRow, labelPrimary, bodyDefault, labelLink, labelButton,
        labelNotice, labelChip, labelActionSmall, labelMiniTitle, labelTile, labelGroup,
        captionDefault, captionSmall, labelIndex, labelTab,
        labelMicroTitle, labelMeta, labelMetaStrong, captionMedium, captionStrong, bodySmall,
        labelRowMedium, labelFieldMedium, headingSectionSmall)

@Composable
@ReadOnlyComposable
fun swiftlyText(t: TypeToken, fixed: Boolean = false): TextStyle =
    SwiftlyType.style(t, fixed, androidx.compose.ui.platform.LocalDensity.current)
