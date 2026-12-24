// Twin of Parts/PlayerSheet.swift: the player's menus as ONE full-screen glass (every menu opens full screen over the picture, "einfach so
// Vollbild und dann dieses Glas"). Folgen, Untertitel & Ton, Einstellungen and the others are the same part with different content:
// nothing jumps when one turns into another. The levels inside are the menu box's (`SwiftlyMenuBox`), so rows, segments and pushed
// levels are the one menu family. Glass only through `swiftlyGlass(Vollbild, ...)` on a shape without corners.
//
// **Mode `Player`, full screen.** It opens with a fade and a slight scale of the CONTENT (Reduce Motion: the fade alone); the glass
// itself is never scaled and never grows: it is laid out at the screen's full size from the first frame and only fades, at its finished
// blur radius. Opacity and transform only. **One X that stays**: the X sits exactly on the player's X from the first frame to the last;
// it neither fades nor scales with the content, so the eye sees one X that now closes the menu. A pushed level puts a round back arrow
// before its title; the X still closes everything. A swipe down on the glass or the header closes too.
//
// iOS -> Android:
// - The part fills the box it is laid in and assumes an edge-to-edge host (the player Activity): the glass reaches under the system bars
//   and the safe insets only move the header and the content (`rememberSafeInsets`).
// - SwiftUI's `allowsHitTesting(false)` while closed: nothing is composed once the fade is over; while it closes the menu swallows
//   touches (Compose has no pass-through for an overlay that is still drawn).
// - The Android back button closes the menu (a pushed level goes back first) through `LocalSwiftlyBackHandler`.
// - The debug probe and the old-motion test lever (`SWIFTLY_GLASS_OLD_MOTION`) are iOS test tooling and not ported.
// - The speed of the closing swipe is the release velocity (dp/s) against `playerSheetCloseSpeed`; iOS compares the predicted end,
//   which is a quarter of that scale.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.TypeWeight
import de.paulherter.swiftly.design.TypeToken
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.hazeSource
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/**
 * **Mode `Player`, full screen.** Fills the box it is laid over: the glass edge to edge, a header row (title left, the X right, the safe
 * areas respected) and the content below.
 *
 * - [title]: the root's title; `null` where the content draws its own header (Folgen), which then leaves the X's place free.
 * - [levelTitle]: the title of a pushed level (by its navigator id), shown after the back arrow. [back]: the back arrow of a pushed level.
 * - [root] / [pushed]: the levels, as in `SwiftlyMenuBox`; [contentKey]: a new key swaps the root content with a fade.
 */
