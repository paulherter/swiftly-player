package de.paulherter.swiftly

import dev.chrisbanes.haze.hazeSource
import androidx.activity.compose.setContent
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.offset
import kotlin.math.roundToInt
import de.paulherter.swiftly.design.parts.swiftlyGlass
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.DrawScope
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.SecondaryButton
import de.paulherter.swiftly.shared.QuietButton
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.State
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.spring
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.launch
import androidx.compose.ui.platform.LocalView
import android.view.HapticFeedbackConstants
import android.os.Build
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.translated

/**
 * The amount of the scope switch; `areaContent()` reads it. Only the content grows, not the
 * header, which stays fixed like the bar at the bottom.
 */
val LocalSectionMetric = staticCompositionLocalOf<Animatable<Float, AnimationVector1D>?> { null }

/**
 * `areaContent()`: anchored at the top (`scaleEffect(anchor: .top)`). Anchored at the bottom,
 * the top edge moved, and that is where the header gradient sits; the bare ground would gap
 * below it for two tenths of a second.
 */
fun Modifier.areaContent(): Modifier = composed {
    val mass = LocalSectionMetric.current
    if (mass == null) Modifier
    else Modifier.graphicsLayer { val m = mass.value; scaleX = m; scaleY = m; transformOrigin = TransformOrigin(0.5f, 0f) }
}

/**
 * Fade in once, the first time it appears (`PosterTile.present`). Remembered across the scope switch:
 * on iOS the scope stays in place and does not fade in again.
 */
fun Modifier.reveal(): Modifier = composed {
    var present by rememberSaveable { mutableStateOf(false) }
    val coverage = remember { Animatable(if (present) 1f else 0f) }
    LaunchedEffect(Unit) { if (!present) { coverage.animateTo(1f, Motion.reveal()); present = true } }
    Modifier.graphicsLayer { alpha = coverage.value }
}

/**
 * `PressRow`: rows darken, buttons shrink. The press applies instantly; release fades over
 * 120 ms. A duration on the finger feels like delay.
 */
fun Modifier.pressRow(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scrim = remember { Animatable(0f) }
    LaunchedEffect(pressed) { if (pressed) scrim.snapTo(1f) else scrim.animateTo(0f, Motion.release()) }
    Modifier.drawBehind { drawRect(Color.White.copy(alpha = 0.06f * scrim.value)) }.clickable(source, null, onClick = perform)
}

/**
 * `Theme.PressText`: press shown by alpha only, for text directly on image color: 60 % while
 * pressed, release fades as everywhere.
 */
fun Modifier.pressText(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val press = remember { Animatable(0f) }
    LaunchedEffect(pressed) { if (pressed) press.snapTo(1f) else press.animateTo(0f, Motion.release()) }
    graphicsLayer { alpha = 1f - 0.4f * press.value }.clickable(source, null, onClick = perform)
}

/**
 * Seen only gets darker (`Gesehenhaken`, `colorMultiply(0.45)`): multiplied rather than
 * transparent, so on a page with image color no color shows through the still image.
 */
val WATCHED_DIM = androidx.compose.ui.graphics.ColorFilter.tint(Color(0.45f, 0.45f, 0.45f), androidx.compose.ui.graphics.BlendMode.Modulate)

/** `pressRow` with long press: the context menu of a row on iOS (`.contextMenu`). */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun Modifier.pressRowLong(lengthy: () -> Unit, perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scrim = remember { Animatable(0f) }
    val jerk = rememberJerk()
    LaunchedEffect(pressed) { if (pressed) scrim.snapTo(1f) else scrim.animateTo(0f, Motion.release()) }
    Modifier.drawBehind { drawRect(Color.White.copy(alpha = 0.06f * scrim.value)) }
        .combinedClickable(source, null, onLongClick = { jerk(Jerk.Medium); lengthy() }, onClick = perform)
}

enum class Jerk { Lightweight, Medium, Success }

/** `Theme.jerk`: on press, never only on the server's answer; a late tick belongs to nothing. */
@Composable
fun rememberJerk(): (Jerk) -> Unit {
    val viewRef = LocalView.current
    return remember(viewRef) {
        { r ->
            viewRef.performHapticFeedback(when (r) {
                Jerk.Lightweight -> HapticFeedbackConstants.CLOCK_TICK
                Jerk.Medium -> HapticFeedbackConstants.CONTEXT_CLICK
                Jerk.Success -> if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.CONTEXT_CLICK
            })
        }
    }
}

/**
 * Mirrors `Theme.PressButton`: every button gives way. Scale 0.97 and alpha 0.85, the press at
 * once, release 0.12 s `easeOut`. No ripple: that is Material, not this app. With reduced
 * motion only the alpha remains.
 */
fun Modifier.tapOn(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val press = remember { Animatable(0f) }
    LaunchedEffect(pressed) { if (pressed) press.snapTo(1f) else press.animateTo(0f, Motion.release()) }
    val calm = motionReduced()
    graphicsLayer {
        val d = press.value
        if (!calm) { val m = 1f - (1f - Motion.PressMetric) * d; scaleX = m; scaleY = m }
        alpha = 1f - 0.15f * d
    }.clickable(source, null, onClick = perform)
}

/** A tap with no feedback at all, for surfaces that are not buttons (scrim, image area). */
fun Modifier.onTap(perform: () -> Unit): Modifier = composed {
    clickable(remember { MutableInteractionSource() }, null, onClick = perform)
}

/**
 * Header and content in one measuring pass, the counterpart of `.safeAreaInset(edge: .top)`.
 *
 * Both pages used to measure their header with `onSizeChanged` and pass the height as top
 * padding to the list. That needs a drawn frame: on a scope switch the page is rebuilt, the
 * height was zero in the first frame, the content sat at the top and jumped down one frame
 * later, a flicker on every switch. Here the header is measured first and the content built
 * with its height in the same pass. The header is drawn last, so above the content that scrolls
 * under it.
 */
@Composable
fun HeaderAndContent(
    header: @Composable () -> Unit,
    /**
     * The page's own ground under its content, drawn inside the blur source: [ground] and what lies on it ([behind], the look's glow).
     * The veils blur the source and draw that copy over the page. A source without its ground is transparent between the rows, so
     * the blurred copy is too, and the sharp rows under it read through the deep part of the veil (Live TV: a row's title legible
     * between the title and the chips, where the iPhone's material shows only its blur). `null`: the source carries only the content.
     */
    ground: androidx.compose.ui.graphics.Color? = null,
    behind: (@Composable androidx.compose.foundation.layout.BoxScope.() -> Unit)? = null,
    content: @Composable (headerHeight: Dp) -> Unit,
) {
    // The content is the header's haze source: the header glass (`SwiftlyHeaderGlass`) blurs what runs under it.
    val haze = dev.chrisbanes.haze.rememberHazeState()
    de.paulherter.swiftly.design.parts.SwiftlyRegisterPageHaze(haze)
    SubcomposeLayout(Modifier.fillMaxSize()) { limits ->
        val headerParts = subcompose("kopf") {
            androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyHaze provides haze, content = header)
        }.map { it.measure(limits.copy(minWidth = 0, minHeight = 0)) }
        val height = headerParts.maxOfOrNull { it.height } ?: 0
        val contentParts = subcompose("inhalt") {
            Box(Modifier.fillMaxSize().hazeSource(haze).then(if (ground != null) Modifier.background(ground) else Modifier)) {
                behind?.invoke(this)
                // Under a zooming title only the content recedes (iOS): the ground, the glow and the header stay as they are.
                val recede = LocalPageRecede.current
                Box(Modifier.fillMaxSize().graphicsLayer { val r = 1f - recede(); scaleX = r; scaleY = r }) { content(height.toDp()) }
            }
        }.map { it.measure(limits) }
        layout(limits.maxWidth, limits.maxHeight) {
            contentParts.forEach { it.place(0, 0) }
            headerParts.forEach { it.place(0, 0) }
        }
    }
}

