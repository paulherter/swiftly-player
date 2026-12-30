// Twin of Parts/PlayerControls.swift: the video player's controls as one part with modes: transport (back, play/pause, forward), the
// time row with the scrubber (rest, drag, chapters, preview), the glass capsule with its glyph buttons, the skip pill and the
// layer pick row. The part only draws; playback, timers and the engine stay in the app, which passes icons, texts and the numbers
// it computes and takes the events out.
//
// iOS -> Android:
// - `Date`-based clocks (`fill`) take epoch milliseconds: `(Long) -> Float`.
// - `Binding<Double>` of the scrubber becomes `position` plus `onPosition` (the drag writes through it, like the binding did).
// - `CGImage` becomes `ImageBitmap`; `Image` symbols become the app's icon slot (`SwiftlyPlayerIcon`, SwiftlyCloseButton.kt).
// - SF symbol effects: the bounce of a used button is a short scale pulse ([rememberPlayerBounce]); play/pause is `replace.offUp` (the
//   old symbol is gone at once, the new one scales up); the skip arrows slide past each other (`replace.downUp`); with Reduce Motion
//   nothing animates.
// - The glyph button's hit area cannot reach past its box (Compose has no `contentShape` inset); the boxes are 44 x 40 and 40 x 40 as
//   on iOS, the two extra points of reach are not ported.
// - `swiftlyFixedHeightType`: the skip pill caps the system text size through `SwiftlyFixedHeightType`.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.design.swiftlyText
import kotlinx.coroutines.delay
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** What the controls are for. */
enum class SwiftlyPlayerMode {
    /** A film or episode: transport and a scrubber with elapsed and remaining time. */
    Video,
    /** A live channel: no transport, no scrubber; the programme's range and how far it is. */
    Live,
}

/** Values the controls need that no design token names yet (everything else comes from `SwiftlyTokens`). */
object SwiftlyPlayerTheme {
    /** One symbol of the capsule sits in a box this big (Lucide's 24 grid, scaled optically per glyph). */
    const val capsuleGlyph = 19f // PlayerControls.swift:19
    /** A half of the capsule is this wide; a circle (the X) is as wide as it is tall. */
    const val capsuleHalfWidth = 44f // PlayerControls.swift:21
    /** Gap between the capsule and the X. */
    val railGap: Float = SwiftlyTokens.Spacing.sm
    /** The tap area of a capsule glyph reaches this far past its box (not ported: see the file header). */
    const val glyphReach = 2f // PlayerControls.swift:25
    /** The glyph column of a layer's pick row (check or person), so every name starts on one edge. */
    const val pickGlyphColumn = 18f // PlayerControls.swift:27

    /** Sizes of the transport per device and width: the skip icon, the play icon and the edge of their round buttons. */
    class Transport(val skipIcon: Float, val playIcon: Float, val skipBox: Float, val playBox: Float, val gap: Float)

    fun transport(device: SwiftlyDevice, compact: Boolean): Transport = when (device) {
        SwiftlyDevice.Tv -> Transport(skipIcon = 44f, playIcon = 72f, skipBox = 80f, playBox = 112f, gap = 80f) // :39
        // Desktop: plain glyphs in the middle of the picture, sized for a pointer.
        SwiftlyDevice.Desktop -> Transport(
            skipIcon = 44f, playIcon = 52f, skipBox = 48f, playBox = 60f, // :41
            gap = SwiftlyTokens.Spacing.xl * 2 + SwiftlyTokens.Spacing.lg,
        )
        // Compact skip boxes at the 44 pt minimum (they are hit blind in the dark); the gap gives back the 8 so the row keeps its width.
        else -> if (compact) Transport(24f, 36f, SwiftlyTokens.Size.controlHeight, 60f, 30f) // :45
        else Transport(30f, 48f, 46f, 78f, 52f) // :46
    }

    /** Gap between the time, the scrubber and the remaining time. */
    private const val timeGapTouch = 14f // PlayerControls.swift:51
    fun timeGap(device: SwiftlyDevice): Float = if (device == SwiftlyDevice.Tv) SwiftlyTokens.TV.Spacing.md else timeGapTouch

    /** The time labels: the caption on touch and desktop, the tile title step at three metres. */
    fun timeToken(device: SwiftlyDevice): TypeToken =
        if (device == SwiftlyDevice.Tv) {
            TypeToken(SwiftlyTokens.TV.Metrics.tileFont, TypeWeight.Regular, 0f, SwiftlyTokens.TV.Size.playerRowTv)
        } else if (device == SwiftlyDevice.Phone) SwiftlyTokens.TypeScale.captionStrong else SwiftlyTokens.TypeScale.captionDefault

