// Twin of `LaunchWhoScreen` and `WhoWatchesCover` in Sources/Shared/WhoWatchesCover.swift: "Wer schaut?" at a cold start. On the
// phone a calm full screen over Start: the question, the server's people as big round pictures two a line (`SwiftlySwitcher(Stage)`)
// and a glass pill to never be asked again; more than one server: one page per server with dots. On the tablet a full screen that
// comes from below with the pictures as a grid (`Screen`). Model-free: people and words in, taps out.
//
// A press: the question, the button and the other people leave on the sheet's exit spring while the picked circle flies to the
// header's profile circle as one element on one spring, then hands over to it; Start's parts follow on `LaunchTiming`
// (`LaunchEntrance`). Reduce Motion: a plain cross-fade, nothing travels.
package de.paulherter.swiftly.design.parts

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlin.math.max

/** One server's people; `name` is shown as it is. */
class SwiftlyWhoWatchesServer(val id: String, val name: String, val people: List<SwiftlySwitcherPerson>)

/** Room above the question and above the people, and around the pager (iOS `SwiftlyPartSpacing.WhoWatches.coverGap`). */
private val coverGap = SwiftlyTokens.Spacing.headerTop
/** The pager's dots: one per server, the shown one in full strength. */
private const val dotSize = 7
private const val dotShown = 0.9f
private const val dotIdle = 0.3f
/** The tablet's column: wider than a form, so three big pictures stand side by side. */
private const val coverWidthShare = 1.6f
/** A full-screen way runs to within a fraction of a pixel, never a visible last step. */
private const val riseRestShare = 0.0005f

/** The picked circle in flight: its picture and where it starts and ends (window, px). */
private class PickFlight(val name: String, val picture: Painter?, val image: String?, val from: Rect, val to: Rect)

/**
 * The phone's picker.
 *
 * @param current the server its first page shows; without it the first one.
 * @param stop the quiet button ("Nicht mehr fragen"); [leave] is its action.
 * @param picture the ground's blurred wall (`LaunchGroundImage`), [ground] the plain colour under it, [glow] the look's glow.
 * @param pick the person pressed; called at the press, the switch runs behind the flight.
 * @param gone the picker's parts have left and Start is up: take it out of the tree, no second fade.
 */
