// Twin of Parts/MiniPlayer.swift: one mini player family. The glass capsule above the tab bar (phone, pad) and the player bar at the bottom of
// the desktop window are modes of the same part, for the video Player and for Music. "We change the mini player" means one edit here: the
// glass, the cover, the two lines, the buttons, the press, the loading state. A page or an app never draws its own. The app keeps the logic
// (what plays, what a tap does, the pull-up sheet); the part draws.
//
// iOS -> Android:
// - `.ultraThinMaterial` becomes the haze blur of `Blur.miniPlayer` (the one blur of the glass); there is no Reduce Transparency switch, so the
//   opaque branch does not exist (without a blur source the tint turns nearly opaque, like the glass).
// - `Image` glyphs and the cover are composable slots; the default glyph set (`SwiftlyMiniGlyph`, the iOS asset map) does not exist: the
//   platform passes its icon set in `SwiftlyMiniLook.icon`. The cover slot draws into the box the part gives it and fills it itself.
// - `SwiftlyMiniLook`, the open identifier and the face-only switch are composition locals instead of environment values.
// - The press feedback follows the touch from the first finger down (`Initial` pass, never taking the touch from the buttons inside).
// - The bar's live time (`TimelineView`) is a 100 ms tick while `ticking`; the bar draws for the desktop only, as on iOS (the TV has its
//   own "now playing" chip).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.blur.HazeBlurStyle
import dev.chrisbanes.haze.blur.hazeBlur
import kotlinx.coroutines.delay

/** Which app the part speaks for. The video Player has one button (play and pause) and a wide cover; Music has the cover as a square and a next button. */
enum class SwiftlyMiniApp { Player, Music }

/** What the playback is doing. */
enum class SwiftlyMiniState {
    Playing,
    /** Stopped by the user: the button offers to play. */
    Paused,
    /** Starting or buffering: the cover breathes, the button is a ring and takes no taps. */
    Loading,
}

/**
 * The words (TalkBack) and glyphs of the part. A glyph is asked by its SF name (`pause.fill`, `play.fill`, `forward.fill`,
 * `backward.fill`) and drawn by the platform's icon set; the default draws nothing.
 */
data class SwiftlyMiniLook(
    val pause: String = "Pause",
    val play: String = "Abspielen",
    val next: String = "Nächster Titel",
    val previous: String = "Vorheriger Titel",
    val loading: String = "Lädt",
    val open: String = "Wiedergabe öffnen",
    /** The play/pause button keeps ONE label; the state goes into its value (TalkBack says the change, not a new name). */
    val toggle: String = "Wiedergabe",
    val statePlaying: String = "Läuft",
    val statePaused: String = "Pause",
    val icon: (String) -> SwiftlyGlyphSlot = { { } },
)

val LocalSwiftlyMiniLook = compositionLocalOf { SwiftlyMiniLook() }
/** Test handle of the capsule's open button (cover and lines); empty = none. */
val LocalSwiftlyMiniOpenIdentifier = compositionLocalOf { "" }
/**
 * Only the face (lines and glyphs at their places): no glass, an empty cover slot. For an app whose flight draws the glass and the cover
 * itself and needs the part's exact lines on top (Music's sheet card).
 */
val LocalSwiftlyMiniFaceOnly = compositionLocalOf { false }

/** Values the mini player needs that no design token names as a type step. */
object SwiftlyMiniTheme {
    /** Side margin of the capsule: the page's own (`space.page`), so it is exactly as wide as the content, the tabs and the floating search field. */
    val side: Float = SwiftlyTokens.Spacing.page
    /** Pad: the capsule is this wide at most, centred; the phone's capsule takes the width its caller gives. */
    const val padWidth = 420f // MiniPlayer.swift:96
    val aboveBar: Float = SwiftlyTokens.Spacing.floatGap
    /** Space between the capsule's edge and the cover (leading, top, bottom): (48 - cover 32) / 2, the approved Apple size. */
    val innerPad: Float = SwiftlyTokens.Spacing.sm
    /** The capsule's height: the cover and the inner padding on both sides. The side button's side. */
    val height: Float = SwiftlyTokens.Size.miniPlayer
    /**
     * Music: the space left of the square cover: the capsule's radius minus the cover's corner. The cover's corner then keeps the top/bottom
     * inset to the capsule's rounding all around (square, a bit further right, not round).
     */
    val musicCoverLead: Float = height / 2 - SwiftlyTokens.Radius.small
    /** The white of the thin material under the capsule's tint. */
    const val materialLight = 0.07f
    /** A button that is off (the last title: no next). */
    const val offOpacity = 0.45f // MiniPlayer.swift:106
    /** Music: share of the cover tone laid over the glass (the capsule takes its colour from the cover). */
    const val tintShare = 0.35f // MiniPlayer.swift:108
    /** The glyph sizes of the buttons and the meta glyph: sized by `size.mini-glyph` and its family, not a text. */
    val glyph: Float = SwiftlyTokens.Size.miniGlyph
    val glyphNext: Float = SwiftlyTokens.Size.miniGlyphNext
    val glyphBar: Float = SwiftlyTokens.Size.barGlyph
    val glyphMeta: Float = SwiftlyTokens.Size.miniMetaGlyph
    val glyphMetaBar: Float = SwiftlyTokens.Size.barMetaGlyph
}

