// Twin of Parts/Tile.swift: the one tile (poster, landscape, square, person, channel) in every size and state, plus its caption,
// badge and loading surface. Model-free: the picture is a composable slot, strings and the look's colours go in.
//
// Differs from iOS: SwiftUI's `ButtonStyle` press environment becomes the tile's own interaction source (down instant, release
// `Role.Press`); the long-press menu is a parameter ([menu], our own popup from Menu.kt / MenuHost.kt) and not a modifier around
// the tile, because the tile owns its tap and Compose cannot split one touch between two clickables. `onClick == null` keeps the
// tile a plain label (a link around it is the caller's). The zoom source is `Modifier.swiftlyZoomSource` on the picture alone
// (give [zoomRow] to turn it on). Apple TV's `focused` state is the remote's focus (Android TV), `mac` is `Desktop`.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.motion

// MARK: Vocabulary

/** What the tile shows. The platform differences are not modes: they are [SwiftlyTileSize]. */
enum class SwiftlyTileMode {
    /** 2:3 cover (film, series, collection). */
    Poster,
    /** 16:9 still with the progress line ("continue watching", episodes). */
    Landscape,
    /** 1:1 cover (music). */
    Square,
    /** Round portrait, centred name and role (cast, watchers). */
    Person,
    /** Channel logo on a quiet surface (live TV). */
    Channel,
}

/** The device class the tile is drawn for. One component, four sizes. */
enum class SwiftlyTileSize {
    Phone, Pad, Desktop, Tv;

    companion object {
        fun of(device: SwiftlyDevice): SwiftlyTileSize = when (device) {
            SwiftlyDevice.Phone -> Phone
            SwiftlyDevice.Pad -> Pad
            SwiftlyDevice.Desktop -> Desktop
            SwiftlyDevice.Tv -> Tv
        }

        val current: SwiftlyTileSize @Composable get() = of(SwiftlyDevice.current)
    }
}

/**
 * The visual state. `Normal` lets the tile follow what it can sense itself (hover with a pointer, focus on TV, the press);
 * every other case forces that state (state matrix, previews, tests).
 */
enum class SwiftlyTileState { Normal, Pressed, Focused, Hover, Watched, Loading }

/** The small mark at the top right. */
sealed interface SwiftlyTileBadge {
    /** The check of a watched title. */
    data object Watched : SwiftlyTileBadge
    /** A short word ("3 open", "2 seasons"). */
    class Text(val text: String) : SwiftlyTileBadge {
        override fun equals(other: Any?): Boolean = other is Text && other.text == text
        override fun hashCode(): Int = text.hashCode()
    }
}

/** The colours that follow the user's look; the app passes them in (the defaults are the design tokens). */
data class SwiftlyTileLook(
    val title: Color = SwiftlyTokens.Colors.textPrimary.color,
    /** The title of a tile that is not the focused one (TV) or that is watched. */
    val titleQuiet: Color = SwiftlyTokens.Colors.textSecondary.color,
    val subtitle: Color = SwiftlyTokens.Colors.textTertiary.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val surface: Color = SwiftlyTokens.Colors.surfaceControl.color,
    /** The app's typeface; `null` keeps the one in force. */
    val typeface: SwiftlyTypeface? = null,
)

/** Pure sizing and state rules, apart from the composable so a test can read them. */
object SwiftlyTileMetrics {
    /** Height over width of the picture. */
    fun ratio(mode: SwiftlyTileMode): Float = when (mode) {
        SwiftlyTileMode.Poster -> 1.5f
        SwiftlyTileMode.Landscape -> SwiftlyTokens.Size.landscapeHeight / SwiftlyTokens.Size.landscapeWidth
        SwiftlyTileMode.Square, SwiftlyTileMode.Person -> 1f
        SwiftlyTileMode.Channel -> 5f / 8f
    }

