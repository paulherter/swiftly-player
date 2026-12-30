// Twin of Parts/TVLook.swift: the Apple TV's look of Player and Music, in one list for both apps, so the bar, the corners and the
// light glass are the same thing on both televisions. Numbers are tvOS points on 1920 x 1080; Android TV lays out in half of them,
// so a page takes them through [dp].
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens

object SwiftlyTvLook {
    /** tvOS points to Android TV dp. */
    fun dp(points: Float): Dp = (points / SwiftlyTokens.TV.factor).dp

    // MARK: Corners (the radius `smoothRoundedShape` takes)
    const val poster = 30f
    /** A 16:9 tile, a cover in a row or a grid. */
    const val tile = 36f
    /** A card of "Weiterhören" or a genre, a panel, a menu. */
    const val card = 40f
    /** The cover inside a "Weiterhören" card and inside a genre card. */
    const val cardCover = 26f
    const val genreCover = 28f
    /** The one large cover of a page. */
    const val sleeve = 48f
    /** "Abspielen": 80 high in the Player, 88 high in Music. */
    const val play = 26f
    const val playWide = 29f
    /** A row of songs or settings, and the cover inside a song row. */
    const val row = 29f
    const val rowCover = 17f
    /** The box around rows, [groupEdge] inside. */
    const val group = 39f
    const val groupEdge = 10f
    const val menuRow = 28f
    const val keyboard = 52f
    const val key = 21f
    /** A programme in the Live TV guide. */
    const val guideCell = 28f
    /** A smaller grey button (56 to 66 high): the roundness of "Abspielen" at its height. */
    const val button = 22f
    /** The small box around stars and age rating (48 high): the same roundness again at its height (`badge` on the Apple TV). */
    const val fact = 18f

    // MARK: Heights of the buttons
    const val playHeight = 80f
    const val statusHeight = 88f

    // MARK: Bar
    const val barHeight = 72f
    const val barInset = 5f
    const val tabHeight = barHeight - 2 * barInset
    const val tabLeading = 24f
    const val tabTrailing = 28f
    const val tabGap = 13f
    const val tabGlyph = 32f
    const val tabLabel = 28f
    const val tabLine = 34f
    const val tabRest = 0.72f
    /** The open tab, the chosen filter. */
    const val tabOpen = 0.16f
    const val chipChosen = 0.24f
    /** Between the badge, the bookmark and the profile picture beside the bar. */
    const val barSideGap = 12f

    // MARK: Light glass
    /** The glass on a coloured ground: white at this strength, no added colour. */
    const val coverGlass = 0.12f
    /** A resting card on the page's ground. */
    const val cardRest = 0.09f

    // MARK: The mark at a picture's top right
    const val markWidth = 52f
    const val markHeight = 44f
    const val markCorner = 15f
    /** From the picture's edges, so the rounder corner does not cut the mark. */
    const val markInset = 14f

    // MARK: Menus
    const val menuInset = 12f
    const val menuRowHeight = 76f
    /** How dark the page behind an open menu is. */
    const val menuVeil = 0.32f

    // MARK: "Wer schaut?", "Wer hört?"
    const val person = 222f
    /** The column a person's picture and name stand in, and the gap to the next. */
    const val personField = 246f
    const val personGap = 36f
    const val personFocus = 1.06f
    /** Everybody the focus is not on. */
    const val personRest = 0.72f
}

/**
 * **The lighter glass on a cover's ground** ("Abspielen" at rest). The normal glass looks grey and solid on a warm colour; this one
 * only lifts the colour behind it. Flat like all our glass: no shadow, no bulge, the hairline alone. No blur on the TV.
 */
fun Modifier.swiftlyCoverGlass(shape: Shape): Modifier = composed {
    clip(shape).background(SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyTvLook.coverGlass), shape)
        .border(SwiftlyGlass.rimWidth(), SwiftlyGlass.rim(false), shape)
}

/** **The one glass bar** of the TV's top bar around its tabs. */
fun Modifier.swiftlyTvBar(): Modifier =
    height(SwiftlyTvLook.dp(SwiftlyTvLook.barHeight)).swiftlyGlass(SwiftlyGlass.Level.Knopf, CircleShape).padding(SwiftlyTvLook.dp(SwiftlyTvLook.barInset))