    /** The time under the preview still. */
    fun previewTimeToken(device: SwiftlyDevice): TypeToken =
        if (device == SwiftlyDevice.Tv) {
            TypeToken(SwiftlyTokens.TV.Metrics.body, TypeWeight.Semibold, 0f, SwiftlyTokens.TV.Metrics.body)
        } else SwiftlyTokens.TypeScale.labelGroup

    /** Height of the row that holds the times and the scrubber. */
    fun rowHeight(device: SwiftlyDevice): Float =
        if (device == SwiftlyDevice.Tv) SwiftlyTokens.TV.Size.playerRowTv else SwiftlyTokens.Size.controlHeight

    /** Chapters are separated by a gap as wide as a notch; no piece gets narrower than `minPiece`. */
    const val pieceGap = SwiftlyProgressTheme.notchWidth
    const val minPiece = 8f // PlayerControls.swift:71

    /** The preview box above the handle: width of the still, per device. */
    fun previewWidth(device: SwiftlyDevice): Float = when (device) {
        SwiftlyDevice.Phone, SwiftlyDevice.Desktop -> 160f // :75
        SwiftlyDevice.Pad -> 200f // :76
        SwiftlyDevice.Tv -> 200f * SwiftlyTokens.TV.factor
    }

    /** The next-episode card's pills. */
    const val pillHeight = 40f // PlayerControls.swift:82
    const val pillGlyphGap = 8f // PlayerControls.swift:83
}

/** The app's icon set as the menu look hands it out, in the shape the player parts take (`SwiftlyPlayerIcon`). */
@Composable
internal fun rememberLookIcon(): SwiftlyPlayerIcon {
    val look = LocalSwiftlyMenuLook.current
    val icon: SwiftlyPlayerIcon = { name, size -> DrawGlyph(look.icon(name, size), size.dp, LocalContentColor.current) }
    return icon
}

// MARK: - Press

/**
 * Press answers at once and lets go over the press spring; with Reduce Motion nothing scales. [shape] fills while pressed
 * (and quietly while [open]); `null` draws no surface.
 */
@Composable
private fun Modifier.swiftlyPlayerPress(
    source: MutableInteractionSource,
    shape: Shape?,
    scale: Float,
    open: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
): Modifier {
    val pressed by source.collectIsPressedAsState()
    val s = partPressScale(pressed, scale)
    val tone by animateColorAsState(
        if (pressed) SwiftlyTokens.Colors.surfaceSelected.color else if (open) SwiftlyTokens.Colors.ringProgress.color else Color.Transparent,
        if (pressed) motion(SwiftlyMotion.Role.Instant) else motion(SwiftlyMotion.Role.Press), label = "playerPressTone",
    )
    return this
        .graphicsLayer { scaleX = s; scaleY = s }
        .then(if (shape != null) Modifier.background(tone, shape) else Modifier)
        .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
}

// MARK: - Transport

/** One round button of the transport. */
@Composable
fun SwiftlyPlayerTransportButton(
    symbol: String,
    size: Float,
    box: Float,
    label: String,
    icon: SwiftlyPlayerIcon,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    seconds: String? = null,
    tick: Int = 0,
    swapQuickly: Boolean = false,
    pointer: Boolean = false,
    seeThrough: Boolean = false,
) {
    val reduce = LocalReduceMotion.current
    val source = remember { MutableInteractionSource() }
    val hovered by source.collectIsHoveredAsState()
    val hover by animateFloatAsState(
        if (pointer && hovered && !reduce) SwiftlyTokens.State.playerHoverScale else 1f, motion(SwiftlyMotion.Role.Quick), label = "transportHover",
    )
    val bounce = rememberPlayerBounce(tick)
    val slideOffset: androidx.compose.animation.core.FiniteAnimationSpec<IntOffset> = motion(SwiftlyMotion.Role.Quick)
    val fade: androidx.compose.animation.core.FiniteAnimationSpec<Float> = motion(SwiftlyMotion.Role.Quick)
    // Proportional digits: the tabular "1" pushed "10" apart and to the right of the ring's middle.
    val glyphStyle = partDrawnText(size * secondsShare, TypeWeight.Bold).copy(color = SwiftlyTokens.Colors.textPrimary.color)
    Box(
        modifier
            .graphicsLayer { scaleX = hover; scaleY = hover }
            .swiftlyPlayerPress(source, null, SwiftlyTokens.State.pressedScale, open = false, enabled = true, onClick = onClick)
            .hoverable(source)
            .size(box.dp)
            // One element with the button's own box in every state, the label and the id of the symbol.
            .semantics(mergeDescendants = true) { contentDescription = label; testTag = "control-$symbol" },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(size.dp).graphicsLayer { alpha = if (seeThrough) 0f else 1f; scaleX = bounce(); scaleY = bounce() },
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color) {
                if (reduce) {
                    icon(symbol, size)
                } else if (swapQuickly) {
                    val arrival = rememberSymbolArrival(symbol)
                    Box(Modifier.graphicsLayer {
                        val a = arrival()
                        alpha = a.coerceIn(0f, 1f)
                        val s = arrivalScale + (1f - arrivalScale) * a
                        scaleX = s
                        scaleY = s
                    }) { icon(symbol, size) }
                } else {
                    // Without this the two symbols would cross-fade, which looks like a bug (`replace.downUp`).
                    AnimatedContent(
                        targetState = symbol,
                        transitionSpec = {
                            (slideInVertically(slideOffset) { it / 2 } + fadeIn(fade)) togetherWith
                                (slideOutVertically(slideOffset) { -it / 2 } + fadeOut(fade))
                        },
                        label = "transportSymbol",
                    ) { name -> icon(name, size) }
                }
                if (seconds != null) BasicText(seconds, Modifier.offset(y = (size * secondsDrop).dp), style = glyphStyle)
            }
        }
    }
}