@Composable
fun SwiftlyWhoWatchesStage(
    servers: List<SwiftlyWhoWatchesServer>, current: String?, title: String, stop: String, picture: ImageBitmap, ground: Color,
    modifier: Modifier = Modifier,
    glow: @Composable BoxScope.() -> Unit = {},
    pick: (String) -> Unit, leave: () -> Unit, gone: () -> Unit,
) {
    val reduce = LocalReduceMotion.current
    val goneNow by rememberUpdatedState(gone)
    var stage by remember { mutableStateOf(ColdStartStage.Entering) }
    // The first frame is the plain ground (the launch screen's colour); the rest comes in from here.
    var entered by remember { mutableStateOf(false) }
    var picked by remember { mutableStateOf<String?>(null) }
    var flying by remember { mutableStateOf<PickFlight?>(null) }
    // One value for place and size: 0 at the tile, 1 on the header's circle.
    val flight = remember { Animatable(0f) }
    val faces = remember { HashMap<String, Rect>() }
    val pager = rememberPagerState(initialPage = max(0, servers.indexOfFirst { it.id == current })) { servers.size }
    val haze = rememberHazeState()
    LaunchedEffect(Unit) {
        entered = true
        stage = stage.after(ColdStartStage.Event.Entered)
    }
    LaunchedEffect(picked) {
        if (picked == null) return@LaunchedEffect
        if (flying != null) {
            // The account switch builds Start anew in the frame of the tap: the timeline starts once that frame is out.
            withFrameNanos { }
            LaunchEntrance.playStart()
            delay((LaunchTiming.flightStart * 1000).toLong())
            flight.animateTo(1f, LaunchTiming.flight())
            // At rest the header's own picture takes over in the same frame.
            LaunchEntrance.handOver()
            flying = null
        } else {
            LaunchEntrance.release(LaunchTiming.plainRelease)
            delay((LaunchTiming.reducedLeave * 1000).toLong())
        }
        stage = stage.after(ColdStartStage.Event.Gone)
        goneNow()
    }

    fun choose(key: String) {
        // One choice; a second press during the flow changes nothing.
        if (picked != null || !stage.takesChoice) return
        stage = stage.after(ColdStartStage.Event.Chose)
        val person = servers.firstNotNullOfOrNull { s -> s.people.firstOrNull { it.id == key } }
        val from = faces[key] ?: Rect.Zero
        val to = LaunchEntrance.headerProfile
        // Without a place to fly to, or under Reduce Motion, the picker fades as a whole.
        if (!reduce && person != null && from.width > 0 && to.width > 0)
            flying = PickFlight(person.name, person.picture, person.image, from, to)
        picked = key
        pick(key)
    }

    val out = picked != null
    // While it asks, nothing under the picker takes a touch.
    Box(modifier.fillMaxSize().then(if (out) Modifier else Modifier.pointerInput(Unit) { detectTapGestures { } })) {
        LaunchGround(picture, ground, entered, out, Modifier.hazeSource(haze), glow)
        CompositionLocalProvider(LocalSwiftlyHaze provides haze) {
            StageColumn(
                Modifier.fillMaxSize().safeDrawingPadding(),
                head = {
                    Column(Modifier.pickerPart(entered, out, LaunchTiming.enterTitleDelay).fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                        BasicText(
                            title, Modifier.semantics { heading() },
                            style = partText(SwiftlyTokens.TypeScale.titleLarge).copy(color = SwiftlyTokens.Colors.textPrimary.color),
                        )
                        SwiftlyCrossfade(
                            servers.getOrNull(pager.currentPage)?.name.orEmpty(),
                            Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp).padding(horizontal = SwiftlyTokens.Spacing.page.dp),
                            label = "server", role = SwiftlyMotion.Role.Quick,
                        ) { name ->
                            BasicText(
                                name, style = partText(SwiftlyTokens.TypeScale.captionDefault).copy(color = SwiftlyTokens.Colors.textTertiary.color),
                                maxLines = 1, overflow = TextOverflow.MiddleEllipsis,
                            )
                        }
                    }
                },
                people = {
                    val scroll = rememberScrollState()
                    // The flying picture carries the person; without a flight the picked person fades with the rest.
                    Box(
                        Modifier.pickerPart(entered, out && flying == null && stage == ColdStartStage.Leaving, LaunchTiming.enterPeopleDelay, scales = true)
                            .fillMaxWidth().padding(top = coverGap.dp).swiftlySheetListFade(scroll)
                            .verticalScroll(scroll, enabled = scroll.maxValue > 0),
                        contentAlignment = Alignment.TopCenter,
                    ) {
                        People(servers, pager, picked, flying != null, out, { id, frame -> faces[id] = frame }, ::choose)
                    }
                },
                foot = {
                    Box(
                        Modifier.pickerPart(entered, out, LaunchTiming.enterButtonDelay).fillMaxWidth().padding(bottom = SwiftlyTokens.Spacing.valueGap.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        SwiftlyGlassTextButton(stop, onClick = { if (stage.takesChoice) leave() })
                    }
                },
            )
        }
        flying?.let { ProfileFlight(it) { flight.value } }
    }
}

/**
 * One part of the picker: it comes in from nothing after [delay] on the standard spring (the people also grow from 0.96 on the sheet
 * spring), and leaves with the choice on the sheet's exit spring.
 */
@Composable
private fun Modifier.pickerPart(entered: Boolean, out: Boolean, delay: Double, scales: Boolean = false): Modifier {
    val fade = launchValue(entered, motion(SwiftlyMotion.Role.Standard), delay, cuts = true)
    val grow = launchValue(entered, motion(SwiftlyMotion.Role.Sheet), delay, cuts = true)
    val gone = launchValue(out, motion(SwiftlyMotion.Role.Sheet, exit = true), LaunchTiming.leave)
    return graphicsLayer {
        alpha = fade.value.coerceIn(0f, 1f) * (1f - gone.value.coerceIn(0f, 1f))
        if (scales) {
            val scale = LaunchTiming.enterScale + (1f - LaunchTiming.enterScale) * grow.value
            scaleX = scale
            scaleY = scale
        }
    }
}

