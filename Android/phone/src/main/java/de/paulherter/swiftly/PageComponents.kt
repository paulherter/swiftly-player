package de.paulherter.swiftly

import dev.chrisbanes.haze.hazeSource
import androidx.activity.compose.setContent
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.offset
import de.paulherter.swiftly.design.parts.SwiftlyWashKind
import de.paulherter.swiftly.design.parts.swiftlyPressFeedback
import de.paulherter.swiftly.design.parts.swiftlyPressMenu
import de.paulherter.swiftly.design.parts.swiftlyWashFeedback
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.heading
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.statusBarsPadding
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.State
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyHaptics
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.launchHeader
import de.paulherter.swiftly.design.parts.launchProfile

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
    // Noted at the start: a page left while its tiles still fade in shows them at once when one comes back, instead of an empty page again (#98).
    LaunchedEffect(Unit) { if (!present) { present = true; coverage.animateTo(1f, Motion.reveal()) } }
    Modifier.graphicsLayer { alpha = coverage.value }
}

/** `Theme.PressRow`: rows brighten, buttons shrink. The package's wash (`SwiftlyWashPressStyle`), so a page's row answers like the parts' rows. */
fun Modifier.pressRow(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    swiftlyWashFeedback(source).clickable(source, null, onClick = perform)
}

/** `SwiftlyWashPressStyle(.dim)`: the label dims, for text directly on image color. */
fun Modifier.pressText(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    swiftlyWashFeedback(source, SwiftlyWashKind.Dim).clickable(source, null, onClick = perform)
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
    val jerk = rememberJerk()
    swiftlyWashFeedback(source)
        .combinedClickable(source, null, onLongClick = { jerk(Jerk.Medium); lengthy() }, onClick = perform)
}

/** `pressRow` with the hosted menu of a long press ([tilePressMenu]): the row itself lifts off its place. */
@Composable
fun Modifier.pressRowMenu(menu: de.paulherter.swiftly.design.parts.SwiftlyPressMenu, perform: () -> Unit): Modifier {
    val source = remember { MutableInteractionSource() }
    return swiftlyWashFeedback(source).swiftlyPressMenu(menu, onClick = perform, interactionSource = source)
}

/** `pressText` with the hosted menu of a long press; without a [menu] it is `pressText`. */
@Composable
fun Modifier.pressTextMenu(menu: de.paulherter.swiftly.design.parts.SwiftlyPressMenu?, perform: () -> Unit): Modifier {
    if (menu == null) return pressText(perform)
    val source = remember { MutableInteractionSource() }
    return swiftlyWashFeedback(source, SwiftlyWashKind.Dim).swiftlyPressMenu(menu, onClick = perform, interactionSource = source)
}

enum class Jerk { Lightweight, Medium, Success }

/** `Theme.jerk`: on press, never only on the server's answer; a late tick belongs to nothing. The one place is [SwiftlyHaptics]. */
@Composable
fun rememberJerk(): (Jerk) -> Unit {
    val haptics = LocalSwiftlyHaptics.current
    return remember(haptics) {
        { r ->
            when (r) {
                Jerk.Lightweight -> haptics.tap(SwiftlyHaptics.Weight.Light)
                Jerk.Medium -> haptics.tap(SwiftlyHaptics.Weight.Medium)
                Jerk.Success -> haptics.success()
            }
        }
    }
}

