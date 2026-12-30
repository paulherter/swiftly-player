package de.paulherter.swiftly

import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.design.parts.LocalSwiftlyPlayerPillsCompact
import de.paulherter.swiftly.design.parts.SwiftlyCloseButton
import de.paulherter.swiftly.design.parts.SwiftlyDevice
import de.paulherter.swiftly.design.parts.SwiftlyMenuLook
import de.paulherter.swiftly.design.parts.SwiftlyPlayerCircle
import de.paulherter.swiftly.design.parts.SwiftlyLiveTimeRow
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPiece
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPill
import de.paulherter.swiftly.design.parts.SwiftlyPlayerScrubber
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTimeRow
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTimeText
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransport
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransportLabels
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// **The player's controls drawn by the design parts** (`Android/design/.../parts/PlayerControls.kt`, `PlayerRow.kt`): this file is
// the glue the iOS player brings as `seekControls`, `TimeStrip`, `BarTop` and `BarRow` (`Sources/iOS/PlayerScreen.swift`,
// `PlayerBar.swift`). It only passes what the core and the engine say into the parts and takes the events out; playback, the
// seek and the haptics are the page's.

/** The menu family's look for the player (iOS `SwiftlyMenuLook.app`): the app's accent, its icons by SF name, the sleep timer's clock text. */
@Composable
internal fun rememberPlayerMenuLook(): SwiftlyMenuLook {
    val accent = Theme.accent
    return remember(accent) {
        SwiftlyMenuLook(
            accent = accent,
            icon = { name, _ -> { AppIcons(name, LocalSwiftlyGlyphSize.current) } },
            sleepRemaining = { deadline -> { SleepLeftText(deadline) } },
            on = translated("An"), off = translated("Aus"), connecting = translated("Verbinde …"),
            backLabel = translated("Zurück"), searchLabel = translated("Untertitel suchen …"),
        )
    }
}

/** Back, play or pause, forward in the middle of the picture (`SwiftlyPlayerTransport`); the seconds and the bounce are the part's. */
@Composable
internal fun PlayerTransport(
    mediaWork: PlayItem, narrow: Boolean, tickBack: Int, tickPre: Int, waiting: Boolean, modifier: Modifier,
    back: () -> Unit, toggle: () -> Unit, forward: () -> Unit,
) {
    val backS = mediaWork.backS
    val preS = mediaWork.preS
    SwiftlyPlayerTransport(
        compact = narrow, running = mediaWork.running,
        backSymbol = "gobackward", backSeconds = backS, forwardSymbol = "goforward", forwardSeconds = preS,
        tickBack = tickBack, tickForward = tickPre,
        labels = SwiftlyPlayerTransportLabels(translated("%lld Sekunden zurück", backS), translated("Anhalten"), translated("Abspielen"),
            translated("%lld Sekunden vor", preS)),
        icon = AppIcons, onBack = back, onToggle = toggle, onForward = forward, modifier = modifier, waiting = waiting,
    )
}

/**
 * The hand-over button and the X, each one glass circle at the top right (iOS `BarTop`). The button always opens the small glass
 * box that hangs from it ("Übergeben an …", [handOver] gets the button's frame in the window); with no TV in reach the box says so.
 */
@Composable
internal fun PlayerBarTop(handOver: (androidx.compose.ui.geometry.Rect) -> Unit, close: () -> Unit, modifier: Modifier = Modifier) {
    var handOverAt by androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(androidx.compose.ui.geometry.Rect.Zero) }
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically) {
        SwiftlyPlayerCircle("airplayvideo", translated("Übergeben an …"), AppIcons, onClick = { handOver(handOverAt) },
            modifier = Modifier.onGloballyPositioned { handOverAt = it.boundsInWindow() })
        // The one X of player and menus: the menu's X sits on this spot with this look.
        SwiftlyCloseButton(translated("Player schließen"), AppIcons, close)
    }
}

/** The room the top right takes: the X, and the hand-over circle beside it (always there). */
internal fun playerBarTopWidth() = 40.dp + 40.dp + SwiftlyPending.playerControlGap.dp

/**
 * The row of glass pills under the timeline (iOS `BarRow`): Folgen or Sender, Untertitel & Ton, Einstellungen. The offers of the next
 * step stand in the page's own slot at the right end.
 */