/**
 * The question and the people sit in the middle of the room above the button: equal room over and under them, so one person is not
 * lost at the top. Too many people for a small phone: they scroll, and the button stays reachable below.
 */
@Composable
private fun StageColumn(modifier: Modifier, head: @Composable () -> Unit, people: @Composable () -> Unit, foot: @Composable () -> Unit) {
    Layout(listOf(head, people, foot), modifier) { (heads, crowd, feet), constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val top = coverGap.dp.roundToPx()
        val bottom = SwiftlyTokens.Spacing.xl.dp.roundToPx()
        val question = heads.first().measure(loose)
        val button = feet.first().measure(loose)
        val room = constraints.maxHeight - question.height - button.height
        val faces = crowd.first().measure(loose.copy(maxHeight = max(0, room - top - bottom)))
        val above = max(top, (room - faces.height) / 2)
        layout(constraints.maxWidth, constraints.maxHeight) {
            question.place((constraints.maxWidth - question.width) / 2, above)
            faces.place((constraints.maxWidth - faces.width) / 2, above + question.height)
            button.place((constraints.maxWidth - button.width) / 2, constraints.maxHeight - button.height)
        }
    }
}

/** The people of the one server, or a page per server with the dots under them. */
@Composable
private fun People(
    servers: List<SwiftlyWhoWatchesServer>, pager: PagerState, picked: String?, flies: Boolean, out: Boolean,
    frame: (String, Rect) -> Unit, choose: (String) -> Unit,
) {
    @Composable
    fun Crowd(server: SwiftlyWhoWatchesServer) =
        SwiftlySwitcher(SwiftlySwitcherMode.Stage, server.people, chosen = picked, flies = flies, avatarFrame = frame, pick = choose)

    if (servers.size <= 1) {
        servers.firstOrNull()?.let { Crowd(it) }
        return
    }
    // The tallest server's grid, so the dots do not jump when the page changes.
    val tallest = stageHeight(servers.maxOf { it.people.size })
    Box(Modifier.fillMaxWidth().height(tallest + (coverGap * 2).dp)) {
        HorizontalPager(pager, Modifier.fillMaxSize(), userScrollEnabled = !out, verticalAlignment = Alignment.Top, key = { servers[it].id }) { page ->
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) { Crowd(servers[page]) }
        }
        val gone = launchValue(out, motion(SwiftlyMotion.Role.Sheet, exit = true), LaunchTiming.leave)
        ServerDots(servers, pager, enabled = !out, Modifier.align(Alignment.BottomCenter).graphicsLayer { alpha = 1f - gone.value.coerceIn(0f, 1f) })
    }
}

@Composable
private fun stageHeight(people: Int): Dp {
    val lines = (max(people, 1) + 1) / 2
    // The name grows with the system's text size, the picture does not.
    val name = SwiftlyTokens.TypeScale.labelFieldMedium.lineHeight * LocalDensity.current.fontScale
    val tile = SwiftlyTokens.Size.avatarStage + SwiftlyTokens.State.focusRing * 4 + SwiftlyTokens.Spacing.sm + name
    return (lines * tile + (lines - 1) * SwiftlyTokens.Spacing.xl).dp
}

@Composable
private fun ServerDots(servers: List<SwiftlyWhoWatchesServer>, pager: PagerState, enabled: Boolean, modifier: Modifier) {
    val run = rememberCoroutineScope()
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        servers.forEachIndexed { index, server ->
            val on = index == pager.currentPage
            val strength = launchValue(on, motion(SwiftlyMotion.Role.Quick))
            Box(
                Modifier
                    .clickable(remember { MutableInteractionSource() }, indication = null, enabled = enabled) { run.launch { pager.animateScrollToPage(index) } }
                    .semantics { contentDescription = server.name; selected = on }
                    .padding((SwiftlyTokens.Spacing.sm - 1).dp).size(dotSize.dp)
                    .graphicsLayer { alpha = dotIdle + (dotShown - dotIdle) * strength.value }
                    .background(SwiftlyTokens.Colors.textPrimary.color, CircleShape),
            )
        }
    }
}