@Composable
fun SwiftlyPlayerFullMenu(
    isOpen: Boolean,
    navigator: SwiftlyMenuNavigator,
    close: () -> Unit,
    modifier: Modifier = Modifier,
    back: () -> Unit = {},
    contentKey: String = "",
    title: String? = null,
    levelTitle: (String) -> String? = { null },
    closeLabel: String = "Schließen",
    /** The remote (Android TV, tvOS `PlayerOptionsLayer(sheet:)`): no X and no back circle, Back does both; the head on the
     *  TV's title-safe margin at the top left on every level. */
    remote: Boolean = false,
    root: @Composable () -> Unit,
    pushed: @Composable (String) -> Unit,
) {
    val reduce = LocalReduceMotion.current
    // The menu appears one frame AFTER it is mounted, so opening animates like closing does. Also with Reduce Motion: the fade must
    // START at 0 (an animated value begins at its first target, so a sheet mounted already "shown" would stand at full alpha at once
    // while its content faded in: the empty-sheet frame), and the one invisible frame is no frame the eye sees.
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(isOpen) { shown = isOpen }
    val spec = motion<Float>(SwiftlyMotion.Role.Sheet, exit = !shown)
    val fade by de.paulherter.swiftly.design.animateAlphaAsState(if (shown) 1f else 0f, spec, reduce, "playerMenuFade")
    val contentScale by animateFloatAsState(
        if (reduce || shown) 1f else (SwiftlyTokens.Motion.menu.scale ?: 1f), spec, label = "playerMenuScale",
    )
    LocalSwiftlyBackHandler.current(isOpen) { if (navigator.path.isNotEmpty()) back() else close() }
    if (!isOpen && !shown && fade < goneBelow) return

    val gap = SwiftlyPending.playerSheetHeaderGap
    val hasHeader = title != null || navigator.path.isNotEmpty()
    // The glass reaches under the safe areas (it is laid out at the full size); they tell where the notch and the home bar are.
    val safe = rememberSafeInsets()
    val edges = rememberPlayerHeaderEdges()
    // The picture's blurred copy is the blur source of the buttons that stand on the glass, as the live picture is on iOS.
    val sheetHaze = remember { HazeState() }
    // Only whether there is a copy: the copies themselves come many times a second and are read by the backdrop alone.
    val backdrop = LocalSwiftlyPlayerBackdrop.current
    val backdropShown by remember(backdrop) { androidx.compose.runtime.derivedStateOf { backdrop?.value != null } }
    CompositionLocalProvider(
        // While the sheet fades out its rows keep their focus look: focus is back on the button that opened it, and the white pill must
        // leave with the sheet, not one frame ahead of it.
        de.paulherter.swiftly.design.LocalFocusHold provides !isOpen,
        LocalSwiftlySheetLayoutView provides SwiftlyPlayerSheetLayoutView,
        LocalSwiftlyHaze provides (if (backdropShown) sheetHaze else LocalSwiftlyHaze.current),
        // The buttons on the sheet stand on its glass, not on the video.
        LocalSwiftlyPlayerPicture provides null,
    ) {
        BoxWithConstraints(
            modifier
                .fillMaxSize()
                .then(if (isOpen) Modifier else Modifier.swallowTouches())
                .semantics { testTag = "PlayerFullMenu"; dismiss { close(); true } },
        ) {
            // The remote (tvOS `SwiftlyPlayerFullMenu`): the head on the TV's title-safe margin at the top left on every level
            // (60 pt top and bottom, 80 pt at the sides of a 1920 pt screen, halved), the content centres itself in the room below.
            val side = if (remote) RemoteSheet.side else edges.side
            val top = if (remote) RemoteSheet.top else edges.top
            val bottomPad = if (remote) RemoteSheet.top else max(SwiftlyTokens.Spacing.sheetInset, safe.bottom)
            val width = max(0f, maxWidth.value - 2 * side)
            val header = if (hasHeader) SwiftlyTokens.Size.playerGlass + gap else 0f
            val inner = max(0f, maxHeight.value - top - header - bottomPad)
            // The glass: the screen's full size at rest and in flight, fading only. Its empty parts take the swipe down.
            if (backdrop != null && backdropShown) {
                // The video is a surface no blur can read, so the host hands over small copies of its picture: smeared here, under the
                // glass tint (iOS blurs the live picture at the glass radius).
                PlayerGlassOver(backdrop, Modifier.graphicsLayer { alpha = fade }.hazeSource(sheetHaze), wide = remote) {
                    Modifier.swipeDown(isOpen, close)
                }
            } else Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = fade }
                    .swiftlyGlass(SwiftlyGlass.Level.Vollbild, RectangleShape)
                    .swipeDown(isOpen, close),
            )
            // The content: fade and the menu scale, over the glass.
            Column(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = fade; scaleX = contentScale; scaleY = contentScale }
                    .padding(top = top.dp, start = side.dp, end = side.dp),
            ) {
                if (hasHeader) {
                    SwiftlyPlayerSheetHeader(
                        title = title, level = navigator.current?.let(levelTitle), levelKey = navigator.current ?: "", back = back, remote = remote,
                        modifier = Modifier.swipeDown(isOpen, close).padding(bottom = gap.dp),
                    )
                }
                CompositionLocalProvider(
                    LocalSwiftlyMenuBottomInset provides bottomPad,
                    LocalSwiftlyMenuBleed provides side,
                    LocalSwiftlyMenuBackInHeader provides true,
                ) {
                    SwiftlyMenuBox(
                        navigator = navigator, width = width, maxHeight = inner + bottomPad, contentKey = contentKey, framed = false,
                        root = root, pushed = pushed,
                    )
                }
            }
            // The X: on the player's X, never faded or scaled, so it does not arrive a second time. None on the remote: Back closes.
            if (!remote) Box(Modifier.align(Alignment.TopEnd).padding(top = top.dp, end = side.dp)) {
                SwiftlyPlayerSheetClose(closeLabel, close)
            }
        }
    }
}