/**
 * Mirrors `HeaderHistory` in `Style.swift`: dark, no glow. Strong at the top, soft at the bottom,
 * nine stops so the falloff has no kink; it extends 17 below the header. A colored glow no
 * longer exists; it was dropped on purpose.
 */
fun DrawScope.headerGradient(coverage: Float) {
    if (coverage <= 0f) return
    val g = Theme.reason
    drawRect(Brush.verticalGradient(
        0f to g.copy(alpha = 0.98f), 0.30f to g.copy(alpha = 0.94f), 0.48f to g.copy(alpha = 0.85f),
        0.62f to g.copy(alpha = 0.70f), 0.73f to g.copy(alpha = 0.52f), 0.82f to g.copy(alpha = 0.34f),
        0.89f to g.copy(alpha = 0.19f), 0.95f to g.copy(alpha = 0.09f), 1f to g.copy(alpha = 0f),
        startY = 0f, endY = size.height + 17.dp.toPx()),
        size = Size(size.width, size.height + 17.dp.toPx()), alpha = coverage)
}

/**
 * Mirrors `BlurHeader(offset:)` in `Style.swift`: the header of a root page. The content
 * scrolls underneath, and the `headerGradient` only fades in once something is actually below it:
 * over the first 30 points of travel. At rest it covers nothing and would be pure decoration.
 * No hairline: the gradient fades into the ground and has no edge to hide.
 *
 * Side margin 18, bottom 12: the header ends where the scroll area starts.
 */
@Composable
fun RootHeader(offset: () -> Float, modifier: Modifier = Modifier, margin: Boolean = true, content: @Composable ColumnScope.() -> Unit) {
    // The header glass of the design system (blur and tone, rising over the first 30 pt of travel), as `SwiftlyPageHeader` draws it.
    Box(modifier.fillMaxWidth()) {
        de.paulherter.swiftly.design.parts.SwiftlyHeaderGlass(offset(), Modifier.matchParentSize(),
            history = de.paulherter.swiftly.design.parts.SwiftlyPageHeaderRules.glassHistory)
        Column(Modifier.fillMaxWidth()
                .statusBarsPadding()
                .then(if (margin) Modifier.padding(horizontal = Theme.edgeSpacing) else Modifier)
                .padding(bottom = 12.dp), content = content)
    }
}

/**
 * Mirrors `ValueRail` in `Style.swift`: "Alle" and "A-Z" go away while scrolling instead of
 * scrolling along, by alpha only, never by height.
 *
 * On the iPhone this one element took four attempts: the row sits in the header, the header
 * determines where the scroll area starts, and a height change changes the offset that drives
 * it, a feedback loop that produces stuck frames and jumping. So it keeps its place and fades
 * over 44 points of travel (30 pill height + 14 spacing). Half closed, it no longer accepts
 * taps: a sheet opened from a disappearing row is a trap.
 */
@Composable
fun ValueRail(offset: () -> Float, modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    val toward by remember { derivedStateOf { offset() / Theme.valueRailsDistance.value >= 0.5f } }
    // iOS `ValueRail`: `.padding(.top, Spacing.md)`, chips `Spacing.sm` apart (`ShelfControls.rowContent`).
    Row(modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.md.dp)
            .graphicsLayer { alpha = 1f - (offset() / Theme.valueRailsDistance.value).coerceIn(0f, 1f) }
            .then(if (toward) Modifier.clearAndSetSemantics {}.pointerInput(Unit) {
                awaitPointerEventScope { while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() } }
            } else Modifier),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), content = content)
}

/**
 * Mirrors `CountMark` in `Style.swift`: the package's chip count (`SwiftlyChipCount`), `xs` after the chip before it, never squeezed.
 * The caller puts it right after the chips (decision E:35), not at the far edge.
 */
@Composable
fun CountMark(count: Int, modifier: Modifier = Modifier) {
    de.paulherter.swiftly.design.parts.SwiftlyChipCount(count, modifier.padding(start = SwiftlyTokens.Spacing.xs.dp), label = translated("%lld Titel", count))
}

/**
 * The running downloads while Live TV has taken the Downloads tab's slot (iOS `movedCount`, `StylePlayer.swift`): the count the tab would carry sits on
 * the profile picture instead. 0 draws nothing.
 */
val LocalDownloadsMoved = androidx.compose.runtime.compositionLocalOf { 0 }

/** Mirrors `HeaderTargets` in `Style.swift`: watchlist and profile, 44 each, the same on every main page. */
@Composable
fun HeaderTargets(app: SwiftlyApplication, open: (Destination) -> Unit, front: @Composable () -> Unit = {}) {
    // `vorn`: what only one page has (Edit on Downloads); left of the rest because it comes and goes.
    Row(verticalAlignment = Alignment.CenterVertically) {
        front()
        // The heart belongs to the group, on every main page (`HeaderTargets`): left of the watchlist, and while
        // something plays elsewhere (or a group exists) the offer takes its place instead of a further icon.
        // Visible gaps 16 everywhere (iPhone `HStack(spacing: -6)` on 44 targets): the boxes are placed with offsets
        // because the avatar target is 50 wide and sits 5 beyond the margin, the avatar itself on the margin.
        Box(Modifier.offset(x = 19.5.dp)) {
            // No heart in the header (iOS `HeaderTargets`, element 01): supporting lives on the profile page.
            if (app.gemeinsam.value.openGroups.size > 0) TakeoverCharacter(app)
        }
        // Filled, but not a state: here the bookmark is a destination, not a marker. Gone when the
        // watchlist is switched off in Appearance.
        if (app.settings.watchlist) {
            Box(Modifier.offset(x = 13.5.dp).size(44.dp).tapOn { open(Destination("merkliste", translated("Merkliste"), "Merkliste")) },
                contentAlignment = Alignment.Center) {
                Symbol(Glyph.BookmarkFilled, Theme.actionSymbol, color = Theme.font, description = translated("Merkliste"))
            }
        }
        // `ProfileTarget`: the 34 icon in a 44 hit area, shifted 7 outward so the circle sits flush at the
                // edge, not the hit area.
                // The account switch flies here (`AccountSwitchTransition.targetReport`); while the new profile image
                // is in transit, there is none yet.
        val transition = AccountSwitchTransition.transition
        Box(Modifier.offset(x = 5.dp).size(50.dp, 44.dp).tapOn { open(Destination("profil", translated("Profil"), "Profil")) }, contentAlignment = Alignment.CenterEnd) {
            // Avatar in its 50 target with 5 inner margin on the right; the 5 offset puts its edge on the page margin.
            Box(Modifier.padding(end = 5.dp).size(34.dp)
                    .onGloballyPositioned { AccountSwitchTransition.targetReport(it.boundsInRoot(), (it.findRootCoordinates().size.width).toFloat()) }
                    .graphicsLayer { alpha = if (transition != null && !transition.replaced) 0f else 1f }) {
                ProfileImage(app, 34.dp)
                // `AppParts.runningBadge`: the accent counter, offset outward (on the picture it would cover it).
                val moved = LocalDownloadsMoved.current
                if (moved > 0) de.paulherter.swiftly.design.parts.SwiftlyBadge(
                    de.paulherter.swiftly.design.parts.SwiftlyBadgeKind.Counter, moved.toString(),
                    Modifier.align(Alignment.TopEnd).offset(11.dp, (-7).dp), fill = Theme.accent, compact = true)
            }
        }
    }
}