@Composable
internal fun PlayerBarRow(
    showFolgen: Boolean, listSymbol: String = "rectangle.stack.fill", listLabel: String = translated("Folgen"),
    folgen: () -> Unit, tracks: () -> Unit, settings: () -> Unit, modifier: Modifier = Modifier,
) {
    androidx.compose.foundation.layout.BoxWithConstraints(modifier.fillMaxWidth()) {
        val narrow = maxWidth < playerRowNarrow
        androidx.compose.runtime.CompositionLocalProvider(LocalSwiftlyPlayerPillsCompact provides narrow) {
            // The words give way from the right, whole ones only: three cut words said nothing.
            FirstThatFits(Modifier.fillMaxWidth().height(SwiftlyPlayerPill.height(SwiftlyPlayerPill.compact() || narrow).dp), 4) { variant ->
                val words = 3 - variant
                Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (showFolgen) SwiftlyPlayerPill(listSymbol, listLabel, AppIcons, folgen, showsTitle = words > 0)
                    SwiftlyPlayerPill("captions.bubble.fill", translated("Untertitel & Ton"), AppIcons, tracks, showsTitle = words > (if (showFolgen) 1 else 0))
                    SwiftlyPlayerPill("slider.horizontal.3", translated("Einstellungen"), AppIcons, settings, showsTitle = words > (if (showFolgen) 2 else 1))
                }
            }
        }
    }
}

/** Under this row width the pills take the phone's size (iOS `Theme.playerRowNarrow`). */
private val playerRowNarrow = 640.dp

/** The first of [count] variants whose own width fits (SwiftUI's `ViewThatFits`); the last one where none does. */
@Composable
private fun FirstThatFits(modifier: Modifier, count: Int, content: @Composable (Int) -> Unit) {
    androidx.compose.ui.layout.SubcomposeLayout(modifier) { limits ->
        var chosen: List<androidx.compose.ui.layout.Measurable> = emptyList()
        for (variant in 0 until count) {
            chosen = subcompose(variant) { content(variant) }
            if (chosen.maxOf { it.maxIntrinsicWidth(limits.maxHeight) } <= limits.maxWidth) break
        }
        val placed = chosen.map { it.measure(limits.copy(minWidth = 0, minHeight = 0)) }
        layout(limits.maxWidth, limits.maxHeight) { placed.forEach { it.placeRelative(0, (limits.maxHeight - it.height) / 2) } }
    }
}

/**
 * The room of the two times in the film bar and the live bar: one for every title (hours included, digits as 8), so the bar's ends sit
 * in the same place whatever the length (iOS `PlayerTimeReserve`).
 */
private object PlayerTimeReserve {
    const val START = "88:88:88"
    const val END = "\u221288:88:88"
}

/**
 * Elapsed time, the scrubber and the remaining time (iOS `TimeStrip` -> `SwiftlyPlayerTimeRow`). The part owns the drag; this
 * brings the shape of the bar (the core's chapter pieces), the snap marks, the trickplay still and the seek on release.
 *
 * **While the finger is on the bar the position given to the part stays where it was** (and only whole seconds otherwise): the
 * slider's gesture is keyed on it, and a key that moves with every tick of the film would end the drag.
 */