/** The remote's sheet margins in dp: tvOS's title-safe 60 pt (top, bottom) and `playerMenuSide` 80 pt (sides), halved. */
internal object RemoteSheet {
    const val top = 30f
    const val side = 40f
    /** The head's title: the TV's page title (tvOS `playerSheetTitle`, 48 pt bold). */
    val title = TypeToken(24f, TypeWeight.Bold, 0f, 29f)
}

/** How long after a player sheet opened its picture starts to run: its opening movement stays free of copies. */
private const val runningAfterMs = 600L
/** How often the picture under a player sheet is copied while it runs. Under the glass's blur only light and colour are left of it. */
private const val runningEveryMs = 100L
/** How long the last copy stays after the sheet closed: until its glass has faded out. */
private const val goneAfterMs = 600L

/**
 * **The running picture under the player's full-screen sheets** (iOS and tvOS blur the live picture): the first copy when the sheet
 * [open]s, then one after the other while the film is [playing], none once it closed. [copy] takes one: `first` asks for a picture that can
 * be read at all, later ones may be dark (a dark scene is dark under the glass too). Every sheet of phone, tablet and TV uses this one.
 */
@Composable
fun RunPlayerBackdrop(open: Boolean, picture: androidx.compose.runtime.MutableState<androidx.compose.ui.graphics.ImageBitmap?>,
                      playing: () -> Boolean, copy: suspend (first: Boolean) -> androidx.compose.ui.graphics.ImageBitmap?) {
    val playingNow by androidx.compose.runtime.rememberUpdatedState(playing)
    val copyNow by androidx.compose.runtime.rememberUpdatedState(copy)
    LaunchedEffect(open) {
        var started = false; var retried = false
        if (!open) { kotlinx.coroutines.delay(goneAfterMs); picture.value = null; return@LaunchedEffect }
        // A copy that failed keeps the one before (a sheet opened again while the last one was still leaving).
        copyNow(picture.value == null)?.let { picture.value = it }
        while (true) {
            // Without a readable picture yet it is asked for again at the slower step.
            kotlinx.coroutines.delay(if (started && picture.value != null) runningEveryMs else runningAfterMs)
            started = true
            // A film that stands shows nothing new: without a picture it is asked once more, then only when it plays again.
            if (!playingNow() && (picture.value != null || retried)) continue
            if (picture.value == null) { retried = true; picture.value = copyNow(true) } else copyNow(false)?.let { picture.value = it }
        }
    }
}

/** The glass over the running copy, for the layers that are no [SwiftlyPlayerFullMenu]; a plain dark step while there is none. */
@Composable
fun SwiftlyPlayerGlassBackdrop(backdrop: androidx.compose.runtime.State<androidx.compose.ui.graphics.ImageBitmap?>?, modifier: Modifier = Modifier,
                               wide: Boolean = false, dark: Float = 0.8f) {
    val shown by remember(backdrop) { androidx.compose.runtime.derivedStateOf { backdrop?.value != null } }
    if (backdrop != null && shown) PlayerGlassOver(backdrop, modifier, wide) { Modifier }
    else Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color.copy(alpha = dark)).then(modifier))
}

/**
 * The full-screen glass over the copies of the video (the video is a surface no blur can read): the copy smeared, a black step
 * and the material's white wash, then the sheet's tint. [wide]: the TV asks for twice the radius (tvOS `SwiftlyGlass.Level.vollbild`)
 * and gets the most the system material blurs with (`SwiftlyGlassBlurHost.aim`), in points of a screen with twice as many of them. [tint] adds to the tint layer (the swipe).
 */