/** Pure rules, apart from the composables so a test can read them. */
object SwiftlyMiniRules {
    /** Phone and pad draw the capsule, the desktop the bar; the TV has its own "now playing" chip. */
    fun isBar(device: SwiftlyDevice): Boolean = device == SwiftlyDevice.Desktop

    /** The button's glyph for a state: a playing item shows pause (what a tap does), a stopped one shows play. */
    fun glyphName(state: SwiftlyMiniState): String = if (state == SwiftlyMiniState.Playing) "pause.fill" else "play.fill"

    fun coverWidth(app: SwiftlyMiniApp, bar: Boolean): Float = when {
        app == SwiftlyMiniApp.Player && !bar -> SwiftlyTokens.Size.miniCoverWide
        app == SwiftlyMiniApp.Music && !bar -> SwiftlyTokens.Size.miniCover
        app == SwiftlyMiniApp.Player -> SwiftlyTokens.Size.barCoverWide
        else -> SwiftlyTokens.Size.barCover
    }

    fun coverHeight(bar: Boolean): Float = if (bar) SwiftlyTokens.Size.barCover else SwiftlyTokens.Size.miniCover

    /**
     * The Player's wide cover is concentric to the capsule: inner radius = outer radius - the padding between them. Music's square cover
     * and the bar's covers take `small`, the radius of every other small cover; Music's stands further in (`musicCoverLead`).
     */
    fun coverRadius(app: SwiftlyMiniApp, bar: Boolean): Float =
        if (app == SwiftlyMiniApp.Music || bar) SwiftlyTokens.Radius.small else SwiftlyMiniTheme.height / 2 - SwiftlyMiniTheme.innerPad

    /** The space between the capsule's left edge and the cover. */
    fun coverLead(app: SwiftlyMiniApp): Float = if (app == SwiftlyMiniApp.Music) SwiftlyMiniTheme.musicCoverLead else SwiftlyMiniTheme.innerPad

    /** Whether the next button takes taps. */
    fun canSkip(state: SwiftlyMiniState, hasNext: Boolean): Boolean = hasNext && state != SwiftlyMiniState.Loading

    /**
     * The shape both time slots reserve: the longer time with every digit as 0. With tabular digits each slot keeps one width, so the bar
     * does not grow while the times are still empty (a loading start) and does not jump each second; it only moves when a time gains a
     * digit (9:59 to 10:00).
     */
    fun timeShape(elapsed: String, remaining: String): String {
        val longer = if (elapsed.length >= remaining.length) elapsed else remaining
        val shape = longer.map { if (it.isDigit()) '0' else it }.joinToString("")
        return shape.ifEmpty { "0:00" }
    }
}

/** The bar's time line: the progress (`null` hides the line) and the two times. */
class SwiftlyMiniTime(val progress: Float? = null, val elapsed: String = "", val remaining: String = "")

/**
 * The floating glass of the capsule: the blur, `glassMini` over it, one hairline edge; a press scales it to `pressedMini` and lights it to
 * `glassPlayerPressed`. [pressed] comes from the caller's touch-down.
 */