@Composable
internal fun PlayerTimeStrip(
    app: SwiftlyApplication, position: () -> Double, duration: Double, marks: List<Double>, chapterCount: Int,
    preview: (Double) -> android.graphics.Bitmap?, shove: (Boolean) -> Unit, jump: (Double) -> Unit, modifier: Modifier = Modifier,
    /** Where a swipe across the picture points, `null` without one: the row shows it like a drag of its own, only the bar stays thin. */
    swiped: () -> Double? = { null },
) {
    val jerk = rememberJerk()
    var target by remember { mutableStateOf<Double?>(null) }
    var frozen by remember { mutableStateOf<Double?>(null) }
    val live = position()
    val swipe = swiped()
    val shown = swipe ?: target ?: live
    val until = max(duration, 1.0)
    val partPosition = swipe ?: frozen ?: floor(live)
    val passed = remember { DoubleArray(1) }
    passed[0] = partPosition
    val share = if (duration > 0) (shown / duration).coerceIn(0.0, 1.0) else 0.0
    val held = frozen != null || swipe != null
    // The core's bar and snap marks per bar width, asked once: the mask and the snap read them on every move.
    val bars = remember(duration, chapterCount) { HashMap<Int, ChapterBarsShape>() }
    fun bar(width: Float) = bars.getOrPut(width.roundToInt()) {
        chapterBarRead(app.rk.chapterBar(duration, width.toDouble(), ChapterMass.minWidth, ChapterMass.gap))
    }
    val notches = if (duration > 0) marks.map { (it / duration).toFloat() }.filter { it > 0.01f && it < 0.99f } else emptyList()
    // Remaining time ("−12:34") or end ("Endet um 22:41"): a setting ("Endzeit im Player"), not a tap.
    val asEnd = app.settings.endTimeInPlayer
    val context = androidx.compose.ui.platform.LocalContext.current
    val rest = max(duration - shown, 0.0)
    val chapterName = if (chapterCount > 0) app.rk.chapterName(shown) else ""
    val spoken = timeText(shown) + " / " + timeText(until) + (if (chapterName.isNotEmpty()) ", $chapterName" else "")
    SwiftlyPlayerTimeRow(
        elapsed = timeText(shown), held = held, share = share,
        previewImage = if (held) preview(shown)?.asImageBitmap() else null,
        chapterName = chapterName, previewTime = timeText(shown),
        // The tablet keeps the phone's row and preview (iOS `PlayerMetric.pad` is never set).
        device = SwiftlyDevice.Phone,
        elapsedReserve = PlayerTimeReserve.START, remainingReserve = if (asEnd) translated("Endet um %@", "88:88") else PlayerTimeReserve.END,
        modifier = modifier,
        remaining = {
            val end = if (asEnd) translated("Endet um %@",
                android.text.format.DateFormat.getTimeFormat(context).format(java.util.Date(System.currentTimeMillis() + (rest * 1000).toLong()))) else null
            SwiftlyPlayerTimeText(end ?: ("−" + timeText(rest)), Modifier.semantics { contentDescription = end ?: translated("Restzeit") })
        },
        scrubber = {
            SwiftlyPlayerScrubber(
                position = partPosition, onPosition = { target = it }, duration = until, notches = notches,
                // hitTop: iOS `PlayerMass.sliderTop` (PlayerBar.swift), the hit area above the 44 bar.
                hitTop = 16f, label = translated("Abspielstelle"), spokenValue = spoken,
                pieces = { width -> bar(width).pieces.map { SwiftlyPlayerPiece(it.from, it.until) } },
                // It snaps to the section marks and to the chapter cuts that have room beside them.
                snap = { raw, width ->
                    val n = KernRules.notch(raw, until, marks.toDoubleArray() + bar(width).snap, width.toDouble())
                    if (n < 0) null else n
                },
                onSnap = { jerk(Jerk.Lightweight) },
                onActive = { on ->
                    if (on) { frozen = passed[0]; jerk(Jerk.Lightweight); shove(true) }
                    else { target?.let { jump(it) }; target = null; frozen = null; jerk(Jerk.Medium); shove(false) }
                },
                accent = Theme.accent, device = SwiftlyDevice.Phone,
            )
        },
    )
}

/**
 * How much of a countdown has run, as the skip pill and the next card read it (`(epoch ms) -> 0..1`). The core says the share on each
 * tick; between two ticks it runs on at the speed of the clock while the film plays, and stands while it does not.
 */
@Composable
internal fun rememberFillClock(share: Double?, running: Boolean, length: Double): ((Long) -> Float)? {
    if (share == null) return null
    val at = remember(share, running, length) { System.currentTimeMillis() }
    return remember(share, running, length) {
        { now: Long -> if (running && length > 0) min(1.0, share + (now - at) / (length * 1000.0)).toFloat() else share.toFloat() }
    }
}

/** Live: no timeline to grab; the programme's range, how far it is and when it ends, all from the core's channel row (iOS `liveFooter`). */
@Composable
internal fun LiveTimeRow(row: de.paulherter.swiftly.rustcore.LiveChannelRow?, modifier: Modifier = Modifier) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val clock = remember(context) { android.text.format.DateFormat.getTimeFormat(context) }
    fun at(ms: Long) = clock.format(java.util.Date(ms))
    SwiftlyLiveTimeRow(
        start = row?.now?.let { at(it.start) } ?: "", share = (row?.progress ?: 0f).coerceIn(0f, 1f),
        end = row?.now?.let { at(it.end) }, after = row?.afterText,
        barHeight = 44f, // iOS `PlayerMass.bar` (PlayerBar.swift)
        spoken = row?.remainingText ?: "", modifier = modifier.padding(horizontal = Theme.edgeNarrow),
        startReserve = PlayerTimeReserve.START, endReserve = PlayerTimeReserve.END, device = SwiftlyDevice.Phone,
    )
}