@Composable
private fun PlayerGlassOver(source: androidx.compose.runtime.State<androidx.compose.ui.graphics.ImageBitmap?>, modifier: Modifier, wide: Boolean, tint: () -> Modifier) {
    // Read here and nowhere above: a new copy draws this backdrop again and leaves the sheet on it alone.
    val backdrop = source.value ?: return
    // **The TV smears each copy once, not every frame**: a RenderEffect blur runs on the GPU for every frame the layer is drawn, and the sheet
    // fades over a full-screen blur (the weak GPU of a TV box dropped the opening and closing to a few frames per second). The copy is
    // shrunk, blurred on the CPU off the main thread and drawn as a plain bitmap: the same smear, no per-frame cost.
    val radius = if (wide) min(SwiftlyTokens.Blur.glass.radius * SwiftlyTokens.TV.factor, SwiftlyGlass.systemRadius) / SwiftlyTokens.TV.factor
        else SwiftlyTokens.Blur.glass.radius
    val sigmaPx = with(androidx.compose.ui.platform.LocalDensity.current) { (radius * SwiftlyGlass.pictureSigmaPerRadius).dp.toPx() }
    // RenderEffect takes a radius and blurs with sigma = 0.57735 * radius + 0.5 (as in `swiftlyPictureUnder`).
    val effectRadius = with(androidx.compose.ui.platform.LocalDensity.current) { ((sigmaPx - 0.5f) / 0.57735f).coerceAtLeast(0.1f).toDp() }
    val baked by androidx.compose.runtime.produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, backdrop, wide, sigmaPx) {
        value = if (wide) kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.Default) { bakeBlur(backdrop, sigmaPx) } else null
    }
    Box(modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color).clipToBounds()) {
        if (!wide) androidx.compose.foundation.Image(
            backdrop, null,
            Modifier.fillMaxSize().blur(effectRadius, BlurredEdgeTreatment.Unbounded),
            contentScale = androidx.compose.ui.layout.ContentScale.Fit,
        ) else baked?.let {
            // Crop: after the blur the edge is invisible, and the unbounded blur edge of the old path no longer hides bands at the sides.
            androidx.compose.foundation.Image(it, null, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.Crop,
                filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium)
        }
        // The thin dark material takes the picture far down (measured on test bars: iOS peaks about 14 levels over a base of
        // rgb(25,22,23); the plain blur under the tint alone peaked at 59 over 20): a black step, then the material's white wash.
        Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.State.playerSheetDim)))
        Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseWhite.color.copy(alpha = SwiftlyTokens.State.playerSheetLift)))
        Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.glassSheet.color.copy(alpha = SwiftlyTokens.Colors.glassSheet.alpha)).then(tint()))
    }
}

/** Where the header row of the player and of its menus stands: [side] from the left and right edge, [top] from the top edge, in dp. */
data class SwiftlyPlayerHeaderEdges(val side: Float, val top: Float)

/**
 * The one grid of the player's top row and the menus' header, so the X of a menu lies exactly on the player's X: `playerMenuSide`
 * from the sides or on the safe area's edge, `playerTop` from the top or on the safe area's edge, whichever is farther in.
 */
@Composable
fun rememberPlayerHeaderEdges(): SwiftlyPlayerHeaderEdges {
    val safe = rememberSafeInsets()
    return SwiftlyPlayerHeaderEdges(
        side = max(SwiftlyPending.playerMenuSide, max(safe.left, safe.right)),
        top = max(SwiftlyPending.playerTop, safe.top),
    )
}

/** The fade below which a closed menu is gone and nothing is composed. */
private const val goneBelow = 0.002f
/** A swipe starts to count after this many points (`DragGesture(minimumDistance: 12)`, PlayerSheet.swift:`minimumDistance: 12`). */
private const val swipeMinimum = 12f
/** The swipe must be this much more down than sideways (PlayerSheet.swift:`down > abs(width) * 1.5`). */
private const val swipeDownRatio = 1.5f

