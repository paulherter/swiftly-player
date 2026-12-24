// Twin of `.animation(Theme.reveal, value: …)` over a page's rows: whatever changes in a list (a row or tile arrives, moves or goes)
// moves in the one role `Standard`. The neighbours of a removed tile close up instead of jumping.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.IntOffset
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.motion

/**
 * How an item of a lazy row or column arrives, moves and leaves. Under Reduce Motion nothing travels: the item stands at its new place.
 * @param fadesIn `false` for an item that must stand whole in its first frame (a placeholder).
 */
@Composable
fun LazyItemScope.swiftlyItemMotion(fadesIn: Boolean = true): Modifier {
    val reduce = LocalReduceMotion.current
    return Modifier.animateItem(
        fadeInSpec = if (fadesIn) motion(SwiftlyMotion.Role.Standard) else null,
        placementSpec = if (reduce) null else SwiftlyMotion.spec(SwiftlyMotion.Role.Standard, visibilityThreshold = IntOffset.VisibilityThreshold),
        fadeOutSpec = motion(SwiftlyMotion.Role.Standard),
    )
}