/** The account's image, otherwise the letter; only once it is clear none is coming (`ProfileCharacter`). */
@Composable
fun ProfileImage(app: SwiftlyApplication, size: Dp) {
    SubcomposeAsyncImage(
        model = app.rk.userImage((size.value * 3).toLong()), contentDescription = app.username(),
        contentScale = ContentScale.Crop,
        modifier = Modifier.size(size).clip(CircleShape),
        error = {
            Box(Modifier.fillMaxSize().background(Theme.profileBrush(app.username())), contentAlignment = Alignment.Center) {
                // Letter = size x 0.38 semibold (`ProfileCharacter`).
                Text(app.username().take(1).uppercase(), color = Theme.font,
                     style = TextStyle(fontSize = (size.value * 0.38f).sp, fontWeight = FontWeight.SemiBold))
            }
        }
    )
}

/**
 * The bar at the bottom of the image: flush with the bottom edge, 4 high, square.
 *
 * The track is white 30 %, not 25: read as a dark track means "something is missing here", a
 * light one means "this is the whole length, and this far you are". 30 is allowed and wanted
 * as a surface; as a text color the same value would be forbidden (2.67:1).
 */
@Composable
fun ProgressBar(share: Double, modifier: Modifier = Modifier,
                       /**
                                               * Capsule where it stands free in a row, as in the download list. On a tile it
                                               * stays square: there it forms the edge of the image. The filled part is itself
                                               * a capsule, otherwise it ends straight on the inside.
                                               */
                       round: Boolean = false) {
    val form = if (round) CircleShape else RectangleShape
    Box(modifier.fillMaxWidth().height(4.dp).clip(form).background(Color.White.copy(alpha = 0.30f))) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(share.toFloat().coerceIn(0f, 1f)).clip(form).background(Theme.accent))
    }
}

/** A chip's glyph size: 13 in a wide window, where the iPad draws the funnel 14 and the arrows 12 wide (measured); the phone keeps 11. */
@Composable
fun chipGlyphSize(): androidx.compose.ui.unit.Dp = if (LocalWide.current) 13.dp else 11.dp

/** `AppParts.chip(text, symbol:)` as the value row uses it (iOS `ShelfControls`): the package's chip with the app's glyph at 11. */
@Composable
fun ValuePill(symbol: Glyph, text: String, perform: () -> Unit) {
    de.paulherter.swiftly.design.parts.SwiftlyChip(text, perform, icon = { Symbol(symbol, chipGlyphSize(), color = androidx.compose.material3.LocalContentColor.current) })
}

/**
 * The watched state on a thumbnail. Mirrors `Gesehenhaken` in `Components.swift`: check mark on a
 * dark disc at the top right, in the episode list and the download list. The image surface
 * itself darkens (0.45). 0.78 like every other dark disc on an image.
 */
@Composable
fun BoxScope.WatchedCheckmark() {
    Box(Modifier.align(Alignment.TopEnd).padding(5.dp).size(18.dp).clip(CircleShape).background(Theme.reason.copy(alpha = 0.78f)),
        contentAlignment = Alignment.Center) {
        Symbol(Glyph.Checkmark, 10.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Gesehen"))
    }
}

/** Mirrors `Kachelplakette` in `Style.swift`: check mark, "3 offen" or "2 Staffeln". The rule is in `DisplayRules.tileMark`. */
@Composable
fun TileBadge(mark: String, figure: Int, modifier: Modifier = Modifier) {
    val wording = when (mark) {
        "offen" -> translated("%lld offen", figure)
        "staffeln" -> if (figure == 1) translated("1 Staffel") else translated("%lld Staffeln", figure)
        else -> null
    }
    val form = smoothRoundedShape(Theme.cornerSmall)
    Row(modifier.padding(6.dp).clip(form).background(Theme.reason.copy(alpha = 0.78f))
            .padding(horizontal = if (wording == null) 5.dp else 6.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        if (mark == "gesehen") Symbol(Glyph.Checkmark, 10.dp, color = Theme.font, strength = Strength.Semibold)
        wording?.let { Text(it, style = Theme.badge, color = Theme.font) }
    }
}

/**
 * One pulse for all placeholders: one clock, not thirty. With a clock per field, placeholders
 * loaded later breathed against those already showing (iOS dropped that for the same reason).
 */
val LocalLoadingPulse = compositionLocalOf<State<Float>?> { null }

@Composable
fun LoadingPulse(): State<Float> {
    // "Reduce motion" does not stop an infinite loop. With animations disabled Android sets the
        // duration of all Compose animations to zero. For a one-shot motion that is right; a loop with
        // duration 0 just keeps pulsing harshly. So this asks the way `Theme.motionReduced` does on
        // Apple, and the placeholder stays still at full alpha.
    if (motionReduced()) return remember { mutableFloatStateOf(1f) }
    return rememberInfiniteTransition(label = "laden").animateFloat(
        0.5f, 1f, infiniteRepeatable(tween(900, easing = FastOutSlowInEasing), RepeatMode.Reverse), label = "hell")
}

/** How long a placeholder stays invisible after it is composed: an answer that arrives within this never shows grey boxes. */
private const val PLACEHOLDER_GRACE_MS = 250L

/**
 * Mirrors `Ladefeld`: breathes between half and full alpha, 0.9 s, on the shared clock.
 * The field holds its room from the first frame but draws nothing for [PLACEHOLDER_GRACE_MS]: when rows come from the cache
 * or the server answers at once, the page goes straight to its content instead of flashing grey shapes first.
 * The alpha is read in the draw phase, so nothing recomposes per frame.
 */
@Composable
fun LoadField(modifier: Modifier, corner: Dp = Theme.cornerTile) {
    val pulse = LocalLoadingPulse.current
    var due by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { kotlinx.coroutines.delay(PLACEHOLDER_GRACE_MS); due = true }
    Box(modifier.graphicsLayer { alpha = if (due) pulse?.value ?: 0.75f else 0f }.clip(smoothRoundedShape(corner)).background(Theme.area))
}

/** Mirrors `TilePlaceholder`: 2:3 poster, two lines below. */
@Composable
fun TilePlaceholder() {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LoadField(Modifier.fillMaxWidth().aspectRatio(2f / 3f))
        Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
            LoadField(Modifier.fillMaxWidth().height(16.dp), 3.dp)
            LoadField(Modifier.size(42.dp, 14.dp), 3.dp)
        }
    }
}