/** `Theme.PressButton`: every button gives way, by its scale alone (`SwiftlyPressStyle`). No ripple: that is Material, not this app. */
fun Modifier.tapOn(perform: () -> Unit): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    swiftlyPressFeedback(source).clickable(source, null, onClick = perform)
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
 * Mirrors `BlurHeader(offset:)` in `Style.swift`: the header of a root page. The content
 * scrolls underneath, and the glass only fades in once something is actually below it:
 * over the first 30 points of travel. At rest it covers nothing and would be pure decoration.
 * No hairline: the glass fades into the ground and has no edge to hide.
 *
 * Side margin of the page, bottom 12: the header ends where the scroll area starts.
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
        // At a cold start the glyphs wait for their moment and the picture for the flying circle (`LaunchEntrance`).
        // The visible 16 to the glyph on the right too: 22 beside the bookmark, 11 where the picture comes next.
        val besidePicture = !app.settings.watchlist && app.gemeinsam.value.openGroups.size == 0
        Row(Modifier.offset(x = if (besidePicture) 11.dp else 22.dp).launchHeader(), verticalAlignment = Alignment.CenterVertically) { front() }
        // The heart belongs to the group, on every main page (`HeaderTargets`): left of the watchlist, and while
        // something plays elsewhere (or a group exists) the offer takes its place instead of a further icon.
        // Visible gaps 16 everywhere (iPhone `HStack(spacing: -6)` on 44 targets): the boxes are placed with offsets
        // because the avatar target is 50 wide and sits 5 beyond the margin, the avatar itself on the margin.
        Box(Modifier.offset(x = 19.5.dp).launchHeader()) {
            // No heart in the header (iOS `HeaderTargets`, element 01): supporting lives on the profile page.
            if (app.gemeinsam.value.openGroups.size > 0) TakeoverCharacter(app)
        }
        // Filled, but not a state: here the bookmark is a destination, not a marker. Gone when the
        // watchlist is switched off in Appearance.
        if (app.settings.watchlist) {
            Box(Modifier.offset(x = 13.5.dp).launchHeader().size(44.dp).tapOn { open(Destination("merkliste", translated("Merkliste"), "Merkliste")) },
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
            Box(Modifier.padding(end = 5.dp).size(34.dp).launchProfile()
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

/** The signed-in account's picture ([ProfileCharacter]). */
@Composable
fun ProfileImage(app: SwiftlyApplication, size: Dp) =
    ProfileCharacter(app.username(), app.rk.userImage((size.value * 3).toLong()), size)

/**
 * Mirrors `AppParts.bar`: the package's `SwiftlyProgress`, square on a picture's bottom edge, [round] where it stands free in a row.
 * Android TV keeps its own four points.
 */
@Composable
fun ProgressBar(share: Double, modifier: Modifier = Modifier, round: Boolean = false) {
    val device = de.paulherter.swiftly.design.parts.SwiftlyDevice.current
    de.paulherter.swiftly.design.parts.SwiftlyProgress(share.toFloat(), modifier,
        if (round) de.paulherter.swiftly.design.parts.SwiftlyProgressMode.Bar else de.paulherter.swiftly.design.parts.SwiftlyProgressMode.Tile,
        if (device == de.paulherter.swiftly.design.parts.SwiftlyDevice.Tv) de.paulherter.swiftly.design.parts.SwiftlyDevice.Phone else device)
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
 * dark disc at the top right, in the episode list and the download list. The picture keeps its full
 * colour: the check alone says it. 0.78 like every other dark disc on an image.
 */
@Composable
fun BoxScope.WatchedCheckmark() {
    Box(Modifier.align(Alignment.TopEnd).padding(5.dp).size(18.dp).clip(CircleShape).background(Theme.reason.copy(alpha = 0.78f)),
        contentAlignment = Alignment.Center) {
        Symbol(Glyph.Checkmark, 10.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Gesehen"))
    }
}

/** The breath of the television's "trying right now" symbol. */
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

/**
 * A placeholder surface of the pages: the shared [de.paulherter.swiftly.design.parts.SwiftlySkeleton], which breathes on the one shared clock.
 * It draws from the very first frame, as on iOS. A grace period before the first draw (it was 250 ms, so that a fast answer never
 * flashed grey shapes) left the page as a bare ground with only its header for the first frames of every first visit to a tab
 * (measured: brightness 33 -> 12 with nothing under the header, then the shapes).
 */
@Composable
fun LoadField(modifier: Modifier, corner: Dp = Theme.cornerTile) =
    de.paulherter.swiftly.design.parts.SwiftlySkeleton(modifier, corner.value, Theme.area)

/** Mirrors `ArtworkPlaceholder`: 2:3 poster, then the real tile's caption (title line, caption gap, quiet line) at the tokens' line heights. */
@Composable
fun TilePlaceholder() {
    // The caption's lines grow with the system text size, up to the cap of a fixed-height part.
    val grow = LocalDensity.current.fontScale.coerceAtMost(de.paulherter.swiftly.design.SwiftlyPending.typeCapFixedHeight)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LoadField(Modifier.fillMaxWidth().aspectRatio(2f / 3f))
        Column(verticalArrangement = Arrangement.spacedBy(de.paulherter.swiftly.design.parts.SwiftlyTileTheme.captionGap.dp)) {
            LoadField(Modifier.fillMaxWidth().height((SwiftlyTokens.TypeScale.labelTile.lineHeight * grow).dp), 3.dp)
            LoadField(Modifier.size(42.dp, (SwiftlyTokens.TypeScale.captionSmall.lineHeight * grow).dp), 3.dp)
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
 * The whole-page error of a page that could not load, with the cause the page itself was given ([failureWord]): "Server ist abgetaucht" only
 * when the server really did not answer. A refused token reads "Anmeldung abgelehnt" and starts the same check and sign-off as Home
 * (`revokedFromPage`, u7-5), which leads to the sign-in again.
 */
@Composable
fun PageDisruption(app: SwiftlyApplication, cause: String?, retry: () -> Unit) {
    val (heading, sentence) = homeTrouble(app.serverAddress(), cause, app.activeServer())
    val why = PageFailure.of(cause)
    if (why == PageFailure.Refused) androidx.compose.runtime.LaunchedEffect(cause) { app.revokedFromPage() }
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
 * `cause`: why, in the core's word ([failureWord]). Only a server that did not answer is "abgetaucht".
 *
 * `spacingTop` is 40 below an empty hint and 0 below a row heading that brings its own spacing.
 */
@Composable
fun DisturbHint(address: String?, cause: String?, modifier: Modifier = Modifier, spacingTop: Dp = 40.dp,
                 retry: (() -> Unit)? = null, loads: Boolean = false) {
    val app = androidx.compose.ui.platform.LocalContext.current.applicationContext as? SwiftlyApplication
    val (heading, sentence) = homeTrouble(address ?: translated("Der Server"), cause, app?.addressOf(address))
    // The package's inline status page (iOS `DisturbHint`): the small drive mark, the title, the sentence and one button.
    de.paulherter.swiftly.design.parts.SwiftlyStatusPage(
        de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Offline, modifier, de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement.Inline,
        symbol = AppLogin.glyph(PageFailure.of(cause).glyph.let { if (it == Glyph.Padlock) it else Glyph.DriveX }), title = heading, text = sentence,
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
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp, Alignment.CenterVertically)) {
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
                  /** TV only: where the panel stands (`TvPanel`); the phone has its sheet. */
                  val tvPlace: de.paulherter.swiftly.tv.TvPanelPlace = de.paulherter.swiftly.tv.TvPanelPlace.Side,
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
                  /** Where the page has the room, a `full` sheet is a window of this size in the middle (the support page on a tablet). */
                  val window: androidx.compose.ui.geometry.Size? = null,
                  /** One quiet line under the title, for a question that needs a word of reassurance (`note`). */
                  val note: String? = null,
                  /** Drawn behind the content over the whole card (`SheetModifier.light`, `LookGlowLayer`). */
                  val backdrop: (@Composable BoxScope.() -> Unit)? = null,
                  /** Several rows ticked at once (the filter sheet: status, years and language); `selected` is then ignored. */
                  val ticked: Set<String>? = null,
                  /** Rows that show but do nothing (the filter sheet's "loading" line). */
                  val inactive: Set<String> = emptySet(),
                  val select: (String) -> Unit)

/**
 * Mirrors `SelectionSheet` + `SheetModifier` in `Style.swift`. Lies above the bar: on iOS the
 * sheet hangs behind `.sectionBar()`. So the main view holds it (`app.sheet`), not the page
 * that opens it. Every request is drawn by the package's one sheet (`SwiftlySheetCarrier`), which brings the card, its
 * physics, the scrim and back with it.
 */
@Composable
fun SheetStatus(app: SwiftlyApplication) {
    val wish = app.sheet.value
    // The last request stays so its card leaves with content when closing.
    val last = remember { arrayOfNulls<SheetRequest>(1) }
    if (wish != null) last[0] = wish
    last[0]?.let { w -> PartSheet(w, wish != null) { app.sheet.value = null } }
}

/** The sheet look of the app for the package's sheet: its accent and warning, its icons by the glyph's name. */
@Composable
internal fun appSheetLook(): de.paulherter.swiftly.design.parts.SwiftlySheetLook {
    val accent = Theme.accent
    val warning = Theme.warning
    val none: de.paulherter.swiftly.design.parts.SwiftlyGlyphSlot = { }
    return remember(accent, warning) {
        de.paulherter.swiftly.design.parts.SwiftlySheetLook(
            accent = accent, warning = { warning },
            // The size the package passes only picks the stroke on iOS; the row draws the glyph at its own size (`labelRow`).
            icon = { name, _ ->
                when (name) {
                    "" -> none
                    "checkmark" -> AppLogin.glyph(Glyph.Checkmark)
                    else -> AppLogin.glyph(Glyph.valueOf(name))
                }
            },
            cancel = translated("Abbrechen"),
        )
    }
}

/** One request in the package's sheet (iOS `SelectionSheet`, `ActionSheet`, or free content with its own rows). */
@Composable
private fun PartSheet(w: SheetRequest, opened: Boolean, close: () -> Unit) {
    androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook provides appSheetLook()) {
        val draw = w.backdrop
        val light: (@Composable () -> Unit)? = if (draw != null) ({ Box(Modifier.fillMaxSize(), content = draw) }) else null
        de.paulherter.swiftly.design.parts.SwiftlySheetCarrier(
            opened, { if (!it) close() }, dimmed = w.dimmed, large = w.full, scrollsContent = w.scrollContent, window = w.window,
            light = light,
        ) {
            val own = w.content
            if (own != null) {
                if (w.heading) de.paulherter.swiftly.design.parts.SwiftlySheetTitle(w.title)
                // Glass on the card blurs the card, not the page under the sheet (see `LocalSwiftlyGlassGround`).
                androidx.compose.runtime.CompositionLocalProvider(
                    de.paulherter.swiftly.design.parts.LocalSwiftlyGlassGround provides if (w.full) Theme.reason else Theme.area,
                ) { androidx.compose.runtime.key(w) { own(close) } }
            } else if (w.icons.isEmpty()) {
                de.paulherter.swiftly.design.parts.SwiftlySelectionList(
                    close, w.title, w.entries, { it.text }, { e -> w.ticked?.contains(e.value) ?: (e.value == w.selected) },
                    { w.select(it.value) }, { w.categories[it.value] },
                )
            } else {
                de.paulherter.swiftly.design.parts.SwiftlyActionList(close, w.title, w.entries.map { e ->
                    de.paulherter.swiftly.design.parts.SwiftlySheetAction(w.icons[e.value]?.name.orEmpty(), e.text, e.value in w.cautionary) { w.select(e.value) }
                }, w.note)
            }
        }
    }
}

/** The cancel row at the foot of a sheet, `SheetCancel`: 15 Medium `schriftLeise`, at least 54. */
@Composable
internal fun SheetCancel(close: () -> Unit) =
    de.paulherter.swiftly.design.parts.SwiftlySheetCancel(text = translated("Abbrechen"), perform = close)

/** `SheetLine`: full width, from card edge to card edge. */
@Composable
internal fun SheetLine() = de.paulherter.swiftly.design.parts.SwiftlySheetLine()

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
                    ServerPicture(model = url, contentDescription = null, contentScale = ContentScale.Crop, modifier = modifier)
                },
            ) {
                de.paulherter.swiftly.shared.ProvideSwiftlyDesignEnvironment {
                    de.paulherter.swiftly.design.parts.SwiftlyMenuHost(Modifier.fillMaxSize(), content)
                }
            }
        }
    }

/** The TV's loading ring (tvOS draws the system's); phone and tablet use the shared `SwiftlySpinner`. */
@Composable
fun Spinner(size: Dp, color: Color = Theme.fontQuiet, modifier: Modifier = Modifier) {
    androidx.compose.material3.CircularProgressIndicator(modifier.size(size), color = color,
        strokeWidth = (size.value / 8f).coerceIn(2f, 4f).dp, strokeCap = androidx.compose.ui.graphics.StrokeCap.Round)
}

/** How far a page's content has shrunk (0 = not at all): set around a page that lies under a zooming title, read where `HeaderAndContent` draws the content. */
val LocalPageRecede = androidx.compose.runtime.compositionLocalOf<() -> Float> { { 0f } }
