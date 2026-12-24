// Twin of Parts/HeroParallax.swift: the header picture of a film or series page, ONE modifier for both motions:
//  - pulled down past the top it stretches: the top stays at the screen's top, the bottom edge follows the finger;
//  - scrolled up it goes at half the speed of the content (`heroParallaxSpeed`), cut at the picture's own bottom edge.
// Differs from iOS: SwiftUI measures the picture in the scroll view's named space (`visualEffect`); Compose has no such read, so
// the caller hands over `top` (the picture's top edge relative to the scroll area, in points: > 0 pulled down, < 0 scrolled up)
// as a lambda that is read in the layer block (draw phase), which is the same frame as the scroll. `rememberHeroTop` gives it
// for the common scroll containers. The test probes (SWIFTLY_HERO_*) are iOS-only and not ported.
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import kotlin.math.max
import kotlin.math.min

/**
 * The header picture's stretch and parallax.
 * @param height the picture's height (the layout height it is given).
 * @param top the picture's top relative to the scroll area, in points (see the file comment).
 * @param parallax `false` keeps only the stretch (the pad picture that runs out softly on its own).
 */
fun Modifier.swiftlyHeroParallax(height: Dp, top: () -> Float, parallax: Boolean = true): Modifier =
    // Outer: the picture's bottom stays at the frame's bottom; upward nothing is cut (the stretch reaches over the top).
    drawWithContent {
        val reach = SwiftlyPending.heroClipReach.dp.toPx()
        // One pixel short: at some scroll positions the run-out above it covers the last pixel row only in part, and the bright
        // picture showed there as a fine line across the page.
        clipRect(left = -reach, top = -reach, right = size.width + reach, bottom = size.height - 1f) { this@drawWithContent.drawContent() }
    }.graphicsLayer {
        val t = top()
        val stretch = max(0f, t)
        val h = height.value
        val mass = (h + stretch) / max(h, 1f)
        val drift = if (parallax) -min(0f, t) * SwiftlyPending.heroParallaxSpeed else 0f
        transformOrigin = TransformOrigin(0.5f, 1f)
        scaleX = mass
        scaleY = mass
        translationY = drift * density
    }

/**
 * `top` of a plain scroll container (a `Column` with `verticalScroll`): the content moves up by the scroll value, and down past its
 * top by the pull of the scroll view's [band] (`null`: without the stretch).
 */
@Composable
fun rememberHeroTop(scroll: ScrollState, band: SwiftlyRubberBand? = null): () -> Float {
    val density = LocalDensity.current.density
    return remember(scroll, band, density) { { ((band?.pulledDown ?: 0f) - scroll.value) / density } }
}

/** `top` of a lazy list whose first item is the picture; past that item it is far above the top. */
@Composable
fun rememberHeroTop(list: LazyListState, band: SwiftlyRubberBand? = null): () -> Float {
    val density = LocalDensity.current.density
    return remember(list, band, density) {
        { if (list.firstVisibleItemIndex == 0) ((band?.pulledDown ?: 0f) - list.firstVisibleItemScrollOffset) / density else -100_000f }
    }
}