/**
 * Mirrors `Leerzustand` in `Sources/Shared/Style.swift`.
 *
 * The spacing comes from that source: icon 44 in a circle of 78, 22, heading 20 semibold with
 * `lockRail`, 7, text 15 `schriftLeise` at most 262 wide, 24, main button, 16, quiet
 * button. Buttons stacked.
 *
 * - The circle has no border: no drawn edges.
 * - The icon is 44 for both states, otherwise they are two different empty states.
 * - Heading 20 and text 15; 19 and 14 are on no scale.
 * - The main button is not an accent capsule: the accent never carries a surface, and the one
 *   filled surface on the page is white with dark text. It is the shared `Hauptknopf`, only as
 *   wide as its text: a failure is not a form.
 *
 * `loads` makes the icon breathe, for "trying right now". No spinner: the icon keeps saying what
 * this is about. With reduced motion the breathing is dropped; Android only zeroes one-shot
 * animations, an infinite loop would keep running.
 *
 * An empty state gets a button only if there is something to do.
 */
/**
 * The whole-page error of a page that could not load, with the cause the core named (`RustKern.lastFailure`): "Server ist abgetaucht" only
 * when the server really did not answer. A refused token reads "Anmeldung abgelehnt" and starts the same check and sign-off as Home
 * (`revokedFromPage`, u7-5), which leads to the sign-in again.
 */
@Composable
fun PageDisruption(app: SwiftlyApplication, retry: () -> Unit) {
    val failure = app.rk.lastFailure
    val (heading, sentence) = homeTrouble(app.serverAddress(), failure)
    val why = PageFailure.of(failure)
    if (why == PageFailure.Refused) androidx.compose.runtime.LaunchedEffect(failure) { app.revokedFromPage() }
    PageFailureContent(why, heading, sentence, retry = retry, signInAgain = { app.signInAgainFromPage() }, switchServer = { app.askSwitchServer() })
}

/** "Server wechseln" of any offline page: one question for every tab, the sign-out behind it (iOS `switchServerAsked`). */
fun SwiftlyApplication.askSwitchServer() {
    sheet.value = SheetRequest(translated("Server wechseln"), listOf(Choice("aus", translated("Abmelden"))), null, mapOf("aus" to Glyph.SignOut),
        cautionary = setOf("aus"), note = translated("Du kannst dich jederzeit wieder anmelden.")) { signOff() }
}

/** The page of a failed load for one [PageFailure]: its icon, and "Neu anmelden" as the main button only when the token was refused. */
@Composable
internal fun PageFailureContent(why: PageFailure, heading: String, sentence: String, retry: () -> Unit, signInAgain: () -> Unit, switchServer: (() -> Unit)? = null) {
    fun button(a: PageAction) = when (a) {
        PageAction.SignInAgain -> translated("Neu anmelden") to signInAgain
        PageAction.Retry -> translated("Erneut versuchen") to retry
    }
    // "Server wechseln" only fills the quiet slot when "Neu anmelden" does not (the core's rule for the failed page).
    EmptyState(why.glyph, heading, sentence, primaryButton = button(why.primary),
               quietButton = why.quiet?.let(::button) ?: switchServer?.let { translated("Server wechseln") to it },
               mode = if (why == PageFailure.Offline) de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Offline else de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Error)
}

/**
 * **An empty or failed page** (iOS `SwiftlyStatusPage(symbol:title:text:)`): the package's status page in the app's look. The disc,
 * the title and the gaps are the part's; a page never sets its own size.
 */
@Composable
fun EmptyState(symbol: Glyph, headerLine: String, text: String, loads: Boolean = false,
                primaryButton: Pair<String, () -> Unit>? = null, quietButton: Pair<String, () -> Unit>? = null,
                secondQuietButton: Pair<String, () -> Unit>? = null,
                mode: de.paulherter.swiftly.design.parts.SwiftlyStatusMode = de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Empty) {
    de.paulherter.swiftly.design.parts.SwiftlyStatusPage(
        mode, Modifier.fillMaxSize(),
        de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement.Page,
        symbol = AppLogin.glyph(symbol), title = headerLine, text = text, busy = loads, look = AppLogin.status,
        primary = primaryButton?.let { (title, perform) -> de.paulherter.swiftly.design.parts.SwiftlyStatusAction(title, perform = perform) },
        secondary = secondQuietButton?.let { (title, perform) -> de.paulherter.swiftly.design.parts.SwiftlyStatusAction(title, perform = perform) },
        quiet = quietButton?.let { (title, perform) -> de.paulherter.swiftly.design.parts.SwiftlyStatusAction(title, perform = perform) },
    )
}

/**
 * A failed section inside a page. Mirrors `DisturbHint` in `Sources/Shared/Style.swift`.
 *
 * Counterpart of the full-page `Leerzustand`: that one says "nothing here", this one says "I
 * don't know, the server did not answer". A server error must not appear as "nothing here",
 * and where only the episode list or the similar row did not answer, the rest of the page is
 * there.
 *
 * The wording is the same as in the empty state: the same two catalog keys, set smaller since
 * the page header is already there. A second wording for the same situation would be a second
 * answer to the same question.
 *
 * `address`: who did not answer. Without it, the app's own Jellyfin; on a Seerr page it is
 * Seerr, since a wrong address would send the troubleshooting the wrong way.
 *
 * `erneut`: only where there is something to repeat. If the section reloads with the whole
 * page, the button is absent: one that loads the page twice is worse than none.
 *
 * `loads`: a retry is on its way, the button waits instead of vanishing, so the block keeps its height.
 *
 * `spacingTop` is 40 below an empty hint and 0 below a row heading that brings its own spacing.
 */