    /**
     * Width of the picture when the caller gives none. Phone is the token; pad scales the phone value by the width the wide
     * layouts always used (132 over 116); desktop is the desktop poster; TV the ten-foot size.
     */
    fun width(mode: SwiftlyTileMode, size: SwiftlyTileSize): Float {
        val poster = SwiftlyTokens.Size.posterWidth
        return when {
            mode == SwiftlyTileMode.Landscape && size == SwiftlyTileSize.Phone -> SwiftlyTokens.Size.landscapeWidth
            mode == SwiftlyTileMode.Landscape && size == SwiftlyTileSize.Pad -> SwiftlyTokens.Size.landscapeWidth * SwiftlyTileTheme.padFactor
            mode == SwiftlyTileMode.Landscape && size == SwiftlyTileSize.Desktop -> SwiftlyTokens.Size.landscapeWidth
            mode == SwiftlyTileMode.Landscape -> SwiftlyTileTheme.tvLandscapeWidth
            mode == SwiftlyTileMode.Person && size == SwiftlyTileSize.Tv -> SwiftlyTileTheme.tvPersonWidth
            mode == SwiftlyTileMode.Person -> SwiftlyTileTheme.personWidth * (if (size == SwiftlyTileSize.Pad) SwiftlyTileTheme.padFactor else 1f)
            size == SwiftlyTileSize.Phone -> poster
            mode == SwiftlyTileMode.Poster && size == SwiftlyTileSize.Pad -> SwiftlyTileTheme.padPosterWidth
            size == SwiftlyTileSize.Pad -> poster * SwiftlyTileTheme.padFactor
            size == SwiftlyTileSize.Desktop -> SwiftlyTileTheme.desktopPosterWidth
            else -> SwiftlyTileTheme.tvPosterWidth
        }
    }

    /** The picture's width and height: [width] (or the default) and the mode's ratio. */
    fun picture(mode: SwiftlyTileMode, size: SwiftlyTileSize, width: Float? = null): Pair<Float, Float> {
        val w = width ?: width(mode, size)
        return w to w * ratio(mode)
    }

    /** Corner radius of the picture. Round for a person; TV scales the phone radius (16 -> 24). */
    fun radius(mode: SwiftlyTileMode, size: SwiftlyTileSize): Float {
        val base = when (mode) {
            SwiftlyTileMode.Poster -> SwiftlyTokens.Radius.tile
            SwiftlyTileMode.Landscape -> SwiftlyCorner.tileWide
            SwiftlyTileMode.Square -> SwiftlyCorner.tileSmall
            SwiftlyTileMode.Channel -> SwiftlyTokens.Radius.thumb
            SwiftlyTileMode.Person -> return SwiftlyTokens.Radius.pill
        }
        return base * (if (size == SwiftlyTileSize.Tv) SwiftlyTileTheme.tvRadiusFactor else 1f)
    }

    fun progressHeight(size: SwiftlyTileSize): Float = SwiftlyTokens.Size.progressHeight * (if (size == SwiftlyTileSize.Tv) 2 else 1)

    /** Scale of the picture in a state; 1 where the state does not scale it. */
    fun pictureScale(state: SwiftlyTileState, size: SwiftlyTileSize): Float = when (state) {
        SwiftlyTileState.Hover -> if (size == SwiftlyTileSize.Desktop || size == SwiftlyTileSize.Pad) SwiftlyTileTheme.hoverScale else 1f
        SwiftlyTileState.Focused -> if (size == SwiftlyTileSize.Tv) SwiftlyTileTheme.focusScale else 1f
        else -> 1f
    }

    /** Scale of the whole tile while pressed (none under Reduce Motion). */
    fun tileScale(state: SwiftlyTileState, reduceMotion: Boolean = false): Float =
        if (state == SwiftlyTileState.Pressed && !reduceMotion) SwiftlyTokens.State.pressedScale else 1f

    /** Multiplier of the caption type: TV reads from three metres. */
    fun typeFactor(size: SwiftlyTileSize): Float = if (size == SwiftlyTileSize.Tv) 2f else 1f

    /** Whether a state draws the keyboard ring (TV shows focus by scale and caption instead). */
    fun showsRing(state: SwiftlyTileState, size: SwiftlyTileSize): Boolean = state == SwiftlyTileState.Focused && size != SwiftlyTileSize.Tv