/**
 * The bounce of a used symbol (`symbolEffect(.bounce, options: .speed(1.7))`): a short rise and a spring back, once per change of [tick];
 * none with Reduce Motion. The buttons and the disc of a double tap share it, so both look like the same jump.
 */
@Composable
fun rememberPlayerBounce(tick: Int): () -> Float {
    val reduce = LocalReduceMotion.current
    val bounce = remember { Animatable(1f) }
    val firstTick = remember { tick }
    val settle: AnimationSpec<Float> = motion(SwiftlyMotion.Role.Pop)
    LaunchedEffect(tick) {
        if (tick == firstTick || reduce) return@LaunchedEffect
        bounce.animateTo(bounceRise, tween(bounceRiseMillis))
        bounce.animateTo(1f, settle)
    }
    return { bounce.value }
}

/** How far the symbol that took the other's place has come (0..1), on the toggle role; the first one stands there. */
@Composable
private fun rememberSymbolArrival(symbol: String): () -> Float {
    val first = remember { symbol }
    val swapped = remember { BooleanArray(1) }
    if (symbol != first) swapped[0] = true
    val arrival = remember(symbol) { Animatable(if (swapped[0]) 0f else 1f) }
    val spec: AnimationSpec<Float> = motion(SwiftlyMotion.Role.Toggle)
    LaunchedEffect(arrival) { arrival.animateTo(1f, spec) }
    return { arrival.value }
}

private const val arrivalScale = 0.5f // where `replace.offUp` starts to scale up; Apple names no number
private const val bounceRise = 1.15f // `symbolEffect(.bounce)`, PlayerControls.swift:179
private const val bounceRiseMillis = 70 // bounce at speed 1.7
// The number inside a skip arrow, as shares of the symbol's size: its font size, and how far it sits below the ring's middle (the
// arrow's tongue reaches into the ring from above, so the free room's middle lies lower). PlayerControls.swift `secondsShare`, `secondsDrop`.
private const val secondsShare = 0.36f
private const val secondsDrop = 0.04f

/** The words of the transport's four buttons (VoiceOver). */
class SwiftlyPlayerTransportLabels(val back: String, val playing: String, val paused: String, val forward: String)

/** Back, play/pause, forward. Video only: a live channel has no transport (`mode == Live` draws nothing). */
@Composable
fun SwiftlyPlayerTransport(
    compact: Boolean,
    running: Boolean,
    backSymbol: String,
    backSeconds: Int,
    forwardSymbol: String,
    forwardSeconds: Int,
    tickBack: Int,
    tickForward: Int,
    labels: SwiftlyPlayerTransportLabels,
    icon: SwiftlyPlayerIcon,
    onBack: () -> Unit,
    onToggle: () -> Unit,
    onForward: () -> Unit,
    modifier: Modifier = Modifier,
    mode: SwiftlyPlayerMode = SwiftlyPlayerMode.Video,
    device: SwiftlyDevice = SwiftlyDevice.current,
    /** The stream stalls: the play/pause spot gives way to the app's loader drawn over it (the button stays tappable). */
    waiting: Boolean = false,
) {
    if (mode != SwiftlyPlayerMode.Video) return
    val m = SwiftlyPlayerTheme.transport(device, compact)
    val pointer = device == SwiftlyDevice.Desktop
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(m.gap.dp), verticalAlignment = Alignment.CenterVertically) {
        SwiftlyPlayerTransportButton(
            symbol = backSymbol, size = m.skipIcon, box = m.skipBox, label = labels.back, icon = icon, onClick = onBack,
            seconds = if (backSeconds > 0) "$backSeconds" else null, tick = tickBack, pointer = pointer,
        )
        SwiftlyPlayerTransportButton(
            symbol = if (running) "pause.fill" else "play.fill", size = m.playIcon, box = m.playBox,
            label = if (running) labels.playing else labels.paused, icon = icon, onClick = onToggle,
            swapQuickly = true, pointer = pointer, seeThrough = waiting,
        )
        SwiftlyPlayerTransportButton(
            symbol = forwardSymbol, size = m.skipIcon, box = m.skipBox, label = labels.forward, icon = icon, onClick = onForward,
            seconds = if (forwardSeconds > 0) "$forwardSeconds" else null, tick = tickForward, pointer = pointer,
        )
    }
}