@Composable
fun DisturbHint(address: String?, modifier: Modifier = Modifier, spacingTop: Dp = 40.dp,
                 retry: (() -> Unit)? = null, loads: Boolean = false) {
    // The package's inline status page (iOS `DisturbHint`): the small drive mark, the title, the sentence and one button.
    de.paulherter.swiftly.design.parts.SwiftlyStatusPage(
        de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Offline, modifier, de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement.Inline,
        symbol = AppLogin.glyph(Glyph.DriveX), title = translated("Server ist abgetaucht"),
        text = translated("%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?", address ?: translated("Der Server")),
        busy = loads, look = AppLogin.status, top = spacingTop,
        primary = retry?.let { go -> de.paulherter.swiftly.design.parts.SwiftlyStatusAction(translated("Erneut versuchen"), perform = go) },
    )
}

/**
 * Mirrors `SwipeRow` in `Style.swift`: dragging left reveals an action, 96 wide. Open or
 * closed, never in between. Dragged past 168 it triggers itself and snaps shut; the row changes
 * its check mark at the same moment, which hides the snap. The color behind only appears while
 * dragging, otherwise it flashes when the list is built.
 */
@Composable
fun SwipeRow(symbol: Glyph, text: String, color: Color = Theme.accent, perform: () -> Unit, content: @Composable () -> Unit) {
    val density = LocalDensity.current
    val inputField = with(density) { 96.dp.toPx() }
    val threshold = with(density) { 168.dp.toPx() }
    val distance = remember { Animatable(0f) }
    val run = rememberCoroutineScope()
    // A tick when the action triggers, on a tap on the field and on the full swipe;
        // `SwipeRow` on iOS gives one too.
    val jerk = rememberJerk()
    Box(Modifier.fillMaxWidth()) {
        Box(Modifier.matchParentSize().graphicsLayer { alpha = if (distance.value < -0.5f) 1f else 0f }.background(color)) {
            Column(Modifier.align(Alignment.CenterEnd).width(96.dp).fillMaxHeight()
                    .onTap { jerk(Jerk.Medium); run.launch { distance.snapTo(0f) }; perform() },
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Symbol(symbol, 17.dp, color = Theme.reason, strength = Strength.Semibold)
                Text(text, style = Theme.small.copy(fontSize = 11.sp, fontWeight = FontWeight.Medium), color = Theme.reason)
            }
        }
        // Opaque only while dragging: then the action color lies underneath. Closed, the row is
                // transparent; a solid ground drew a hard edge over image color at the first episode.
        Box(Modifier.graphicsLayer { translationX = distance.value }.drawBehind { if (distance.value < -0.5f) drawRect(Theme.reason) }
            .draggable(rememberDraggableState { d -> run.launch { distance.snapTo((distance.value + d).coerceAtMost(0f)) } },
                Orientation.Horizontal,
                onDragStopped = { tempo ->
                    when {
                        -distance.value > threshold -> { jerk(Jerk.Medium); perform(); distance.snapTo(0f) }
                        -distance.value > inputField / 2 || tempo < -700 * density.density -> distance.animateTo(-inputField, Motion.leap())
                        else -> distance.animateTo(0f, Motion.leap())
                    }
                })) {
            content()
        }
    }
}

// MARK: Sheet

/** `beside`: the detail after the text in 12, "· 10 Folgen" in the Seerr season sheet. */
data class Choice(val value: String, val text: String, val beside: String? = null)

/** What a `SelectionSheet` shows. `select` receives the entry's `value`. */
class SheetRequest(val title: String, val entries: List<Choice>, val selected: String?,
                  /** Icon per `value`, the `ActionSheet` on iOS; without it the `SelectionSheet`. */
                  val icons: Map<String, Glyph> = emptyMap(),
                  /** Multi-select with an initial set: then a tap does not close, the footer confirms. */
                  val moreCompartment: Set<String>? = null,
                  /** Rows that cannot be chosen, with their reason ("vorhanden"). A dead check mark would be worse than none. */
                  val locked: Map<String, String> = emptyMap(),
                  /** Actions in `warning`: `TitleAction.cautionary` ("Entfernen", "Alles entfernen"). */
                  val cautionary: Set<String> = emptySet(),
                  val completionText: (Int) -> String = { "" },
                  val completion: ((Set<String>) -> Unit)? = null,
                  /** Own content instead of the rows: the download sheet has values and buttons, no choice. */
                  val content: (@Composable ColumnScope.(close: () -> Unit) -> Unit)? = null,
                  /**
                   * Own content scrolls inside the card when the room is short (landscape, keyboard up). A content that
                   * pins rows below its own scroll area (the report sheet: send stays in view) sets this false and scrolls itself.
                   */
                  val scrollContent: Boolean = true,
                  /**
                                     * A heading before an entry (`value` -> heading): divider, then the heading. In the
                                     * title menu of Movies and Series this puts "Bibliotheken" above the libraries, set
                                     * apart from "Alle" and "Sammlungen", which are not libraries (`SelectionSheet.category`).
                                     */
                  val categories: Map<String, String> = emptyMap(),
                  /**
                                     * TV only: a paragraph under the panel heading, what the phone sheet shows as its own
                                     * content (watch together: title, who is watching, what applies).
                                     */
                  val subline: String? = null,
                  /**
                   * `SheetModifier.dimmed`: false lays the card over the page with **no scrim** and
                   * no tap beside it to close (the looks panel over the home page in the look).
                   */
                  val dimmed: Boolean = true,
                  /** TV: long rows wrap instead of being cut off (the line of a version choice: name, size, codec). */
                  val longRows: Boolean = false,
                  /** The generic heading; off when the content brings its own (looks panel, support). */
                  val heading: Boolean = true,
                  /**
                   * Apple's large sheet (`presentationDetents([.large])`): full height under the
                   * status bar, ground `reason` instead of `area`. The content column fills it.
                   */
                  val full: Boolean = false,
                  /** One quiet line under the title, for a question that needs a word of reassurance (`note`). */
                  val note: String? = null,
                  /** The check mark of the chosen row in the accent (season sheet), otherwise white. */
                  val accentCheck: Boolean = false,
                  /** Drawn behind the content over the whole card (`SheetModifier.light`, `LookGlowLayer`). */
                  val backdrop: (@Composable BoxScope.() -> Unit)? = null,
                  /** Several rows ticked at once (the filter sheet: status, years and language); `selected` is then ignored. */
                  val ticked: Set<String>? = null,
                  /** Rows that show but do nothing (the filter sheet's "loading" line). */
                  val inactive: Set<String> = emptySet(),
                  /** Own content inside the package's glass sheet (title, content with its own rows, line and cancel), not the old card. */
                  val carrier: Boolean = false,
                  val select: (String) -> Unit)

/**
 * Mirrors `SelectionSheet` + `SheetModifier` in `Style.swift`. Lies above the bar: on iOS the
 * sheet hangs behind `.sectionBar()`. So the main view holds it (`app.sheet`), not the page
 * that opens it.
 *
 * The card springs like Apple's sheet (`sheetMotion`), follows the finger 1:1 downward and
 * upward only against the rubber edge; the scrim brightens along while dragging.
 */