    /** The state the tile draws: a forced one, else what it senses (Tile.swift `resolved`). */
    fun resolved(forced: SwiftlyTileState, size: SwiftlyTileSize, pressed: Boolean, focused: Boolean, hovering: Boolean): SwiftlyTileState {
        // Watched and loading are marks of the content: the tile still answers hover, focus and press.
        if (forced != SwiftlyTileState.Normal && forced != SwiftlyTileState.Watched && forced != SwiftlyTileState.Loading) return forced
        if (pressed) return SwiftlyTileState.Pressed
        if (size == SwiftlyTileSize.Tv && focused) return SwiftlyTileState.Focused
        // A tablet answers a trackpad or mouse pointer like the desktop (a finger never hovers).
        if ((size == SwiftlyTileSize.Desktop || size == SwiftlyTileSize.Pad) && hovering) return SwiftlyTileState.Hover
        return SwiftlyTileState.Normal
    }
}

/** Values the tile parts share that no design token names yet. */
object SwiftlyTileTheme {
    /** Gap between a tile's title and its quiet line. */
    const val captionGap = 2f
    /** Gap between the picture and the caption. */
    val pictureGap = SwiftlyTokens.Spacing.sm
    /** Pad rails: 132 pt posters over the phone's 116. */
    const val padFactor = 132f / 116f
    /** A poster in a rail on the tablet: as wide as in the library's grid. */
    const val padPosterWidth = 172f
    /** TV: ten-foot sizes (poster 208, landscape 448, person column 168) and 1.5 times the phone radius (16 -> 24). */
    const val tvPosterWidth = 208f
    const val tvLandscapeWidth = 448f
    const val tvPersonWidth = 208f
    const val tvRadiusFactor = 1.5f
    /** Desktop poster width (desktop size.poster-width). */
    const val desktopPosterWidth = 150f
    /** A person tile's column. */
    const val personWidth = 88f
    /** Picture scale under the pointer (desktop, tablet pointer) and under the focus (TV). */
    const val hoverScale = 1.04f
    const val focusScale = 1.06f
    /** The focused tile's caption steps down so it clears the magnified picture. */
    const val focusCaptionDrop = 14f
    /** Height of the shade that lifts the progress line off a bright still. */
    const val progressShade = 44f
    const val badgeHeight = 22f
    const val badgeInset = 6f
    /**
     * A long word in the mark ("fehlgeschlagen", "заблокировано") gets smaller down to this before it is cut (`badgeWordMinScale`): on the
     * narrowest tile the longest word needs 0.8.
     */
    const val badgeWordMinScale = 0.75f
    /** Opacity of a faded tile (a title the own server does not have). */
    const val fadedOpacity = 0.45f
    /** Delay of the pointer resting on a tile before the app is told (sweeping across a row must not ask). */
    const val hoverRestMillis = 150L
    // Tile.swift:397, 507, 541, 543: spacing of the TV picture gap, badge padding and the loading bars (points).
    internal const val tvGapFactor = 2.25f
    internal const val badgePadH = 6f
    internal const val badgeGap = 4f
    internal const val captionBarHeight = 12f
    internal const val captionBarCorner = 6f
    internal const val captionSubWidth = 40f
    internal const val captionSubHeight = 10f
    internal const val captionSubCorner = 5f
    // Tile.swift:345: the shade's strongest alpha.
    internal const val progressShadeAlpha = 0.38f
    // Tile.swift:642: the TV focus shadow.
    internal const val tvShadowAlpha = 0.12f
    internal const val tvShadowBlur = 6f
    internal const val tvShadowDrop = 2f
}

/** Whether tiles draw their progress line (Profile > Appearance). The app sets it once at the root. */
val LocalSwiftlyTileShowsProgress = compositionLocalOf { true }

/** A small mark in front of a tile's quiet line (Music: "on this device"); null, the default, changes nothing. */
val LocalSwiftlyTileLineMark = compositionLocalOf<(@Composable () -> Unit)?> { null }

// MARK: Tile

