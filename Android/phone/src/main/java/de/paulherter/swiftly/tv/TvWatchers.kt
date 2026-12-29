package de.paulherter.swiftly.tv

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.lazy.items
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.*
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.translated

/**
 * The TV section "Gesehen von" (tvOS `WatchersStrip`): round avatars as large as the cast's, each with its name below; the focused one's
 * times, share and date stand in one line under the row. Absent for an empty list.
 */
@Composable
fun TvWatchedBy(watchers: List<Watcher>, modifier: Modifier = Modifier) {
    if (watchers.isEmpty()) return
    var focused by remember(watchers) { mutableStateOf<String?>(null) }
    Column(modifier) {
        TvStrip(translated("Gesehen von")) {
            items(watchers, key = { it.id }) { w ->
                Column(Modifier.width(TvSpec.castWidth), horizontalAlignment = Alignment.CenterHorizontally) {
                    FocusArea(focusChanged = { f -> if (f) focused = w.id else if (focused == w.id) focused = null },
                              magnifier = 1f, perform = {}, modifier = Modifier.semantics { contentDescription = w.spoken() }) { focus -> TvWatcherPicture(w, focus) }
                    Text(w.name, style = TvTheme.tileCaption, color = if (focused == w.id) Theme.fontText else Theme.fontQuiet, maxLines = 1,
                         overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.sm)).fillMaxWidth())
                }
            }
        }
        // Its height is always there, so the page does not move with the focus.
        Text(watchers.firstOrNull { it.id == focused }?.line() ?: " ", style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1,
             overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = TvTheme.edgePage, end = TvTheme.edgePage, top = timesGap))
    }
}

/** From the names to the line of times: 46 pt on tvOS, of which the strip already keeps its own padding. */
private val timesGap = 23.dp - TvTheme.railsPadding
/** The progress ring's line and the picture inside it (tvOS `WatcherTile`: line 4.5 pt, 4 pt of air). */
private val ringLine = 2.25.dp
private val pictureSize = TvSpec.castWidth - (ringLine + 2.dp) * 2

/** tvOS `WatcherTile`: under focus only the picture grows and lights up, the ring around it stands still. */
@Composable
private fun TvWatcherPicture(w: Watcher, focus: Boolean) {
    val calm = motionReduced()
    val grown by animateFloatAsState(if (focus && !calm) TvTheme.focusMagnifierTile else 1f,
        if (calm) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "watcher")
    val accent = Theme.accent
    Box(Modifier.size(TvSpec.castWidth), contentAlignment = Alignment.Center) {
        Box(Modifier.size(pictureSize).graphicsLayer { scaleX = grown; scaleY = grown }.clip(CircleShape)
                .background(Color.White.copy(alpha = 0.1f)).tvFocusLight(focus, CircleShape), contentAlignment = Alignment.Center) {
            Text(w.name.trim().take(1).uppercase(), color = Theme.font,
                 style = Theme.listTitle.copy(fontSize = (pictureSize.value * 0.42f).sp, fontWeight = FontWeight.SemiBold))
            if (w.image != null) ServerPicture(model = w.image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        Canvas(Modifier.fillMaxSize()) {
            val line = ringLine.toPx()
            val stroke = Stroke(line, cap = StrokeCap.Round)
            val box = Size(size.width - line, size.height - line)
            val at = Offset(line / 2, line / 2)
            drawArc(SwiftlyTokens.Colors.ringProgress.color, 0f, 360f, false, at, box, style = stroke)
            if (w.ring > 0f) drawArc(accent, -90f, 360f * w.ring, false, at, box, style = stroke)
        }
    }
}