internal fun Modifier.miniGlass(shape: Shape, pressed: Boolean, tint: Color? = null): Modifier = composed {
    val haze = LocalSwiftlyHaze.current
    val blurred = SwiftlyGlass.blurAvailable && haze != null
    val scale = partPressScale(pressed, SwiftlyTokens.State.pressedMini)
    var m: Modifier = this.graphicsLayer { scaleX = scale; scaleY = scale }.clip(shape)
    if (blurred) {
        m = m.hazeBlur(
            input = HazeInput.Sources(haze),
            style = HazeBlurStyle { blurRadius((SwiftlyTokens.Blur.miniPlayer.radius * SwiftlyGlass.hazePerIosSigma).dp); colorEffects(emptyList()) },
        )
    }
    // The capsule stands in the tab bar's veil: iOS blurs the content as the veil has already faded it.
    val veil = LocalSwiftlyGlassVeil.current
    if (blurred && veil != null) m = m.veilTone(veil)
    // The light the thin system material leaves in its blur (iPhone: the capsule over the veiled posters is grey, (40,34,38)).
    if (blurred) m = m.background(SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyMiniTheme.materialLight), shape)
    val tone = SwiftlyTokens.Colors.glassMini
    m = m.background(tone.color.copy(alpha = if (blurred) tone.alpha else SwiftlyTokens.Backdrop.glassFallback), shape)
    if (pressed) m = m.background(SwiftlyTokens.Colors.glassPlayerPressed.color, shape)
    if (tint != null) m = m.background(tint.copy(alpha = tint.alpha * SwiftlyMiniTheme.tintShare), shape)
    m.border(SwiftlyPartsTheme.rowHairline.dp, SwiftlyTokens.Colors.glassMiniEdge.color, shape)
}

/** The capsule's glass for a player of the app's own (the tablet's bar of the Music app). */
fun Modifier.swiftlyMiniGlass(shape: Shape, tint: Color? = null): Modifier = miniGlass(shape, pressed = false, tint)

/** Touch-down feedback on the whole part; it watches the touch before the buttons inside and never takes it from them. */
private fun Modifier.miniPressFeedback(onPressed: (Boolean) -> Unit): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        onPressed(true)
        waitForUpOrCancellation(PointerEventPass.Initial)
        onPressed(false)
    }
}

// MARK: Pieces

@Composable
private fun MiniCover(app: SwiftlyMiniApp, bar: Boolean, loading: Boolean, cover: @Composable () -> Unit) {
    val faceOnly = LocalSwiftlyMiniFaceOnly.current
    val shape = RoundedCornerShape(SwiftlyMiniRules.coverRadius(app, bar).dp)
    Box(
        Modifier
            .size(SwiftlyMiniRules.coverWidth(app, bar).dp, SwiftlyMiniRules.coverHeight(bar).dp)
            .clip(shape)
            .swiftlyBreathing(loading)
            .clearAndSetSemantics { },
    ) {
        if (!faceOnly) {
            Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.surfaceRaised.color))
            if (!loading) cover()
        }
    }
}