/**
 * The one tile: picture, progress, mark and caption in every mode, size and state. Model-free: the picture comes in as a slot
 * (the app's image loader), strings and the look's colours go in.
 *
 * - [width]: the picture's width; `null` is the mode's width for the size. The height follows the mode's ratio.
 * - [fadesIn]: picture and caption fade in together on first appearance.
 * - [fills]: the tile takes its column's width (a grid) and keeps the ratio; [width] then only sizes the decode.
 * - [progress]: 0..1, drawn inside the picture's rounded edge.
 * - [corner]: a custom mark at the top right (the Seerr status capsule) instead of a [badge].
 * - [accessibilityLabel] / [accessibilityValue]: what TalkBack says; the title and subtitle if `null`.
 * - [onHoverRest]: the pointer rested 150 ms on the tile (desktop).
 * - [menu]: the long-press menu ([SwiftlyPressMenu]); `null` has none.
 * - [zoomRow]: set, the picture is the source of the zoom into the page (`swiftlyZoomSource(zoomId, zoomRow)`).
 */
@Composable
fun SwiftlyTile(
    mode: SwiftlyTileMode,
    size: SwiftlyTileSize,
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    progress: Float? = null,
    badge: SwiftlyTileBadge? = null,
    state: SwiftlyTileState = SwiftlyTileState.Normal,
    width: Float? = null,
    fills: Boolean = false,
    look: SwiftlyTileLook = SwiftlyTileLook(),
    subtitleLines: Int = 1,
    fixedLines: Boolean = true,
    faded: Boolean = false,
    showsCaption: Boolean = true,
    fadesIn: Boolean = false,
    corner: (@Composable () -> Unit)? = null,
    accessibilityLabel: String? = null,
    accessibilityValue: String? = null,
    onClick: (() -> Unit)? = null,
    onHoverRest: (() -> Unit)? = null,
    menu: SwiftlyPressMenu? = null,
    zoomRow: String? = null,
    zoomId: String = title,
    interactionSource: MutableInteractionSource = remember { MutableInteractionSource() },
    picture: @Composable () -> Unit,
) {
    val reduce = LocalReduceMotion.current
    val showsProgress = LocalSwiftlyTileShowsProgress.current
    val pressed by interactionSource.collectIsPressedAsState()
    val focused by interactionSource.collectIsFocusedAsState()
    val hovering by interactionSource.collectIsHoveredAsState()
    val current = SwiftlyTileMetrics.resolved(state, size, pressed, focused, hovering)
    val isWatched = state == SwiftlyTileState.Watched || badge == SwiftlyTileBadge.Watched
    val isLoading = state == SwiftlyTileState.Loading
    val (pictureW, _) = SwiftlyTileMetrics.picture(mode, size, width)
    val ratio = SwiftlyTileMetrics.ratio(mode)
    val shape: Shape = if (mode == SwiftlyTileMode.Person) CircleShape else smoothRoundedShape(SwiftlyTileMetrics.radius(mode, size).dp)
    val focusedOnTv = size == SwiftlyTileSize.Tv && current == SwiftlyTileState.Focused
    val factor = SwiftlyTileMetrics.typeFactor(size)
    val centered = mode == SwiftlyTileMode.Person

    // Picture and caption arrive together (`fadesIn`): the image alone fading in left the labels standing first.
    var present by remember { mutableStateOf(!fadesIn) }
    LaunchedEffect(Unit) { present = true }
    val presence by animateFloatAsState(if (present) 1f else 0f, motion(SwiftlyMotion.Role.Standard), label = "tilePresence")

    // The pointer's rest: sweeping across a row must not ask.
    if (onHoverRest != null) {
        LaunchedEffect(hovering) {
            if (!hovering) return@LaunchedEffect
            kotlinx.coroutines.delay(SwiftlyTileTheme.hoverRestMillis)
            onHoverRest()
        }
    }

    val tileScale = partPressScale(current == SwiftlyTileState.Pressed, SwiftlyTokens.State.pressedScale)
    val pictureScale by animateFloatAsState(SwiftlyTileMetrics.pictureScale(current, size), motion(SwiftlyMotion.Role.Standard), label = "tilePictureScale")
    val captionDrop by animateFloatAsState(if (focusedOnTv) SwiftlyTileTheme.focusCaptionDrop else 0f, motion(SwiftlyMotion.Role.Standard), label = "tileCaptionDrop")
    val spoken = accessibilityLabel ?: listOfNotNull(title, subtitle).filter { it.isNotEmpty() }.joinToString(", ")

    val titleColor = when {
        size == SwiftlyTileSize.Tv -> if (focusedOnTv) look.title else look.titleQuiet
        isWatched || faded -> look.titleQuiet
        else -> look.title
    }

    val interactive = onClick != null || menu != null
    val triggered = if (menu != null) {
        Modifier.swiftlyPressMenu(menu, onClick = onClick, interactionSource = interactionSource)
    } else if (onClick != null) {
        Modifier.swiftlyTap(interactionSource, onClick)
    } else Modifier

    SwiftlyFixedHeightType {
        val typeface = look.typeface
        val body: @Composable () -> Unit = {
            Column(
                modifier
                    .then(if (fills) Modifier.fillMaxWidth() else Modifier.width(pictureW.dp))
                    .alpha(presence)
                    .graphicsLayer { scaleX = tileScale; scaleY = tileScale }
                    .hoverable(interactionSource)
                    .then(if (interactive) Modifier else Modifier.focusable(interactionSource = interactionSource))
                    .then(triggered)
                    .semantics(mergeDescendants = true) {
                        if (isLoading) { contentDescription = "" } else contentDescription = spoken
                        if (!accessibilityValue.isNullOrEmpty()) stateDescription = accessibilityValue
                        if (interactive) role = Role.Button
                    }
                    .then(if (isLoading) Modifier.clearAndSetSemantics { } else Modifier),
                verticalArrangement = Arrangement.spacedBy((SwiftlyTileTheme.pictureGap * (if (size == SwiftlyTileSize.Tv) SwiftlyTileTheme.tvGapFactor else 1f)).dp),
                horizontalAlignment = if (centered) Alignment.CenterHorizontally else Alignment.Start,
            ) {
                // Inside a zoom source the picture alone is what flies into the page and back; the caption stays where it is.
                TilePicture(
                    mode, size, current, shape, ratio, pictureW, fills, look, isLoading, faded, progress.takeIf { showsProgress },
                    pictureScale, focusedOnTv, corner, badge, state, factor,
                    zoomRow?.let { Modifier.swiftlyZoomSource(zoomId, it) } ?: Modifier,
                    zoomRow?.let { Modifier.swiftlyZoomPicture(zoomId, it) } ?: Modifier, picture,
                )
                if (showsCaption) {
                    if (isLoading) {
                        SwiftlyTileCaptionPlaceholder(factor)
                    } else {
                        SwiftlyTileCaption(
                            title, subtitle, titleColor, look.subtitle,
                            Modifier.graphicsLayer { translationY = captionDrop.dp.toPx() },
                            subtitleLines = if (centered) 1 else subtitleLines, fixedLines = fixedLines && !centered,
                            monospacedSubtitle = !centered, factor = factor, centered = centered, titleLines = if (centered) 2 else 1,
                        )
                    }
                }
            }
        }
        if (typeface != null) CompositionLocalProvider(LocalSwiftlyTypeface provides typeface, content = body) else body()
    }
}