@Composable
fun SheetStatus(app: SwiftlyApplication) {
    val wish = app.sheet.value
    // The last request of each carrier stays so its card leaves with content when closing. Both carriers stay composed once used:
    // a carrier composed anew while its sheet is already wanted (the other kind was the last one) would appear without its enter.
    val lastPart = remember { arrayOfNulls<SheetRequest>(1) }
    val lastCard = remember { arrayOfNulls<SheetRequest>(1) }
    // A plain choice or action list is drawn by the package's sheet (`SwiftlySheetCarrier`), which brings its own back handling.
    val viaPart = wish?.viaPart() == true
    if (wish != null) { if (viaPart) lastPart[0] = wish else lastCard[0] = wish }
    val partOpened = wish != null && viaPart
    val opened = wish != null && !viaPart
    val close = { app.sheet.value = null }
    val pull = remember { Animatable(0f) }
    var height by remember { mutableIntStateOf(1) }
    val run = rememberCoroutineScope()
    // Back pulls the card along, like dragging the handle, up to a quarter of its height. On release
        // it leaves; if cancelled it springs back. Otherwise it would close only at the end of the
        // gesture, without preview.
    androidx.activity.compose.PredictiveBackHandler(enabled = opened) { events ->
        try {
            events.collect { e -> pull.snapTo(e.progress * height * 0.25f) }
            close()
        } catch (e: kotlinx.coroutines.CancellationException) {
            run.launch { pull.animateTo(0f, spring(dampingRatio = 0.956f, stiffness = 280f)) }
            throw e
        }
    }
    LaunchedEffect(wish) { if (wish != null) pull.snapTo(0f) }
    // `dimmed: false` (the looks panel over the real home page): no scrim and no tap beside the
    // card; the page stays visible and untouched, as in `SheetModifier`.
    val dimmed = lastCard[0]?.dimmed ?: true
    val scrim by animateFloatAsState(if (opened && dimmed) 0.55f else 0f, Motion.sheet(), label = "schleier")
    val scrimPresent by remember { derivedStateOf { scrim > 0.001f } }
    // iPad: the card stays 600 wide and centred (`SheetModifier`, `maxWidth: 600`).
    val wide = androidx.compose.ui.platform.LocalConfiguration.current.smallestScreenWidthDp >= 600
    lastPart[0]?.let { w -> PartSheet(w, partOpened, close) }
    Box(Modifier.fillMaxSize()) {
        // Alpha in the graphics layer: recomposes only when the scrim appears or leaves.
        if (scrimPresent) Box(Modifier.fillMaxSize()
            .graphicsLayer { alpha = scrim * (1f - (pull.value / height).coerceIn(0f, 1f)) }
            .background(Color.Black).then(if (dimmed) Modifier.onTap(close) else Modifier))
        // A card narrower than the window floats: rounded on all four corners with a margin below (iOS `floating`).
        AnimatedVisibility(opened, Modifier.align(Alignment.BottomCenter)
                .then(if (wide) Modifier.widthIn(max = 600.dp).padding(bottom = SwiftlyTokens.Spacing.md.dp) else Modifier),
            enter = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), slideInVertically(Motion.sheet()) { it }),
            exit = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), slideOutVertically(Motion.sheet()) { it })) {
            lastCard[0]?.let { w -> SheetCard(w, pull, { h -> height = h }, close, floating = wide) }
        }
    }
}

/** A request the package's selection or action sheet can show as it is: no multi-select, locks, notes, own content or extras. */
private fun SheetRequest.viaPart(): Boolean = carrier ||
    content == null && moreCompartment == null && ticked == null && inactive.isEmpty() && locked.isEmpty() && !accentCheck &&
        note == null && !full && backdrop == null && heading && dimmed && entries.all { it.beside == null } &&
        (icons.isEmpty() || entries.all { it.value in icons })

/** The sheet look of the app for the package's sheet: its accent and warning, its icons by the glyph's name. */
@Composable
private fun appSheetLook(): de.paulherter.swiftly.design.parts.SwiftlySheetLook {
    val accent = Theme.accent
    val warning = Theme.warning
    return remember(accent, warning) {
        de.paulherter.swiftly.design.parts.SwiftlySheetLook(
            accent = accent, warning = { warning },
            // The size the package passes only picks the stroke on iOS; the row draws the glyph at its own size (`labelRow`).
            icon = { name, _ ->
                val glyph = if (name == "checkmark") Glyph.Checkmark else Glyph.valueOf(name)
                AppLogin.glyph(glyph)
            },
            cancel = translated("Abbrechen"),
        )
    }
}

/** **The choice and action sheets are the package's** (iOS `SelectionSheet`, `ActionSheet`): rows of 52, the hairline above Cancel. */
@Composable
private fun PartSheet(w: SheetRequest, opened: Boolean, close: () -> Unit) {
    androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook provides appSheetLook()) {
        de.paulherter.swiftly.design.parts.SwiftlySheetCarrier(opened, { if (!it) close() }) {
            val own = w.content
            if (w.carrier && own != null) {
                de.paulherter.swiftly.design.parts.SwiftlySheetTitle(w.title)
                own(close)
            } else if (w.icons.isEmpty()) {
                de.paulherter.swiftly.design.parts.SwiftlySelectionList(
                    close, w.title, w.entries, { it.text }, { it.value == w.selected }, { w.select(it.value) }, { w.categories[it.value] },
                )
            } else {
                de.paulherter.swiftly.design.parts.SwiftlyActionList(close, w.title, w.entries.map { e ->
                    de.paulherter.swiftly.design.parts.SwiftlySheetAction(w.icons.getValue(e.value).name, e.text, e.value in w.cautionary) { w.select(e.value) }
                })
            }
        }
    }
}

/** `UIScrollView`'s rubber edge, Apple's coefficient c = 0.55. */
private fun rubber(distance: Float, d: Float): Float = (1f - 1f / (distance * 0.55f / d + 1f)) * d