@Composable
private fun MiniLines(title: String, subtitle: String, deviceGlyph: SwiftlyGlyphSlot?, bar: Boolean, modifier: Modifier) {
    Column(modifier) {
        BasicText(
            title, style = partText(SwiftlyTokens.TypeScale.labelMiniTitle).copy(color = SwiftlyTokens.Colors.textPrimary.color),
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically) {
            if (deviceGlyph != null) {
                Box(Modifier.clearAndSetSemantics { }) {
                    DrawGlyph(deviceGlyph, (if (bar) SwiftlyMiniTheme.glyphMetaBar else SwiftlyMiniTheme.glyphMeta).dp, SwiftlyTokens.Colors.accentSelection.color)
                }
            }
            BasicText(
                subtitle, Modifier.weight(1f, fill = false),
                style = partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyTokens.Colors.textSecondary.color),
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/** The play and pause button: a ring while loading. [glyph] is the icon's size. */
@Composable
private fun MiniToggleButton(state: SwiftlyMiniState, glyph: Float, onClick: () -> Unit) {
    val look = LocalSwiftlyMiniLook.current
    val loading = state == SwiftlyMiniState.Loading
    Box(
        Modifier
            .size(SwiftlyTokens.Size.miniButton.dp)
            .semantics {
                contentDescription = look.toggle
                stateDescription = if (loading) look.loading else if (state == SwiftlyMiniState.Playing) look.statePlaying else look.statePaused
            }
            .clickable(enabled = !loading, indication = null, interactionSource = remember { MutableInteractionSource() }, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (loading) {
            SwiftlySpinner(color = SwiftlyTokens.Colors.textPrimary.color, diameter = SwiftlyPartsTheme.spinner)
        } else {
            DrawGlyph(look.icon(SwiftlyMiniRules.glyphName(state)), glyph.dp, SwiftlyTokens.Colors.textPrimary.color)
        }
    }
}

@Composable
private fun MiniSkipButton(forward: Boolean, enabled: Boolean, glyph: Float, onClick: () -> Unit) {
    val look = LocalSwiftlyMiniLook.current
    Box(
        Modifier
            .size(SwiftlyTokens.Size.miniButton.dp)
            .alpha(if (enabled) 1f else SwiftlyMiniTheme.offOpacity)
            .semantics { contentDescription = if (forward) look.next else look.previous }
            .clickable(enabled = enabled, indication = null, interactionSource = remember { MutableInteractionSource() }, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        DrawGlyph(
            look.icon(if (forward) "forward.fill" else "backward.fill"), glyph.dp,
            if (enabled) SwiftlyTokens.Colors.textPrimary.color else SwiftlyTokens.Colors.textTertiary.color,
        )
    }
}

/** One time of the bar: the widest shape of both is laid hidden under it, so the slot keeps its width. */
@Composable
private fun MiniTimeSlot(text: String, shape: String, end: Boolean, style: TextStyle) {
    Box(contentAlignment = if (end) Alignment.CenterEnd else Alignment.CenterStart) {
        BasicText(shape, Modifier.alpha(0f).clearAndSetSemantics { }, style = style, maxLines = 1, softWrap = false)
        BasicText(text, style = style, maxLines = 1, softWrap = false)
    }
}

@Composable
private fun MiniTimeRow(t: SwiftlyMiniTime, device: SwiftlyDevice) {
    val style = partText(SwiftlyTokens.TypeScale.captionSmall).copy(color = SwiftlyTokens.Colors.textSecondary.color, fontFeatureSettings = "tnum")
    val shape = SwiftlyMiniRules.timeShape(t.elapsed, t.remaining)
    Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically) {
        MiniTimeSlot(t.elapsed, shape, end = true, style)
        SwiftlyProgress(t.progress ?: 0f, Modifier.weight(1f).alpha(if (t.progress == null) 0f else 1f), mode = SwiftlyProgressMode.Bar, device = device)
        MiniTimeSlot(t.remaining, shape, end = false, style)
    }
}

/** The bar's time row, asked ten times a second while [ticking]; the rest of the bar is not recomposed. */
@Composable
private fun MiniLiveTimeRow(time: () -> SwiftlyMiniTime, ticking: Boolean, device: SwiftlyDevice) {
    var tick by remember { mutableIntStateOf(0) }
    LaunchedEffect(ticking) {
        while (ticking) { delay(tickMillis); tick += 1 }
    }
    MiniTimeRow(remember(tick) { time() }, device)
}

private const val tickMillis = 100L // MiniPlayer.swift:`.animation(minimumInterval: 0.1`

// MARK: The part

/**
 * The mini player. Model-free: strings, a cover and closures in; the app owns what they mean.
 *
 * - Phone and pad: the glass capsule (`size.mini-player` high), one tap opens the player.
 * - Desktop: the player bar (`size.player-bar` high): cover and lines on the left, transport and time in the middle, the app's own
 *   controls ([trailing]) on the right.
 *
 * [deviceGlyph]: the glyph in front of the second line when the playback runs on another device. [hasNext]: Music: there is a next
 * title; `false` dims the button (the Player never has the button). [progress] / [elapsed] / [remaining]: the bar's time line; `null`
 * progress hides it. [open]: tap on the capsule (the bar has no open tap). [cover]: the picture; hidden while loading (the cover surface
 * breathes instead). [time] with [ticking]: the bar's live time line instead of the static three.
 */
@Composable
fun SwiftlyMiniPlayer(
    app: SwiftlyMiniApp,
    state: SwiftlyMiniState,
    title: String,
    subtitle: String,
    toggle: () -> Unit,
    cover: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    device: SwiftlyDevice = SwiftlyDevice.current,
    deviceGlyph: SwiftlyGlyphSlot? = null,
    hasNext: Boolean = true,
    hasPrevious: Boolean = true,
    progress: Float? = null,
    elapsed: String = "",
    remaining: String = "",
    open: () -> Unit = {},
    next: () -> Unit = {},
    previous: () -> Unit = {},
    tint: Color? = null,
    time: (() -> SwiftlyMiniTime)? = null,
    ticking: Boolean = false,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    val loading = state == SwiftlyMiniState.Loading
    // Fixed-height part: its type stops at the cap while flowing text around it follows the system size; the text keeps its size (the
    // cover and buttons would not follow it).
    SwiftlyFixedHeightType {
        SwiftlyTextScales(false) {
            if (SwiftlyMiniRules.isBar(device)) {
                MiniBar(
                    app, state, title, subtitle, deviceGlyph, hasNext, hasPrevious, progress, elapsed, remaining, toggle, next, previous,
                    time, ticking, device, cover, trailing, modifier,
                )
            } else {
                val capsule = @Composable { m: Modifier ->
                    MiniCapsule(app, state, loading, title, subtitle, deviceGlyph, hasNext, open, toggle, next, tint, cover, m)
                }
                if (device == SwiftlyDevice.Pad) {
                    // iPad mode of the capsule: a small one, centred, instead of one that runs the width of the screen.
                    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) { capsule(Modifier.widthIn(max = SwiftlyMiniTheme.padWidth.dp).fillMaxWidth()) }
                } else {
                    capsule(modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun MiniCapsule(
    app: SwiftlyMiniApp, state: SwiftlyMiniState, loading: Boolean, title: String, subtitle: String, deviceGlyph: SwiftlyGlyphSlot?,
    hasNext: Boolean, open: () -> Unit, toggle: () -> Unit, next: () -> Unit, tint: Color?, cover: @Composable () -> Unit, modifier: Modifier,
) {
    val look = LocalSwiftlyMiniLook.current
    val openIdentifier = LocalSwiftlyMiniOpenIdentifier.current
    val faceOnly = LocalSwiftlyMiniFaceOnly.current
    var pressed by remember { mutableStateOf(false) }
    val capsule = RoundedCornerShape(percent = 50)
    Row(
        modifier
            .height(SwiftlyMiniTheme.height.dp)
            .then(if (faceOnly) Modifier else Modifier.miniPressFeedback { pressed = it }.miniGlass(capsule, pressed, tint))
            .padding(start = SwiftlyMiniRules.coverLead(app).dp, end = SwiftlyTokens.Spacing.sm.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        // The cover and the two lines are one button: a tap opens the player. The buttons beside it are their own.
        Row(
            Modifier
                .weight(1f)
                .semantics { contentDescription = "$title, $subtitle"; if (openIdentifier.isNotEmpty()) testTag = openIdentifier }
                .clickable(
                    interactionSource = remember { MutableInteractionSource() }, indication = null,
                    onClickLabel = look.open, role = Role.Button, onClick = open,
                ),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            MiniCover(app, bar = false, loading = loading, cover = cover)
            MiniLines(title, subtitle, deviceGlyph, bar = false, modifier = Modifier.weight(1f))
        }
        MiniToggleButton(state, SwiftlyMiniTheme.glyph, toggle)
        if (app == SwiftlyMiniApp.Music) MiniSkipButton(forward = true, enabled = SwiftlyMiniRules.canSkip(state, hasNext), glyph = SwiftlyMiniTheme.glyphNext, onClick = next)
    }
}

@Composable
private fun MiniBar(
    app: SwiftlyMiniApp, state: SwiftlyMiniState, title: String, subtitle: String, deviceGlyph: SwiftlyGlyphSlot?, hasNext: Boolean,
    hasPrevious: Boolean, progress: Float?, elapsed: String, remaining: String, toggle: () -> Unit, next: () -> Unit, previous: () -> Unit,
    time: (() -> SwiftlyMiniTime)?, ticking: Boolean, device: SwiftlyDevice, cover: @Composable () -> Unit,
    trailing: @Composable RowScope.() -> Unit, modifier: Modifier,
) {
    val loading = state == SwiftlyMiniState.Loading
    Row(
        modifier
            .fillMaxWidth()
            .height(SwiftlyTokens.Size.playerBar.dp)
            .background(SwiftlyTokens.Colors.surfaceBase.color)
            .padding(horizontal = SwiftlyTokens.Spacing.lg.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp), verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f).semantics(mergeDescendants = true) { },
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            MiniCover(app, bar = true, loading = loading, cover = cover)
            MiniLines(title, subtitle, deviceGlyph, bar = true, modifier = Modifier.weight(1f))
        }
        Column(
            Modifier.width(SwiftlyTokens.Size.barCenter.dp),
            verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp), verticalAlignment = Alignment.CenterVertically) {
                if (app == SwiftlyMiniApp.Music) MiniSkipButton(forward = false, enabled = hasPrevious && !loading, glyph = SwiftlyMiniTheme.glyphNext, onClick = previous)
                MiniToggleButton(state, SwiftlyMiniTheme.glyphNext, toggle)
                if (app == SwiftlyMiniApp.Music) MiniSkipButton(forward = true, enabled = SwiftlyMiniRules.canSkip(state, hasNext), glyph = SwiftlyMiniTheme.glyphNext, onClick = next)
            }
            if (time != null) MiniLiveTimeRow(time, ticking, device) else MiniTimeRow(SwiftlyMiniTime(progress, elapsed, remaining), device)
        }
        CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textSecondary.color) {
            Row(
                Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.lg.dp, Alignment.End), verticalAlignment = Alignment.CenterVertically,
                content = trailing,
            )
        }
    }
}