/** A tap with the tile's own press (the scale is the tile's, so no scale here): down instant, the click on release. */
@Composable
private fun Modifier.swiftlyTap(interactionSource: MutableInteractionSource, onClick: () -> Unit): Modifier =
    this.then(Modifier.swiftlyPressable(interactionSource, pressedScale = 1f, onClick = onClick))

@Composable
private fun TilePicture(
    mode: SwiftlyTileMode, size: SwiftlyTileSize, current: SwiftlyTileState, shape: Shape, ratio: Float, pictureW: Float, fills: Boolean,
    look: SwiftlyTileLook, isLoading: Boolean, faded: Boolean, progress: Float?, pictureScale: Float, focusedOnTv: Boolean,
    corner: (@Composable () -> Unit)?, badge: SwiftlyTileBadge?, state: SwiftlyTileState, factor: Float, zoom: Modifier,
    zoomPicture: Modifier, picture: @Composable () -> Unit,
) {
    val frame = if (fills) Modifier.fillMaxWidth().aspectRatio(1f / ratio) else Modifier.size(pictureW.dp, (pictureW * ratio).dp)
    val ringInset = SwiftlyTokens.State.focusRing
    Box(
        Modifier
            .graphicsLayer { scaleX = pictureScale; scaleY = pictureScale }
            .then(if (size == SwiftlyTileSize.Tv) Modifier.drawBehind { drawTvFocusShadow(focusedOnTv, shape) } else Modifier)
            .then(zoom)
            .then(frame),
    ) {
        Box(Modifier.fillMaxSize().clip(shape).background(look.surface)) {
            if (isLoading) {
                SwiftlyTileBreathe()
            } else {
                // No dim for a watched tile (covers keep their full colour, the check says it).
                // Tile.swift draws a faded tile's picture in full colour (only its caption turns quiet).
                Box(Modifier.fillMaxSize().clip(androidx.compose.ui.graphics.RectangleShape).then(zoomPicture)) { picture() }
                if (progress != null && progress > 0f) TileProgressLine(progress, size, look.accent, Modifier.align(Alignment.BottomStart))
                Box(Modifier.align(Alignment.TopEnd)) {
                    when {
                        corner != null -> Box(Modifier.padding(SwiftlyTileTheme.badgeInset.dp)) { corner() }
                        badge != null -> SwiftlyTileBadgeView(badge, factor, Modifier.padding(SwiftlyTileTheme.badgeInset.dp))
                        state == SwiftlyTileState.Watched -> SwiftlyTileBadgeView(SwiftlyTileBadge.Watched, factor, Modifier.padding(SwiftlyTileTheme.badgeInset.dp))
                    }
                }
            }
        }
        if (SwiftlyTileMetrics.showsRing(current, size)) {
            // The ring lies outside the picture's edge (the SwiftUI `inset(by: -ring)` stroke).
            Box(
                Modifier.fillMaxSize().graphicsLayer { clip = false }
                    .drawWithContent {
                        val w = ringInset.dp.toPx()
                        drawContent()
                        val outline = shape.createOutline(Size(this.size.width + 2 * w, this.size.height + 2 * w), layoutDirection, this)
                        translate(-w, -w) {
                            drawOutline(outline, look.accent, style = Stroke(w))
                        }
                    },
            )
        }
    }
}