// MARK: - Scrubber

/** A piece of the bar as a share of the runtime (0...1); chapters cut the bar into pieces. */
class SwiftlyPlayerPiece(val from: Double, val until: Double) {
    /** x and width of the piece in points. The gap is taken half from each neighbour, so the middle of the gap sits on the chapter boundary; nothing is taken at the two ends. */
    fun frame(width: Double, gap: Double): Pair<Double, Double> {
        val left = if (from > 0) gap / 2 else 0.0
        val right = if (until < 1) gap / 2 else 0.0
        val x = from * width + left
        return x to max(until * width - right - x, 0.0)
    }
}

/**
 * One capsule per piece; the piece under the handle rises while the bar is held. Without chapters it is one capsule across the
 * whole width. Drawn in black: the slider uses it as the mask of the bar.
 */
@Composable
private fun SwiftlyPlayerPieceMask(shape: SwiftlyTimeSliderShape, pieces: List<SwiftlyPlayerPiece>) {
    val elevated: Int? =
        if (!shape.raised || pieces.isEmpty()) null else pieces.indexOfLast { it.from <= shape.share.toDouble() }.let { if (it < 0) 0 else it }
    // Only the heights move, not the bar underneath, or the fill would trail the finger on a chapter change.
    val spec: AnimationSpec<Float> = shape.animation ?: snap()
    val heights = pieces.indices.map { i ->
        key(i) { animateFloatAsState(if (i == elevated) shape.thick else shape.thin, spec, label = "pieceHeight") }
    }
    Canvas(Modifier.fillMaxSize()) {
        pieces.forEachIndexed { i, piece ->
            val (x, w) = piece.frame(shape.width.toDouble(), shape.gap.toDouble())
            val h = heights[i].value.dp.toPx()
            drawRoundRect(
                SwiftlyTokens.Colors.baseBlack.color, topLeft = Offset(x.toFloat().dp.toPx(), (size.height - h) / 2),
                size = Size(w.toFloat().dp.toPx(), h), cornerRadius = CornerRadius(h / 2),
            )
        }
    }
}

/** What the preview above the handle shows: the still (if the server has trickplay), the chapter and the time. */
class SwiftlyPlayerPreview(val image: ImageBitmap?, val chapterName: String, val time: String)

/**
 * The scrubber of the video: 4 pt at rest, 6 pt and the handle in the accent while held, split into chapters. Built on
 * [SwiftlyTimeSlider]; the drag writes the position through [onPosition].
 *
 * - [interaction]: `Remote` on TV: the app owns the input and passes [remote]. `Touch` on a phone or pad; `Pointer` on the desktop,
 *   where the preview follows the mouse on hover and [previewFor] (seconds in, the still, chapter and time out) draws it.
 * - [notches]: section boundaries as shares (without those at the two edges). [pieces]: the chapter pieces for a bar width.
 * - [snap]: raw seconds and bar width in, the mark it snaps to out. [onActive]: `true` on touch, `false` on release (the app seeks then).
 */
@Composable
fun SwiftlyPlayerScrubber(
    position: Double,
    onPosition: (Double) -> Unit,
    duration: Double,
    notches: List<Float>,
    hitTop: Float,
    label: String,
    spokenValue: String,
    pieces: (Float) -> List<SwiftlyPlayerPiece>,
    snap: (Double, Float) -> Double?,
    onActive: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    accent: Color? = null,
    onSnap: () -> Unit = {},
    interaction: SwiftlyTimeSliderMode = SwiftlyTimeSliderMode.Touch,
    device: SwiftlyDevice = SwiftlyDevice.current,
    previewFor: ((Double) -> SwiftlyPlayerPreview)? = null,
    remote: SwiftlyRemoteState? = null,
) {
    SwiftlyTimeSlider(
        position = position, duration = duration, mode = interaction, label = label, spokenValue = spokenValue,
        mask = { shape -> SwiftlyPlayerPieceMask(shape, pieces(shape.width)) },
        onCommit = onPosition, modifier = modifier, notches = notches, height = SwiftlyPlayerTheme.rowHeight(device), hitTop = hitTop,
        accent = accent, snap = snap, onSnap = onSnap, onActive = onActive, onScrub = onPosition,
        remote = remote ?: SwiftlyRemoteState(),
        preview = { share ->
            if (previewFor != null) SwiftlyPlayerPreviewBox(device, share.toDouble(), previewFor(share.toDouble() * duration))
        },
    )
}