/** A swipe down closes: far enough, or fast enough, and more down than sideways. Taps and other gestures pass through untouched. */
private fun Modifier.swipeDown(enabled: Boolean, close: () -> Unit): Modifier = pointerInput(enabled) {
    if (!enabled) return@pointerInput
    val distance = SwiftlyPending.playerSheetCloseDistance.dp.toPx()
    val speed = SwiftlyPending.playerSheetCloseSpeed.dp.toPx()
    val minimum = swipeMinimum.dp.toPx()
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val tracker = VelocityTracker()
        tracker.addPosition(down.uptimeMillis, down.position)
        var last = down.position
        val ended = drag(down.id) { change ->
            tracker.addPosition(change.uptimeMillis, change.position)
            last = change.position
        }
        if (!ended) return@awaitEachGesture
        val dx = last.x - down.position.x
        val dy = last.y - down.position.y
        if (hypot(dx, dy) < minimum || dy <= abs(dx) * swipeDownRatio) return@awaitEachGesture
        if (dy > distance || tracker.calculateVelocity().y > speed) close()
    }
}

/** Eats every touch before the children see it (the menu while it closes). */
private fun Modifier.swallowTouches(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
    }
}

/** A small copy of the video's picture for the player glass to smear (see [SwiftlyPlayerFullMenu]); `null` shows the plain glass. */
val LocalSwiftlyPlayerBackdrop = androidx.compose.runtime.compositionLocalOf<androidx.compose.runtime.State<androidx.compose.ui.graphics.ImageBitmap?>?> { null }


/** [src] shrunk to an eighth and smeared with a Gaussian of [sigmaPx] (three box passes, edges clamped); drawn back up, it is the picture blurred. */
internal fun bakeBlur(src: androidx.compose.ui.graphics.ImageBitmap, sigmaPx: Float): androidx.compose.ui.graphics.ImageBitmap {
    val factor = 8
    var bmp = src.asAndroidBitmap().let { if (it.config == android.graphics.Bitmap.Config.HARDWARE) it.copy(android.graphics.Bitmap.Config.ARGB_8888, false) else it }
    // Halve three times (a plain bilinear shrink by eight skips pixels).
    repeat(3) { bmp = android.graphics.Bitmap.createScaledBitmap(bmp, max(1, bmp.width / 2), max(1, bmp.height / 2), true) }
    val w = bmp.width; val h = bmp.height
    val px = IntArray(w * h); bmp.getPixels(px, 0, w, 0, 0, w, h)
    val sigma = max(0.5f, sigmaPx / factor)
    // Box width of three passes for a Gaussian sigma.
    val box = max(1, kotlin.math.sqrt(12f * sigma * sigma / 3f + 1f).toInt())
    val r = box / 2
    val tmp = IntArray(w * h)
    repeat(3) {
        boxPass(px, tmp, w, h, r, horizontal = true); boxPass(tmp, px, w, h, r, horizontal = false)
    }
    val out = android.graphics.Bitmap.createBitmap(w, h, android.graphics.Bitmap.Config.ARGB_8888)
    out.setPixels(px, 0, w, 0, 0, w, h)
    return out.asImageBitmap()
}

private fun boxPass(from: IntArray, to: IntArray, w: Int, h: Int, r: Int, horizontal: Boolean) {
    val lines = if (horizontal) h else w; val length = if (horizontal) w else h
    val window = 2 * r + 1
    for (line in 0 until lines) {
        fun at(i: Int): Int { val k = i.coerceIn(0, length - 1); return if (horizontal) from[line * w + k] else from[k * w + line] }
        var a = 0; var rr = 0; var g = 0; var b = 0
        for (i in -r..r) { val c = at(i); a += c ushr 24; rr += (c shr 16) and 255; g += (c shr 8) and 255; b += c and 255 }
        for (i in 0 until length) {
            val v = ((a / window) shl 24) or ((rr / window) shl 16) or ((g / window) shl 8) or (b / window)
            if (horizontal) to[line * w + i] = v else to[i * w + line] = v
            val out = at(i - r); val inn = at(i + r + 1)
            a += (inn ushr 24) - (out ushr 24); rr += ((inn shr 16) and 255) - ((out shr 16) and 255)
            g += ((inn shr 8) and 255) - ((out shr 8) and 255); b += (inn and 255) - (out and 255)
        }
    }
}