@Composable
private fun SheetCard(w: SheetRequest, pull: Animatable<Float, AnimationVector1D>, heightReport: (Int) -> Unit, close: () -> Unit, floating: Boolean = false) {
    val density = LocalDensity.current.density
    val run = rememberCoroutineScope()
    var height by remember { mutableIntStateOf(1) }
    val raw = remember { floatArrayOf(0f) }
    var pick by remember(w) { mutableStateOf(w.moreCompartment) }
    // Corner 28 (`cornerSheet`), not 16. A sheet from below is the largest rounding on the scale;
        // `eckeFlaeche` belongs to the panel in the picture.
    val top = if (floating) smoothRoundedShape(topStart = Theme.cornerSheet, topEnd = Theme.cornerSheet, bottomStart = Theme.cornerSheet, bottomEnd = Theme.cornerSheet)
               else smoothRoundedShape(topStart = Theme.cornerSheet, topEnd = Theme.cornerSheet)
    // Apple's large sheet: ground `reason`, full height under the status bar.
    val ground = if (w.full) Theme.reason else Theme.area
    val glassy = !w.full
    Box(Modifier.fillMaxWidth()
        .then(if (w.full) Modifier.statusBarsPadding().padding(top = 10.dp).fillMaxHeight() else Modifier)
        .onSizeChanged { height = it.height; heightReport(it.height) }
        // A placement offset, not a layer translation: the blur behind the glass finds the card's real place on every frame.
        .offset { androidx.compose.ui.unit.IntOffset(0, pull.value.roundToInt()) }
        // The surface extends under the card: if it springs past its target, nothing shows below.
        .then(if (floating) Modifier else Modifier.drawBehind { drawRect(if (glassy) Theme.area else ground, topLeft = Offset(0f, size.height - 1f), size = Size(size.width, 400.dp.toPx())) })
        .clip(top).then(if (glassy) Modifier else Modifier.background(ground))
        // 1 dp hairline on the top edge, no shadow (iPhone sheet card); the glass draws its own rim.
        .then(if (glassy) Modifier else Modifier.border(1.dp, Theme.margin, top))
        .draggable(rememberDraggableState { d ->
                raw[0] += d
                val target = if (raw[0] >= 0f) raw[0] else -rubber(-raw[0], height.toFloat())
                run.launch { pull.snapTo(target) }
            }, Orientation.Vertical,
            onDragStarted = { raw[0] = pull.value },
            onDragStopped = { tempo ->
                // A quarter of the height or a fast flick closes; otherwise it springs back. When flicked the
                                // card leaves at its own speed instead of stalling briefly.
                if (pull.value > height * 0.25f || tempo > 700 * density) {
                    pull.animateTo(height.toFloat(), Motion.toss(), initialVelocity = tempo.coerceAtLeast(0f))
                    close()
                }
                else { raw[0] = 0f; pull.animateTo(0f, spring(dampingRatio = 0.956f, stiffness = 280f), initialVelocity = tempo) }
            })
        ) {
        // The choice sheets with extras (sort, season, filter) are glass like the package's sheet: the blurred page under a dark tint.
        if (glassy) {
            val glassHaze = de.paulherter.swiftly.design.parts.LocalSwiftlyHaze.current ?: de.paulherter.swiftly.design.parts.LocalSwiftlyHazeStack.current?.top
            androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyHaze provides glassHaze) {
                Box(Modifier.matchParentSize().swiftlyGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Blatt, top))
            }
        }
        w.backdrop?.invoke(this)
        // Glass on the card blurs the card, not the page under the sheet (see `LocalSwiftlyGlassGround`).
        androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyGlassGround provides ground) {
        Column(Modifier.fillMaxWidth().then(if (w.full) Modifier.fillMaxHeight() else Modifier)
            // The keyboard lifts the card instead of covering its foot; what does not fit above it scrolls (below).
            .navigationBarsPadding().imePadding()) {
            Box(Modifier.align(Alignment.CenterHorizontally).padding(top = 8.dp).size(36.dp, 5.dp)
                .clip(CircleShape).background(Color.White.copy(alpha = 0.18f)))
            // Heading 17 semibold, 5 above / 14 below, and no line below. The line used to separate the
            // heading from its own rows.
            // The package's sheet heading type (`SwiftlySheetTitle`: heading.section 20 semibold), as the title menu and iOS
            // (Sheet.swift:77); `Theme.section` is the old 22 bold (round 7, cell 3).
            if (w.heading) Text(w.title, style = de.paulherter.swiftly.design.parts.partText(de.paulherter.swiftly.design.SwiftlyTokens.TypeScale.headingSection),
                 color = Theme.font, maxLines = 1,
                 modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 4.dp, bottom = if (w.note != null) 4.dp else 14.dp))
            w.note?.let {
                Text(it, style = Theme.small, color = Theme.fontQuiet,
                     modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = 14.dp))
            }
            val own = w.content
            when {
                // Bounded by the room above the keyboard: `weight(fill = false)` keeps a short content at its own height.
                own != null && !w.full -> Column(Modifier.weight(1f, fill = false)
                    .then(if (w.scrollContent) Modifier.verticalScroll(rememberScrollState()) else Modifier)) { own(close) }
                own != null -> own(close)
                w.moreCompartment != null -> SeasonSelection(w, pick.orEmpty(), { pick = it }, close)
                w.icons.isNotEmpty() -> Actions(w, close)
                else -> SelectionRows(w, close)
            }
        }
        }
    }
}

/** The cancel row at the foot of a sheet, `SheetCancel`: 15 Medium `schriftLeise`, at least 54. */
@Composable
internal fun SheetCancel(close: () -> Unit) {
    Box(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow(close), contentAlignment = Alignment.Center) {
        Text(translated("Abbrechen"), style = Theme.buttonText, color = Theme.font)
    }
}

/** `SheetLine`: full width, from card edge to card edge. */
@Composable
internal fun SheetLine() = Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))

/**
 * Mirrors `SelectionSheet` in `Style.swift`. The check mark is on the left and always there as
 * space, even when it shows nothing, otherwise the labels shift when the choice changes.
 * Chosen means full white and semibold, not accent: "this is it" is rank, not state. 17 on at
 * least 52, no lines between rows, at most 340 high, then Cancel.
 */
@Composable
private fun SelectionRows(w: SheetRequest, close: () -> Unit) {
    val list = rememberScrollState()
    // The fade says that rows run on below the fold (the filter sheet's year and language rows sit there); `sheetListFade` as on iOS.
    // A list with headings (the filter sheet: status, release year, language) is the package's list (iOS `SwiftlySheet`): at most
    // `sheetListMax`, the language rows below the fold behind the fade.
    Column(Modifier.heightIn(max = if (w.categories.isNotEmpty()) de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.sheetListMax.dp else 340.dp).sheetListFade(list).verticalScroll(list)) {
        w.entries.forEach { e ->
            w.categories[e.value]?.let { over ->
                // The sheet's own hairline across the full card width, then the heading: 11 semibold tracked, normal case,
                // `schriftSehrLeise`, `tileSpacing` above, 4 below.
                SheetLine()
                Text(over, style = Theme.group, color = Theme.fontVeryQuiet, // normal case: iOS Sheet.swift:310 `Text(over)`
                     modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing)
                         .padding(top = Theme.tileSpacing, bottom = 4.dp).semantics { heading() })
            }
            val an = if (w.ticked != null) e.value in w.ticked else e.value == w.selected
            val idle = e.value in w.inactive
            // Rows of `size.row-pick` (52) like the package's selection list and iOS `SelectionSheet` (Sheet.swift `minHeight: rowPick`).
            Row(Modifier.fillMaxWidth().heightIn(min = de.paulherter.swiftly.design.SwiftlyTokens.Size.rowPick.dp)
                    .then(if (idle) Modifier else Modifier.pressRow { close(); w.select(e.value) })
                    .padding(horizontal = Theme.edgeSpacing),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Box(Modifier.width(18.dp), contentAlignment = Alignment.Center) {
                    if (an) Symbol(Glyph.Checkmark, 17.dp, color = if (w.accentCheck) Theme.accent else Theme.font, strength = Strength.Semibold)
                }
                Text(e.text, style = Theme.categoryLarge.copy(fontWeight = if (an) FontWeight.SemiBold else FontWeight.Normal, letterSpacing = 0.sp),
                     color = if (an) Theme.font else if (idle) Theme.fontVeryQuiet else Theme.fontQuiet, modifier = Modifier.weight(1f))
            }
        }
    }
    // The hairline above Cancel, as on the package's selection list.
    SheetLine()
    SheetCancel(close)
}