/** The focus shadow is only drawn on TV tiles (`applies` is fixed per tile); the SwiftUI `.shadow(.black 0.12, 6, y 2)`. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.drawTvFocusShadow(focused: Boolean, shape: Shape) {
    if (!focused) return
    val outline = shape.createOutline(size, layoutDirection, this)
    translate(0f, SwiftlyTileTheme.tvShadowDrop.dp.toPx()) {
        drawOutline(outline, SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTileTheme.tvShadowAlpha))
    }
}

/**
 * The line sits inside the rounded mask (an overlay outside it would stick out square past the corners), lifted off bright
 * pictures by a short dark shade.
 */
@Composable
private fun TileProgressLine(share: Float, size: SwiftlyTileSize, accent: Color, modifier: Modifier = Modifier) {
    val height = SwiftlyTileMetrics.progressHeight(size)
    val shade = SwiftlyTileTheme.progressShade * SwiftlyTileMetrics.typeFactor(size)
    val track = SwiftlyTokens.Colors.progressTrack.color
    Box(modifier.fillMaxWidth().height(shade.dp).clearAndSetSemantics { }) {
        Box(
            Modifier.fillMaxSize().background(
                Brush.verticalGradient(listOf(Color.Transparent, SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTileTheme.progressShadeAlpha))),
            ),
        )
        Canvas(Modifier.fillMaxWidth().height(height.dp).align(Alignment.BottomStart)) {
            drawRect(track)
            // Scaled from its leading edge, like the SwiftUI `scaleEffect(x:, anchor: .leading)`.
            drawRect(accent, size = Size(this.size.width * share.coerceIn(0f, 1f), this.size.height))
        }
    }
}

// MARK: Pieces

/**
 * The check or the short word at a tile's top right: white on the dark plate, not the accent (the accent carries progress and
 * selection; a mark is information).
 */
@Composable
fun SwiftlyTileBadgeView(badge: SwiftlyTileBadge, factor: Float, modifier: Modifier = Modifier) {
    val token = SwiftlyTokens.TypeScale.captionStrong
    val ink = SwiftlyTokens.Colors.textPrimary.color
    SwiftlyTileBadgePlate(factor, modifier) {
        when (badge) {
            SwiftlyTileBadge.Watched -> TileCheckmark((token.size * factor).dp.value, ink)
            is SwiftlyTileBadge.Text -> SwiftlyTileBadgeWord(badge.text, factor)
        }
    }
}