/**
 * **The lead**: the tile's circle, one view, moved and shrunk to the header's circle by one progress value that one spring drives.
 * At 1 it stands exactly on the header's picture (same place, same size), so the hand-over changes nothing.
 */
@Composable
private fun ProfileFlight(flight: PickFlight, progress: () -> Float) {
    val size = with(LocalDensity.current) { flight.from.width.toDp() }
    SwiftlyAvatar(
        flight.name, size,
        Modifier.graphicsLayer {
            val p = progress()
            val scale = 1f + (flight.to.width / flight.from.width - 1f) * p
            scaleX = scale
            scaleY = scale
            translationX = flight.from.left + (flight.to.center.x - flight.from.center.x) * p
            translationY = flight.from.top + (flight.to.center.y - flight.from.center.y) * p
        },
        image = flight.image, picture = flight.picture,
    )
}

// MARK: Tablet

/**
 * The tablet's picker: the people of every account as round pictures under the title, on the app's own ground. [close] is the X at the
 * top trailing corner.
 */
@Composable
fun SwiftlyWhoWatchesCover(
    title: String, people: List<SwiftlySwitcherPerson>, ground: Color, modifier: Modifier = Modifier,
    glow: @Composable BoxScope.() -> Unit = {}, close: @Composable () -> Unit, pick: (String) -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxSize().background(ground).pointerInput(Unit) { detectTapGestures { } }) {
        val tall = maxHeight
        glow()
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = tall).safeDrawingPadding()
                .padding(horizontal = SwiftlyTokens.Spacing.page.dp),
            verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xl.dp, Alignment.CenterVertically),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            BasicText(
                title, Modifier.semantics { heading() },
                style = partText(SwiftlyTokens.TypeScale.titleLarge).copy(color = SwiftlyTokens.Colors.textPrimary.color),
            )
            SwiftlySwitcher(SwiftlySwitcherMode.Screen, people, Modifier.widthIn(max = (SwiftlyTokens.Size.formWidth * coverWidthShare).dp), pick = pick)
        }
        Box(
            Modifier.align(Alignment.TopEnd).safeDrawingPadding()
                .padding(top = SwiftlyTokens.Spacing.md.dp, end = SwiftlyTokens.Spacing.sm.dp).padding(SwiftlyTokens.Spacing.xs.dp),
        ) { close() }
    }
}

/**
 * The picker's full-screen layer over Start. [rises]: it comes from below and leaves downward (the tablet's cover); otherwise it stands
 * from the first frame and leaves by fading (the phone). Reduce Motion: both only fade. [gone] once it has left after [visible] went
 * out; it can be turned round midway.
 */
@Composable
fun SwiftlyLaunchLayer(visible: Boolean, rises: Boolean, gone: () -> Unit, content: @Composable () -> Unit) {
    val reduce = LocalReduceMotion.current
    val goneNow by rememberUpdatedState(gone)
    var arrived by remember { mutableStateOf(!rises) }
    LaunchedEffect(Unit) { arrived = true }
    val here = launchValue(
        visible && arrived,
        SwiftlyMotion.spec(SwiftlyMotion.Role.Sheet, exit = !visible, visibilityThreshold = riseRestShare),
    )
    LaunchedEffect(visible) {
        if (visible) return@LaunchedEffect
        snapshotFlow { here.value }.first { it <= 0f }
        goneNow()
    }
    Box(
        Modifier.fillMaxSize().graphicsLayer {
            if (rises && !reduce) translationY = (1f - here.value) * size.height
            else alpha = here.value.coerceIn(0f, 1f)
        },
    ) { content() }
}