/** A time in the row's text: the time token, tabular digits, the full text colour. */
@Composable
fun SwiftlyPlayerTimeText(text: String, modifier: Modifier = Modifier) {
    BasicText(text, modifier, style = LocalTextStyle.current.copy(color = LocalContentColor.current), maxLines = 1, softWrap = false)
}

/** Elapsed time, scrubber and remaining time in one row, with the preview above the handle while it is held. */
@Composable
fun SwiftlyPlayerTimeRow(
    elapsed: String,
    held: Boolean,
    share: Double,
    previewImage: ImageBitmap?,
    chapterName: String,
    previewTime: String,
    remaining: @Composable () -> Unit,
    scrubber: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    /** A sign between the elapsed time and the bar (the pause icon on Apple TV). It keeps its room, [signShown] only fades it: times and bar stand still. */
    sign: (@Composable () -> Unit)? = null,
    signShown: Boolean = false,
    /** The widest text each time can take (digits as 8): its width is kept, so the scrubber does not shrink when "9:59" turns "10:00". */
    elapsedReserve: String = "",
    remainingReserve: String = "",
) {
    // Elapsed and remaining time sit on the scrim over the picture, in the full text colour: they are the reason one looks here.
    CompositionLocalProvider(
        LocalTextStyle provides partText(SwiftlyPlayerTheme.timeToken(device)).copy(fontFeatureSettings = "tnum"),
        LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color,
    ) {
        Row(modifier, horizontalArrangement = Arrangement.spacedBy(SwiftlyPlayerTheme.timeGap(device).dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.TV.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
            ) {
                // The slider already speaks both times; read as digits they would be said twice.
                Box(Modifier.clearAndSetSemantics { }, contentAlignment = Alignment.CenterStart) {
                    SwiftlyPlayerTimeText(elapsedReserve, Modifier.alpha(0f))
                    SwiftlyPlayerTimeText(elapsed)
                }
                if (sign != null) {
                    val shown by animateFloatAsState(if (signShown) 1f else 0f, motion(SwiftlyMotion.Role.Select), label = "timeSign")
                    Box(Modifier.graphicsLayer { alpha = shown }.clearAndSetSemantics { }) { sign() }
                }
            }
            Box(Modifier.weight(1f)) {
                scrubber()
                if (held) SwiftlyPlayerPreviewBox(device, share, SwiftlyPlayerPreview(previewImage, chapterName, previewTime))
            }
            Box(contentAlignment = Alignment.CenterEnd) {
                SwiftlyPlayerTimeText(remainingReserve, Modifier.alpha(0f))
                remaining()
            }
        }
    }
}

/**
 * The preview above the handle: the still, below it the chapter and the time. Without trickplay only the time, no empty box. Placed
 * in a frame as wide as the scrubber, its bottom edge just above it.
 */