/**
 * Mirrors `ActionSheet` in `Style.swift`: each row triggers something and the sheet closes.
 * Icon 17 in 20 width, 14 to the text, text 17, `warning` for warning actions. Lines between
 * the rows and one above Cancel.
 */
@Composable
private fun Actions(w: SheetRequest, close: () -> Unit) {
    w.entries.forEachIndexed { i, e ->
        if (i > 0) SheetLine()
        val color = if (e.value in w.cautionary) Theme.warning else Theme.font
        Row(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow { close(); w.select(e.value) }
                .padding(horizontal = Theme.edgeSpacing),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.width(Theme.characterColumn), contentAlignment = Alignment.Center) {
                w.icons[e.value]?.let { Symbol(it, 17.dp, color = color) }
            }
            Text(e.text, style = Theme.categoryLarge.copy(fontWeight = FontWeight.Normal, letterSpacing = 0.sp), color = color,
                 modifier = Modifier.weight(1f))
        }
    }
    SheetLine()
    SheetCancel(close)
}

/**
 * Mirrors `View.sheetListFade()` on Apple: **a sheet's list fades at the edge where more rows run on** (24 dp of travel,
 * 36 dp deep, in steps of a tenth). A list cut at a hard line looked like it ended there; the fade shows only where
 * something is hidden, so a list that fits keeps clean edges. Put it after the height limit and before `verticalScroll`.
 */
fun Modifier.sheetListFade(state: androidx.compose.foundation.ScrollState): Modifier = this
    .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val travel = 24.dp.toPx()
        val depth = minOf(36.dp.toPx(), size.height / 2)
        fun step(v: Float) = (kotlin.math.round(v.coerceIn(0f, travel) / travel * 10f)) / 10f
        val top = step(state.value.toFloat())
        val bottom = step((state.maxValue - state.value).toFloat())
        if (top > 0f) drawRect(Brush.verticalGradient(listOf(Color.Black.copy(alpha = top), Color.Transparent), startY = 0f, endY = depth),
            size = androidx.compose.ui.geometry.Size(size.width, depth), blendMode = androidx.compose.ui.graphics.BlendMode.DstOut)
        if (bottom > 0f) drawRect(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = bottom)), startY = size.height - depth, endY = size.height),
            topLeft = androidx.compose.ui.geometry.Offset(0f, size.height - depth), size = androidx.compose.ui.geometry.Size(size.width, depth),
            blendMode = androidx.compose.ui.graphics.BlendMode.DstOut)
    }

/**
 * Mirrors `seasonSheet` in `SeerrDetailView.swift`: checkbox on the right, rows 15 on at least
 * 50 without lines, at most 320 high; below, a full-width line and the confirm button, 15
 * semibold on at least 54, in accent once something is chosen.
 */
@Composable
private fun SeasonSelection(w: SheetRequest, amount: Set<String>, setDown: (Set<String>) -> Unit, close: () -> Unit) {
    val list = rememberScrollState()
    Column(Modifier.heightIn(max = 320.dp).sheetListFade(list).verticalScroll(list)) {
        w.entries.forEach { e ->
            val reason = w.locked[e.value]
            val an = e.value in amount
            Row(Modifier.fillMaxWidth().heightIn(min = 50.dp)
                    .then(if (reason != null) Modifier else Modifier.pressRow { setDown(if (an) amount - e.value else amount + e.value) })
                    .padding(horizontal = Theme.edgeSpacing),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(e.text, style = Theme.body, color = if (reason == null) Theme.font else Theme.fontVeryQuiet)
                e.beside?.let { Text(it, style = Theme.small, color = Theme.fontVeryQuiet) }
                Spacer(Modifier.weight(1f).widthIn(min = 8.dp))
                if (reason != null) Text(reason, style = Theme.small, color = Theme.fontVeryQuiet)
                else Symbol(if (an) Glyph.CheckboxFilled else Glyph.Checkbox, 17.dp, color = if (an) Theme.accent else Theme.fontVeryQuiet)
            }
        }
    }
    SheetLine()
    val completion = w.completion
    Box(Modifier.fillMaxWidth().heightIn(min = 54.dp)
            .then(if (amount.isEmpty() || completion == null) Modifier else Modifier.pressRow { close(); completion(amount) }),
        contentAlignment = Alignment.Center) {
        Text(w.completionText(amount.size), style = Theme.listTitle, color = if (amount.isEmpty()) Theme.fontVeryQuiet else Theme.accent)
    }
}

/**
 * `setContent` with the app font (Onest) as the default text style: a `Text` without its own style would otherwise
 * fall back to the system font. The iPhone sets `.font(.app)` at the root the same way.
 */
fun androidx.activity.ComponentActivity.setInterContent(content: @Composable () -> Unit) =
    setContent {
        androidx.compose.material3.ProvideTextStyle(
            androidx.compose.ui.text.TextStyle(fontFamily = de.paulherter.swiftly.shared.AppFont)) {
            // What the design parts need from the app: the system back for their sheets and menus, the image loader for
            // server pictures, and one host for the glass menus (tile long press, button menus) above everything.
            androidx.compose.runtime.CompositionLocalProvider(
                de.paulherter.swiftly.design.parts.LocalSwiftlyBackHandler provides { enabled, onBack ->
                    androidx.activity.compose.BackHandler(enabled, onBack)
                },
                de.paulherter.swiftly.design.parts.LocalSwiftlyImageLoader provides { url, modifier ->
                    coil3.compose.AsyncImage(model = url, contentDescription = null, contentScale = ContentScale.Crop, modifier = modifier)
                },
            ) {
                de.paulherter.swiftly.shared.ProvideReduceMotion { de.paulherter.swiftly.design.parts.SwiftlyMenuHost(Modifier.fillMaxSize(), content) }
            }
        }
    }

/** The one loading ring (iOS: one spinner): stroke scales with the size, round caps. */
@Composable
fun Spinner(size: Dp, color: Color = Theme.fontQuiet, modifier: Modifier = Modifier) {
    androidx.compose.material3.CircularProgressIndicator(modifier.size(size), color = color,
        strokeWidth = (size.value / 8f).coerceIn(2f, 4f).dp, strokeCap = androidx.compose.ui.graphics.StrokeCap.Round)
}

/** How far a page's content has shrunk (0 = not at all): set around a page that lies under a zooming title, read where `HeaderAndContent` draws the content. */
val LocalPageRecede = androidx.compose.runtime.compositionLocalOf<() -> Float> { { 0f } }
