package de.paulherter.swiftly

import android.text.format.DateUtils
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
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
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.util.Locale

/**
 * **Who has watched a title** (Jelly Twiggy plugin; mirrors `Watchers.swift` in the package).
 * `ring` is 0...1 and decided in the core (`Watcher.ring`); `last` is in milliseconds.
 * [watchedCount] of [totalCount] episodes (series only); [progressText] is the core's finished "3 von 10 Folgen" or "55 %".
 */
data class Watcher(val id: String, val name: String, val image: String?, val plays: Int, val last: Long?, val ring: Float,
                   val watchedCount: Int? = null, val totalCount: Int? = null, val progressText: String? = null)

/**
 * Asks the core once per title page. Nothing is requested when the setting is off or the server
 * is known to have no plugin; the first "no plugin" answer is remembered for the server for good.
 * A failed request gives an empty list and is asked again next time. An empty list hides the section.
 */
suspend fun watchersLoad(app: SwiftlyApplication, id: String): List<Watcher> {
    val settings = app.settings
    if (!settings.watchersShow || settings.watchersPlugin == "0") return emptyList()
    return try {
        val raw = withContext(Dispatchers.IO) { app.rk.watchers(id).await() }
        when (raw) {
            "" -> emptyList()
            "absent" -> { settings.watchersPluginSet(false); emptyList() }
            else -> {
                settings.watchersPluginSet(true)
                val j = JSONArray(raw)
                (0 until j.length()).map { i ->
                    val o = j.getJSONObject(i)
                    Watcher(o.getString("id"), o.optString("name"), o.fieldText("image"), o.optInt("plays"),
                            if (o.has("last")) o.getLong("last") else null, o.optDouble("ring", 0.0).toFloat().coerceIn(0f, 1f),
                            if (o.has("watchedCount")) o.getInt("watchedCount") else null,
                            if (o.has("totalCount")) o.getInt("totalCount") else null, o.fieldText("progressText"))
                }.distinctBy { it.id }   // the row keys on it, and a key twice ends the app
            }
        }
    } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
}

/** Whether a title page keeps the row's place while it loads: the setting is on and the server is not known to have no plugin. */
internal fun watchersExpected(app: SwiftlyApplication): Boolean = app.settings.watchersShow && app.settings.watchersPlugin != "0"

/** "2 × · 3 von 10 Folgen · yesterday": a repeated count, how far in the core's words, when (iOS `Watcher.caption`). */
fun Watcher.detail(whenText: String? = lastWords()): String =
    listOfNotNull(if (plays > 1) "$plays ×" else null, progressText, whenText)
        .joinToString(" · ")

/** "yesterday", in the device's words; `null` when nobody knows. */
private fun Watcher.lastWords(): String? = last?.let {
    DateUtils.getRelativeTimeSpanString(it, System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS).toString()
        .replaceFirstChar { c -> c.lowercase(Locale.getDefault()) }
}

/**
 * The TV's line under the row, in words (tvOS `Watcher.line`): "demo · 2-mal gesehen · 55 % · vor 11 Monaten". A single play says nothing, and
 * neither does a title nobody has begun or one that is watched to the end.
 */
fun Watcher.line(whenText: String? = lastWords(), times: (Int) -> String = { translated("%lld-mal gesehen", it) }): String =
    listOfNotNull(name, if (plays > 1) times(plays) else null, progressText, whenText)
        .joinToString(" · ")

/** Name and detail as one spoken line. */
fun Watcher.spoken(): String = listOf(name, detail()).filter { it.isNotEmpty() }.joinToString(", ")

/**
 * **Round avatar with the progress ring** (3 dp, track white 18 %, fill in accent, from the top):
 * a full ring is watched. Without an image (or while it loads) the initial sits on the raised surface.
 */
@Composable
fun WatcherAvatar(w: Watcher, size: Dp, modifier: Modifier = Modifier, ring: Dp = 3.dp) {
    val accent = Theme.accent
    Box(modifier.size(size), contentAlignment = Alignment.Center) {
        val inner = size - 10.dp
        Box(Modifier.size(inner).clip(CircleShape).background(Theme.raised), contentAlignment = Alignment.Center) {
            Text(w.name.trim().take(1).uppercase(), style = Theme.listTitle.copy(fontSize = (inner.value * 0.42f).sp, fontWeight = FontWeight.SemiBold), color = Theme.font)
            if (w.image != null) ServerPicture(model = w.image, contentDescription = null,
                contentScale = androidx.compose.ui.layout.ContentScale.Crop, modifier = Modifier.fillMaxSize())
        }
        Canvas(Modifier.fillMaxSize()) {
            val stroke = Stroke(ring.toPx(), cap = StrokeCap.Round)
            val inset = ring.toPx() / 2
            val box = Size(this.size.width - inset * 2, this.size.height - inset * 2)
            drawArc(Color.White.copy(alpha = 0.18f), 0f, 360f, false, Offset(inset, inset), box, style = stroke)
            if (w.ring > 0f) drawArc(accent, -90f, 360f * w.ring, false, Offset(inset, inset), box, style = stroke)
        }
    }
}

/** A viewer's avatar in the row and its placeholder. */
internal val WatcherSize = SwiftlyPending.skeletonWatcher.dp

/**
 * The phone section "Gesehen von": one quiet row of avatars; a tap shows name, count and date as a
 * small caption under the row. Absent for an empty list, so a server without the plugin shows nothing.
 */
@Composable
fun WatchedBy(watchers: List<Watcher>) {
    if (watchers.isEmpty()) return
    var chosen by remember(watchers) { mutableStateOf<String?>(null) }
    Column(Modifier.padding(top = Theme.railsSpacing), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        de.paulherter.swiftly.design.parts.SwiftlyRailHeader(translated("Gesehen von"), titleColor = Theme.font, linkColor = Theme.fontVeryQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
        Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.edgeSpacing), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                items(watchers, key = { it.id }) { w ->
                    WatcherAvatar(w, WatcherSize, Modifier.tapOn { chosen = if (chosen == w.id) null else w.id }
                        .semantics { contentDescription = w.spoken() })
                }
            }
            watchers.firstOrNull { it.id == chosen }?.let { w ->
                Text(w.spoken(), style = Theme.small, color = Theme.fontQuiet,
                     modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
            }
        }
    }
}
