package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.SeerrBadgeMark
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.parts.SwiftlyTileBadgePlate
import de.paulherter.swiftly.design.parts.SwiftlyTileCaptionRules
import de.paulherter.swiftly.design.parts.SwiftlyTileTheme
import de.paulherter.swiftly.design.parts.TileCheckmark
import de.paulherter.swiftly.design.parts.partText
import de.paulherter.swiftly.rustcore.SeerrBadge
import de.paulherter.swiftly.rustcore.SeerrTileCard
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tmdbImage

/**
 * What a cover can carry at its top right, **one block for every tile on the TV** (tvOS: `SwiftlyTileBadgeView` for the watched
 * tick and the words, `SeerrBadgeCapsule` for a Seerr state, both on `SwiftlyTileBadgePlate`). Search, "Ähnliches", the film and series
 * grids and the Seerr pages all draw their mark through [TvCoverBadge]; none of them has a plate of its own.
 */
sealed interface TvCoverMark {
    /** Watched. */
    data object Tick : TvCoverMark
    /** "N offen": episodes still to watch. */
    data class Opened(val count: Int) : TvCoverMark
    /** "N Staffeln". */
    data class Seasons(val count: Int) : TvCoverMark
    /** A Seerr state: the core's badge (symbol, short word, kind). A title that can be requested is the plus. */
    data class Seerr(val badge: SeerrBadge) : TvCoverMark
}

/** The core's tile mark (`gesehen`, `offen`, `staffeln`) as a cover mark; `null` where the tile carries none. */
fun tvCoverMark(mark: String?, count: Int): TvCoverMark? = when (mark) {
    "gesehen" -> TvCoverMark.Tick
    "offen" -> TvCoverMark.Opened(count)
    "staffeln" -> TvCoverMark.Seasons(count)
    else -> null
}

/**
 * tvOS `SwiftlyTileMetrics.badgeFactor(.tv)` is 1.7 in points; the TV lays out in dp at half of the points, so the plate is 0.85 of the
 * package's phone-sized plate. Every mark takes it, the Seerr state too, so they are one size.
 */
private const val BADGE_FACTOR = 1.7f * 0.5f

/**
 * The mark itself, in its corner: the plate's own size and the tile's inset (`SwiftlyTileTheme.badgeInset`, 6 pt, here halved). The
 * caller puts it at the picture's top right; the tile's focus growth carries it along.
 */
@Composable
fun TvCoverBadge(mark: TvCoverMark, modifier: Modifier = Modifier) {
    val factor = BADGE_FACTOR
    val token = SwiftlyTileCaptionRules.scaled(SwiftlyTokens.TypeScale.captionStrong, factor)
    val ink = SwiftlyTokens.Colors.textPrimary.color
    SwiftlyTileBadgePlate(factor, modifier.padding((SwiftlyTileTheme.badgeInset * 0.5f).dp)) {
        when (mark) {
            // The package's bold drawn check, as tvOS `SwiftlyTileBadgeView` (SF checkmark, bold): the icon set's outline check read thin.
            TvCoverMark.Tick -> TileCheckmark(token.size, ink)
            is TvCoverMark.Opened -> BadgeWord(translated("%lld offen", mark.count), token, ink)
            is TvCoverMark.Seasons -> BadgeWord(if (mark.count == 1) translated("1 Staffel") else translated("%lld Staffeln", mark.count), token, ink)
            is TvCoverMark.Seerr -> {
                val b = mark.badge
                // A short word takes a dot in the state colour; without one (or for "+") the state's own symbol stands (tvOS `SeerrBadgeCapsule`).
                if (b.word.isNotEmpty() && b.word != "+") {
                    Box(Modifier.size(((SwiftlyTokens.Spacing.xs + 2) * factor).dp).background(SeerrBadgeMark.color(b.kind), CircleShape))
                    BadgeWord(b.word, token, ink)
                } else {
                    Symbol(SeerrBadgeMark.glyph(b.kind), (13f * factor).dp, color = SeerrBadgeMark.color(b.kind), strength = Strength.Bold)
                }
            }
        }
    }
}

@Composable
private fun BadgeWord(text: String, token: TypeToken, ink: Color) {
    Text(text, style = partText(token).copy(color = ink), maxLines = 1, overflow = TextOverflow.Clip)
}

/**
 * **A Seerr title as a tile** (tvOS `SwiftlyTile(card:)`): the cover in full colour, never dimmed, the Seerr state at its top right (the
 * plus for a title that can be requested), "year · Film" or "year · Serie" below. Search and every "Ähnliches" row draw it.
 */
@Composable
fun TvSeerrTile(t: SeerrTileCard, modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    val art = translated(if (t.art == "tv") "Serie" else "Film")
    TvTile(tmdbImage(t.poster, 342), t.title, listOfNotNull(t.year?.toString(), art).joinToString(" · "),
           modifier = modifier, progress = t.badge?.progress?.toDouble(), focusChanged = focusChanged,
           trailingCorner = t.badge?.let { b -> { TvCoverBadge(TvCoverMark.Seerr(b)) } }, perform = perform)
}