@Composable
fun SwiftlyPlayerPreviewBox(device: SwiftlyDevice, share: Double, content: SwiftlyPlayerPreview, modifier: Modifier = Modifier) {
    val width = SwiftlyPlayerTheme.previewWidth(device)
    val height = width * 9 / 16 // the still is 16:9
    val line = SwiftlyPlayerTheme.timeToken(device).size
    val gap = SwiftlyTokens.Spacing.xs + 2
    val hasImage = content.image != null
    val chapterStyle = partText(SwiftlyPlayerTheme.timeToken(device)).copy(color = SwiftlyTokens.Colors.textPrimary.color, fontFeatureSettings = "tnum")
    val timeStyle = partText(SwiftlyPlayerTheme.previewTimeToken(device)).copy(color = SwiftlyTokens.Colors.textPrimary.color, fontFeatureSettings = "tnum")
    Layout(
        content = {
            Column(Modifier.widthIn(max = width.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(gap.dp)) {
                if (content.image != null) {
                    val still = smoothRoundedShape(SwiftlyCorner.control.dp)
                    Image(
                        content.image, contentDescription = null, contentScale = ContentScale.Crop,
                        modifier = Modifier.size(width.dp, height.dp).clip(still).border(SwiftlyTokens.Size.edgeLine.dp, SwiftlyTokens.Colors.glassEdge.color, still),
                    )
                }
                // Its own surface: no scrim lies here, and over a white still bare text would not be readable.
                Row(
                    Modifier
                        .background(SwiftlyTokens.Colors.playerLabelSurface.color, RoundedCornerShape(percent = 50))
                        .padding(horizontal = SwiftlyTokens.Spacing.sm.dp, vertical = SwiftlyTokens.Size.playerLabelPadV.dp),
                    horizontalArrangement = Arrangement.spacedBy(gap.dp), verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (content.chapterName.isNotEmpty()) {
                        BasicText(content.chapterName, Modifier.weight(1f, fill = false), style = chapterStyle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    BasicText(content.time, style = timeStyle, maxLines = 1)
                }
            }
        },
        modifier = modifier.fillMaxWidth().clearAndSetSemantics { },
    ) { measurables, constraints ->
        val g = constraints.maxWidth
        val placeable = measurables.first().measure(Constraints(maxWidth = width.dp.roundToPx()))
        val minHalf = previewMinHalf.dp.toPx()
        val half = if (hasImage) width.dp.toPx() / 2 else max(if (content.chapterName.isEmpty()) minHalf else placeable.width / 2f, minHalf)
        val x = min(max(g * share.toFloat(), half), max(g - half, half))
        // Bottom edge just above the hit area; the bar sits in its middle.
        val y = -(((if (hasImage) height + SwiftlyTokens.Size.playerLabelGap else 0f) + line + SwiftlyTokens.Size.playerLabelGap).dp.toPx()) / 2 - SwiftlyTokens.Size.playerLabelLift.dp.toPx()
        layout(g, 0) { placeable.place((x - placeable.width / 2f).roundToInt(), (y - placeable.height / 2f).roundToInt()) }
    }
}

private const val previewMinHalf = 40f // PlayerControls.swift:`max(... , 40)` of the preview's half width

/** The live variant of the time row: the programme's start, how far it is, and when it ends. No timeline to grab. */
@Composable
fun SwiftlyLiveTimeRow(
    start: String,
    share: Float,
    end: String?,
    after: String?,
    barHeight: Float,
    spoken: String,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    /** The room the film player keeps for its two times, so the live bar is exactly as long. */
    startReserve: String = "",
    endReserve: String = "",
) {
    val style = partText(SwiftlyPlayerTheme.timeToken(device)).copy(fontFeatureSettings = "tnum")
    Column(
        modifier.clearAndSetSemantics { contentDescription = spoken },
        verticalArrangement = Arrangement.spacedBy((if (device == SwiftlyDevice.Tv) SwiftlyTokens.TV.Spacing.sm else SwiftlyTokens.Spacing.sm + 2).dp),
    ) {
        if (after != null) BasicText(after, style = style.copy(fontFeatureSettings = null, color = SwiftlyTokens.Colors.textSecondary.color), maxLines = 1, overflow = TextOverflow.Ellipsis)
        // Times are numbers people compare: never wrapped, never cut; the bar between them gives way instead.
        Row(
            Modifier.fillMaxWidth().height(barHeight.dp),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyPlayerTheme.timeGap(device).dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            val ink = style.copy(color = SwiftlyTokens.Colors.textPrimary.color)
            Box(contentAlignment = Alignment.CenterStart) {
                BasicText(startReserve, Modifier.alpha(0f), style = ink, maxLines = 1, softWrap = false)
                BasicText(start, style = ink, maxLines = 1, softWrap = false)
            }
            SwiftlyProgress(share, Modifier.weight(1f), mode = SwiftlyProgressMode.Bar)
            if (end != null) Box(contentAlignment = Alignment.CenterEnd) {
                BasicText(endReserve, Modifier.alpha(0f), style = ink, maxLines = 1, softWrap = false)
                BasicText(end, style = ink, maxLines = 1, softWrap = false)
            }
        }
    }
}

// MARK: - Glass capsule

enum class SwiftlyPlayerGlyphForm {
    /** 44 x 40: one symbol of the capsule. */
    Half,
    /** 40 x 40: the X. */
    Circle,
}

/** One symbol of the capsule: a half (44 x 40) or the circle of the X (40 x 40). [optical] scales per glyph (the stroke stays). */
@Composable
fun SwiftlyPlayerGlyphButton(
    symbol: String,
    label: String,
    form: SwiftlyPlayerGlyphForm,
    icon: SwiftlyPlayerIcon,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    optical: Float = 1f,
    open: Boolean = false,
    enabled: Boolean = true,
) {
    val side = SwiftlyTokens.Size.playerGlass
    val glyph = SwiftlyPlayerTheme.capsuleGlyph
    val source = remember { MutableInteractionSource() }
    Box(
        modifier
            .alpha(if (enabled) 1f else disabledOpacity)
            .swiftlyPlayerPress(source, RoundedCornerShape(percent = 50), SwiftlyTokens.State.pressedGlass, open, enabled, onClick)
            .semantics { contentDescription = label }
            .size((if (form == SwiftlyPlayerGlyphForm.Half) SwiftlyPlayerTheme.capsuleHalfWidth else side).dp, side.dp),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textOnGlass.color) {
            Box(Modifier.size(glyph.dp).graphicsLayer { scaleX = optical; scaleY = optical }, contentAlignment = Alignment.Center) { icon(symbol, glyph) }
        }
    }
}

private const val disabledOpacity = 0.35f // PlayerControls.swift:599

/** The X of the player, once: a glass circle with the X glyph (the one X of player and menus, `SwiftlyCloseButton`). */
@Composable
fun SwiftlyPlayerCloseButton(label: String, icon: SwiftlyPlayerIcon, onClick: () -> Unit, modifier: Modifier = Modifier) {
    SwiftlyCloseButton(label, icon, onClick, modifier)
}

/**
 * The capsule with its glyph buttons and the X beside it. The app fills the capsule ([content]), so the buttons it has (episodes,
 * subtitles, settings, hand over) can change without changing the part; [capsuleFrame] reports its frame (in the root) for the
 * menus that hang from it.
 */
@Composable
fun SwiftlyPlayerRail(
    close: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    capsuleFrame: (Rect) -> Unit = {},
    content: @Composable RowScope.() -> Unit,
) {
    Row(
        modifier.height(SwiftlyTokens.Size.playerGlass.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyPlayerTheme.railGap.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier
                .swiftlyGlass(SwiftlyGlass.Level.Knopf, RoundedCornerShape(percent = 50), overPicture = true)
                .onGloballyPositioned { capsuleFrame(it.boundsInRoot()) },
            content = content,
        )
        close()
    }
}

// MARK: - Skip pill

/**
 * The share of a countdown that has run, as a lambda for the draw phase. [fill] is probed (not observed) for the share now and
 * its speed; the frame clock runs only while the countdown does, and the parent's ticks cost nothing here. Paused: holds the exact
 * share. Resumed: continues from it. [stepped] (Reduce Motion): no sweep, the share jumps in quarters twice a second.
 */
@Composable
internal fun rememberSkipShare(fill: (Long) -> Float, stepped: Boolean): () -> Float {
    val current by rememberUpdatedState(fill)
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    val probeAt = System.currentTimeMillis()
    val a = fill(probeAt)
    val speed = max(fill(probeAt + skipProbeMillis) - a, 0f) / (skipProbeMillis / 1000f)
    val running = speed > skipRunningSpeed
    val held = (a * 1000).roundToInt() / 1000f
    LaunchedEffect(running, held, stepped) {
        now = System.currentTimeMillis()
        if (!running) return@LaunchedEffect
        if (stepped) {
            while (true) { delay(skipStepMillis); now = System.currentTimeMillis() }
        } else {
            while (true) androidx.compose.runtime.withFrameMillis { now = System.currentTimeMillis() }
        }
    }
    return {
        val share = current(now).coerceIn(0f, 1f)
        if (stepped) floor(share * 4) / 4 else share
    }
}

private const val skipProbeMillis = 50L // PlayerControls.swift:760 (step = 0.05)
private const val skipRunningSpeed = 0.0001f // PlayerControls.swift:`p.speed > 0.0001`
private const val skipStepMillis = 500L // PlayerControls.swift:735

/** Draws only the left [share] part of what is below (the lit copy of a pill that fills from left to right). */
internal fun Modifier.skipFillClip(share: () -> Float): Modifier = drawWithContent {
    clipRect(right = size.width * share()) { this@drawWithContent.drawContent() }
}

/** The countdown fill: a rectangle of [color] that grows from the left edge to the full width as the clock runs. */
@Composable
internal fun SwiftlySkipPillFill(fill: (Long) -> Float, color: Color, stepped: Boolean, modifier: Modifier = Modifier) {
    val share = rememberSkipShare(fill, stepped)
    Box(modifier.fillMaxSize().drawWithContent { drawRect(color, size = Size(size.width * share(), size.height)) })
}

/**
 * "Skip intro" / "Skip recap": a glass pill in the row's fixed slot. It lights up from left to right as its own time display: a second
 * copy of the content lies on top, white at .92 with dark ink, cut off on the right by what has not run yet. No line under it.
 * Reduce Motion: no sweep, the fill jumps in quarters. Glass only through `swiftlyGlass`.
 *
 * [fill]: how much of the display time has run at an epoch time in ms (0..1); `null` without a clock (the pill is then plain glass).
 * [startsIn]: what TalkBack says while the clock runs; `null` while the pill only waits for a tap (no automatic skip).
 */
@Composable
fun SwiftlyPlayerSkipPill(
    label: String,
    icon: SwiftlyPlayerIcon,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    symbol: String = "forward.end.fill",
    fill: ((Long) -> Float)? = null,
    startsIn: String? = null,
) {
    val reduce = LocalReduceMotion.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val capsule = RoundedCornerShape(percent = 50)
    SwiftlyFixedHeightType {
        Box(
            modifier
                .swiftlyGlass(SwiftlyGlass.Level.Knopf, capsule, pressed = pressed, overPicture = true)
                .semantics { contentDescription = label; stateDescription = if (fill != null) startsIn ?: "" else "" }
                .clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick),
            contentAlignment = Alignment.CenterStart,
        ) {
            SkipPillContent(label, symbol, icon, SwiftlyTokens.Colors.textOnGlass.color)
            if (fill != null) {
                val share = rememberSkipShare(fill, stepped = reduce)
                Box(
                    Modifier
                        .skipFillClip(share)
                        .background(SwiftlyPending.playerSkipLit.color, capsule)
                        .clearAndSetSemantics { },
                ) { SkipPillContent(label, symbol, icon, SwiftlyPending.playerNextPillInk.color) }
            }
        }
    }
}

/** The pill's content once, in the given ink (the glass copy and the lit copy are the same layout). */
@Composable
private fun SkipPillContent(label: String, symbol: String, icon: SwiftlyPlayerIcon, ink: Color) {
    val compact = SwiftlyPlayerPill.compact()
    val glyph = if (compact) SwiftlyPending.playerPillGlyph else SwiftlyTokens.Size.playerGlyph
    val height = if (compact) SwiftlyPending.playerPillHeight else SwiftlyTokens.Size.playerGlass
    Row(
        Modifier
            .padding(start = (if (compact) 12 else 14).dp, end = (if (compact) 16 else 18).dp) // PlayerControls.swift:692
            .height(height.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyPending.playerControlGap.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(LocalContentColor provides ink) {
            Box(Modifier.size(glyph.dp), contentAlignment = Alignment.Center) { icon(symbol, glyph) }
            BasicText(label, style = partFont(SwiftlyTokens.TypeScale.labelChip).copy(color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

// MARK: - Layer pick row

/** What a line of a player layer is. */
sealed interface SwiftlyPlayerPickMode {
    /** A button whose check column carries the check when chosen. */
    class Pick(val selected: Boolean) : SwiftlyPlayerPickMode
    /** Information only: a person in the glyph column. */
    data object Participant : SwiftlyPlayerPickMode
}

/**
 * One line of a player layer (tracks, picture, sleep timer, together): a glyph column, then the name, drawn over the dark picture
 * ground. Chosen is a tone, never a weight, so a long name truncates the same before and after a tap. The app passes its player
 * colours ([title] for the chosen, [quiet] for the rest), the glyph's point size for the device and the text edge [inset].
 */
@Composable
fun SwiftlyPlayerPickRow(
    mode: SwiftlyPlayerPickMode,
    text: String,
    title: Color,
    quiet: Color,
    glyphSize: Float,
    inset: Float,
    icon: SwiftlyPlayerIcon,
    modifier: Modifier = Modifier,
    onClick: () -> Unit = {},
) {
    when (mode) {
        is SwiftlyPlayerPickMode.Pick -> {
            val color by animateColorAsState(if (mode.selected) title else quiet, motion(SwiftlyMotion.Role.Toggle), label = "pickInk")
            PickLine(
                "checkmark", glyphShown = mode.selected, glyphColor = null, color = color, text, glyphSize, inset, icon,
                modifier
                    .clip(smoothRoundedShape(SwiftlyTokens.Radius.field.dp))
                    .swiftlyWashPress(onClick)
                    .semantics { selected = mode.selected },
            )
        }
        SwiftlyPlayerPickMode.Participant ->
            PickLine("person.fill", glyphShown = true, glyphColor = title, color = quiet, text, glyphSize, inset, icon, modifier.semantics(mergeDescendants = true) { })
    }
}

@Composable
private fun PickLine(
    glyph: String, glyphShown: Boolean, glyphColor: Color?, color: Color, text: String, glyphSize: Float, inset: Float,
    icon: SwiftlyPlayerIcon, modifier: Modifier,
) {
    Row(
        modifier.fillMaxWidth().padding(horizontal = inset.dp, vertical = SwiftlyTokens.Spacing.sm.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier.size(SwiftlyPlayerTheme.pickGlyphColumn.dp, glyphSize.dp).alpha(if (glyphShown) 1f else 0f)
                .then(if (glyphColor == null) Modifier.clearAndSetSemantics { } else Modifier),
            contentAlignment = Alignment.Center,
        ) {
            CompositionLocalProvider(LocalContentColor provides (glyphColor ?: color)) { icon(glyph, glyphSize) }
        }
        // Names come from the file or the server: verbatim, never looked up.
        BasicText(text, style = swiftlyText(SwiftlyTokens.TypeScale.labelRowTitle, fixed = true).copy(color = color, letterSpacing = TextUnit.Unspecified), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