/**
 * The plate of a tile's top-right mark (the watched check, a word, the Seerr state): white on the dark plate, the badge height
 * high, the small radius (`SwiftlyTileBadgePlate`). One look for every mark, so a new kind of mark never draws its own plate.
 */
@Composable
fun SwiftlyTileBadgePlate(factor: Float, modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    Row(
        modifier.clearAndSetSemantics { }
            .height((SwiftlyTileTheme.badgeHeight * factor).dp).widthIn(min = (SwiftlyTileTheme.badgeHeight * factor).dp)
            .background(SwiftlyTokens.Colors.badgeTileSurface.color, smoothRoundedShape((SwiftlyTokens.Radius.small * factor).dp))
            .padding(horizontal = (SwiftlyTileTheme.badgePadH * factor).dp),
        horizontalArrangement = Arrangement.spacedBy((SwiftlyTileTheme.badgeGap * factor).dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

/** The word on a [SwiftlyTileBadgePlate]: one line that gets smaller (down to `badgeWordMinScale`) before it is cut. */
@Composable
fun SwiftlyTileBadgeWord(text: String, factor: Float, onLayout: (TextLayoutResult) -> Unit = {}) {
    val style = partText(SwiftlyTileCaptionRules.scaled(SwiftlyTokens.TypeScale.captionStrong, factor))
    val size = style.fontSize
    BasicText(
        text, style = style.copy(color = SwiftlyTokens.Colors.textPrimary.color), onTextLayout = onLayout,
        maxLines = 1, overflow = TextOverflow.Ellipsis,
        autoSize = TextAutoSize.StepBased(minFontSize = size * SwiftlyTileTheme.badgeWordMinScale, maxFontSize = size, stepSize = size * 0.02f),
    )
}

/** The bold check, drawn (the package draws no symbol set; this one mark is part of the tile). */
@Composable
fun TileCheckmark(side: Float, color: Color) {
    // Tile.swift:510: SF "checkmark" at the badge's type size, bold.
    Canvas(Modifier.size((side * 0.8f).dp)) {
        val w = size.width
        val h = size.height
        val path = Path().apply {
            moveTo(w * 0.1f, h * 0.55f); lineTo(w * 0.4f, h * 0.85f); lineTo(w * 0.92f, h * 0.15f)
        }
        drawPath(path, color, style = Stroke(w * 0.17f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

/** The loading surface: a slow breathing fill the size of the picture, never a spinner. */
@Composable
fun SwiftlyTileBreathe(modifier: Modifier = Modifier) {
    SwiftlyLoopFrame(active = true) { loops, time ->
        val fade = if (loops) SwiftlyLoop.wave(time, SwiftlyTokens.Motion.skeleton.response * 2.0) else 1.0
        Box(
            modifier.fillMaxSize().alpha((0.5 + 0.5 * fade).toFloat()).background(SwiftlyTokens.Colors.surfaceControl.color)
                .clearAndSetSemantics { },
        )
    }
}

/** The room one line of [style] takes at the current text size: a box of the bare token height cut descenders with larger text. */
@Composable
private fun lineRoom(style: TextStyle): Dp = with(LocalDensity.current) { style.lineHeight.toDp() }

/** Two bars where the caption's two lines will stand: same line heights, so nothing moves when the text arrives. */
@Composable
fun SwiftlyTileCaptionPlaceholder(factor: Float, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy((SwiftlyTileTheme.captionGap * factor).dp)) {
        Box(Modifier.fillMaxWidth().height(lineRoom(partText(SwiftlyTileCaptionRules.scaled(SwiftlyTileCaptionRules.titleToken, factor)))), contentAlignment = Alignment.CenterStart) {
            Box(Modifier.fillMaxWidth().height((SwiftlyTileTheme.captionBarHeight * factor).dp).clip(smoothRoundedShape((SwiftlyTileTheme.captionBarCorner * factor).dp))) { SwiftlyTileBreathe() }
        }
        Box(Modifier.height(lineRoom(partText(SwiftlyTileCaptionRules.scaled(SwiftlyTileCaptionRules.subtitleToken, factor)))), contentAlignment = Alignment.CenterStart) {
            Box(
                Modifier.width((SwiftlyTileTheme.captionSubWidth * factor).dp).height((SwiftlyTileTheme.captionSubHeight * factor).dp)
                    .clip(smoothRoundedShape((SwiftlyTileTheme.captionSubCorner * factor).dp)),
            ) { SwiftlyTileBreathe() }
        }
    }
}

// MARK: Caption

/** Pure rules of the caption, apart from the composable so a test can read them. */
object SwiftlyTileCaptionRules {
    val titleToken: TypeToken get() = SwiftlyTokens.TypeScale.labelTile
    val subtitleToken: TypeToken get() = SwiftlyTokens.TypeScale.captionSmall
    fun scaled(token: TypeToken, factor: Float): TypeToken =
        if (factor == 1f) token else TypeToken(token.size * factor, token.weight, token.tracking * factor, token.lineHeight * factor)
}

/**
 * Caption under a tile: the title (label.tile) and one quiet line below it (caption.small). Model-free: strings and the two
 * colours go in. The width is the tile's; the part only sets type, gap and line limits.
 *
 * - [fixedLines]: every line gets its style's line height, grown with the system text size, so tiles of a row end at the same height.
 * - [factor]: type multiplier (TV 2).
 */
@Composable
fun SwiftlyTileCaption(
    title: String,
    subtitle: String?,
    titleColor: Color,
    subtitleColor: Color,
    modifier: Modifier = Modifier,
    subtitleLines: Int = 1,
    fixedLines: Boolean = false,
    monospacedSubtitle: Boolean = false,
    factor: Float = 1f,
    centered: Boolean = false,
    titleLines: Int = 1,
) {
    SwiftlyFixedHeightType {
        val titleToken = SwiftlyTileCaptionRules.scaled(SwiftlyTileCaptionRules.titleToken, factor)
        val subToken = SwiftlyTileCaptionRules.scaled(SwiftlyTileCaptionRules.subtitleToken, factor)
        val align = if (centered) TextAlign.Center else TextAlign.Start
        val box = if (centered) Alignment.Center else Alignment.CenterStart
        val titleStyle: TextStyle = partText(titleToken).copy(color = titleColor, textAlign = align)
        // Tabular digits: sizes and runtimes stand one under another and must not wander.
        val subStyle: TextStyle = partText(subToken).copy(color = subtitleColor, textAlign = align, fontFeatureSettings = if (monospacedSubtitle) "tnum" else null)
        Column(
            modifier,
            verticalArrangement = Arrangement.spacedBy((SwiftlyTileTheme.captionGap * factor).dp),
            horizontalAlignment = if (centered) Alignment.CenterHorizontally else Alignment.Start,
        ) {
            // One line unless the caller allows more: two would end the tiles of a row at different heights.
            val titleH = if (fixedLines) lineRoom(titleStyle) else null
            Box(Modifier.fillMaxWidth().then(if (titleH != null) Modifier.height(titleH) else Modifier), contentAlignment = box) {
                BasicText(title, style = titleStyle, maxLines = titleLines, overflow = TextOverflow.Ellipsis)
            }
            val lineMark = LocalSwiftlyTileLineMark.current
            if (lineMark != null) {
                val subH = if (fixedLines) lineRoom(subStyle) else null
                Row(
                    Modifier.fillMaxWidth().then(if (subH != null) Modifier.height(subH) else Modifier),
                    Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp, if (centered) Alignment.CenterHorizontally else Alignment.Start), Alignment.CenterVertically,
                ) {
                    lineMark()
                    if (subtitle != null) BasicText(subtitle, style = subStyle, maxLines = subtitleLines, overflow = TextOverflow.Ellipsis)
                }
            } else if (subtitle != null) {
                val subH = if (fixedLines) lineRoom(subStyle) else null
                Box(Modifier.fillMaxWidth().then(if (subH != null) Modifier.height(subH) else Modifier), contentAlignment = box) {
                    BasicText(subtitle, style = subStyle, maxLines = subtitleLines, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
