package de.paulherter.swiftly

import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.layout
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.ui.draw.clip
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.foundation.selection.selectable
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.future.await
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import dev.chrisbanes.haze.hazeSource
import de.paulherter.swiftly.design.parts.SwiftlyMiniTheme
import de.paulherter.swiftly.design.parts.SwiftlyZoomDestination
import de.paulherter.swiftly.design.parts.SwiftlyZoomPick
import de.paulherter.swiftly.design.parts.SwiftlyZoomScope
import de.paulherter.swiftly.design.parts.SwiftlyZoomSlot
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.navigationBars

/** Mirrors `Region` in `Sources/Shared/Style.swift`: Downloads only when enabled. */
enum class Region(val title: String, val symbol: Glyph) {
    Start("Start", Glyph.TabHome),
    Movies("Filme", Glyph.TabMovies),
    Series("Serien", Glyph.TabSeries),
    Downloads("Downloads", Glyph.TabDownloads),
    /** Only where the server has Live TV (the core says: `LiveStore.available`); before Search, as on iPhone. */
    LiveTv("Live TV", Glyph.PlayTv),
    Search("Suche", Glyph.TabSearch),
    /** The wide layout's own area for the Seerr requests (iOS `Region.requests`): a row in the sidebar, never in the phone's bar. */
    Requests("Anfragen (Bereich)", Glyph.SparkleSearch),
    /** The bookmarks as an area of the wide layout (iOS `Region.watchlist`): the sidebar's heading opens it, no row is marked. */
    Watchlist("Merkliste", Glyph.Bookmark),
}

/**
 * A place in a section's stack, like `NavigationLink(value: Item)` on iOS. Only a person carries
 * `role` and `origin`: "Woody in Toy Story" shows before anything is loaded.
 */
data class Destination(val id: String, val name: String, val type: String, val role: String? = null, val origin: String? = null,
                       /** Set for a person of a Seerr cast tile: the TMDB id; the person has no library entry (`id` is `tmdb:N`). */
                       val tmdb: Int? = null, /** The TMDB portrait of such a person. */ val image: String? = null,
                       /** `ServerAufnahme` after a refused sign-in: the user name the core kept; the form starts with it. */ val user: String? = null)

/**
 * Mirrors `MainView` in `Sources/Shared/MainView.swift`: one stack per section.
 *
 * The motion is `NavigationStack`'s, not Android's: the new page slides in from the right, the old
 * one recedes by a third to the left and darkens. The back gesture drags the page with the finger;
 * `PredictiveBackHandler` is Android's counterpart to `SwipeBack`. Only the top page and, during
 * a motion, the one below are drawn; both keep their identity via `key` when they swap places.
 *
 * The bar belongs to the root page and moves with it; on iOS `sectionBar()` hangs there, not
 * on deeper pages.
 */
@Composable
fun MainScreen(app: SwiftlyApplication) {
    var section by rememberSaveable { mutableStateOf(Region.Start) }
    // Each section keeps its state (scroll position) on switching.
    val stateHolder = rememberSaveableStateHolder()
    // Right on arrival, not only in the library, where it let the header grow in afterwards.
    LaunchedEffect(Unit) {
        app.sessionCheck()
        app.seerrLoad()
        app.downloads.accountSet(app.accountId())
        app.serverNameLoad()
        app.postConnect()
        // Remote control: buttons in the dashboard, and other devices see this session to take over.
        app.rk.remoteControlStart().await()
    }
    // "Continue watching here": every five seconds while the app is in front. It looks for a session
    // that did not exist before, and that should not wait ten seconds.
    @Suppress("DEPRECATION")
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            while (true) { app.offeringsFetch(); kotlinx.coroutines.delay(5000) }
        }
    }
    // One stack per section; `pfade[b.rawValue]` in `MainView`.
    val stack = remember { mutableStateMapOf<Region, List<Destination>>() }
    // On tap in the profile picker a still of the page flies away; underneath, stack and section
    // jump back here without animation, invisible meanwhile (`AccountSwitchTransition.back`).
    val backState = remember { AccountSwitchTransition.back }
    LaunchedEffect(AccountSwitchTransition.back) {
        if (AccountSwitchTransition.back != backState && AccountSwitchTransition.waits) { stack.clear(); section = Region.Start }
    }
    val top = stack[section].orEmpty()
    val run = rememberCoroutineScope()
    /** How far the top page is out to the right: 0 is at rest, 1 is gone. */
    val push = remember { Animatable(0f) }
    /** `sectionMetric`: the content grows from 0.995 to 1 on a section switch. */
    val sectionMetric = remember { Animatable(1f) }
    val moved by remember { derivedStateOf { push.value > 0f } }

    // The routing rule from `targetPlace` is in `Unterseite`.
    //
    // A new job does not discard a tap. If a motion is still running, it is set to its target and
    // awaited, so a second tap or back in the middle of a switch takes effect instead of being
    // dropped silently.
    val ongoing = remember { arrayOfNulls<Job>(1) }
    fun job(block: suspend () -> Unit) {
        val before = ongoing[0]
        ongoing[0] = run.launch {
            if (before?.isActive == true) { push.snapTo(push.targetValue); before.join() }
            block()
        }
    }
    fun remove() { stack[section] = stack[section].orEmpty().dropLast(1) }
    // **Titles grow out of their tile** (iOS `titleCover` with the zoom transition): a title opened by a tap on a tile is pushed
    // without the slide and drawn as the zoom destination of that tile; back shrinks it into the tile again. Everything opened
    // from there slides as before. `zoomed` keys a stack place ("section/depth") to the tile it came from.
    val zoomPick = remember { SwiftlyZoomPick() }
    val zoomed = remember { mutableStateMapOf<String, SwiftlyZoomSlot>() }
    var zoomClosing by remember { mutableStateOf<String?>(null) }
    /** Android's predictive back on a zoomed page: the page shrinks a little with the finger before it flies home. */
    val zoomBack = remember { Animatable(1f) }
    fun placeKey(depth: Int) = "${section.name}/$depth"
    fun zoomOf(depth: Int, target: Destination?): SwiftlyZoomSlot? =
        zoomed[placeKey(depth)]?.takeIf { target != null && it.id == target.id }
    // **Profil and Merkliste are places, not levels** (iOS `PlaceSheet`): a large sheet from below with its own stack; what they
    // open pushes inside the sheet, and the X, a drag down or back on its first page closes the whole place.
    val pictureContext = androidx.compose.ui.platform.LocalContext.current
    val placeStack = remember { androidx.compose.runtime.mutableStateListOf<Destination>() }
    var placeOpen by remember { mutableStateOf(false) }
    val placeBack: () -> Unit = { if (placeStack.size > 1) placeStack.removeAt(placeStack.lastIndex) else placeOpen = false }
    // Wide window: the sidebar stands where the phone's bottom bar does, so the strips above the bar need no room.
    val wide = rememberWide(app)
    val select: (Region) -> Unit = { b ->
        if (b == section) {
            stack[b] = emptyList()
            zoomed.keys.removeAll { it.startsWith("${b.name}/") }
            // The second tap on Search opens the keyboard.
            if (b == Region.Search) app.search.anotherTime++
        }
        else {
            section = b
            run.launch {
                push.snapTo(0f)
                // Hard cut, then a touch of growth. A crossfade let the background shine through both pages
                // (iOS, `sectionSwitch`).
                sectionMetric.snapTo(Motion.SectionMetric)
                sectionMetric.animateTo(1f, Motion.sectionSwitch())
            }
        }
    }

    var sidebarMark by remember { mutableStateOf<SidebarMark?>(null) }
    val open: (Destination) -> Unit = { z ->
        // The tap was on the top page: its tiles registered under its place (`LocalSwiftlyZoomLevel`).
        val from = zoomPick.take(placeKey(stack[section].orEmpty().size))
        if (from != null) prefetchHeroPicture(app, pictureContext, z)
        // The watchlist is an area of the wide window (iOS `Region.watchlist`), a place sheet only on the phone.
        if (wide && z.type == "Merkliste") select(Region.Watchlist)
        else if (placeOpen) placeStack.add(z)
        else if (z.type in PlaceTypes) { placeStack.clear(); placeStack.add(z); placeOpen = true }
        else if (from != null && from.id == z.id && z.type in ZoomTitleTypes) job {
            push.snapTo(0f)
            val list = stack[section].orEmpty() + z
            zoomed[placeKey(list.size)] = from
            stack[section] = list
        } else job {
            // First push it out, then insert, in the same frame; otherwise the page flashes.
            push.snapTo(1f)
            stack[section] = stack[section].orEmpty() + z
            push.animateTo(0f, Motion.page())
        }
    }
    // A bookmark in the sidebar: its title opens on top of the area that is open and the row stays marked while that page is open.
    val openBookmark: (Destination) -> Unit = { z ->
        if (z.type != "Merkliste") sidebarMark = SidebarMark(z.id, section, top.size + 1)
        open(z)
    }
    LaunchedEffect(top.size, section) {
        val m = sidebarMark ?: return@LaunchedEffect
        if (section != m.section) sidebarMark = null
        else if (top.size >= m.depth) m.armed = true
        else if (m.armed) sidebarMark = null
    }
    // Debug builds only (`testOpen`): a page opened cold, once.
    LaunchedEffect(app.debugOpen.value) { app.debugOpen.value?.let { app.debugOpen.value = null; open(it) } }
    // "Support Swiftly": the thanks sheet leads to the icon picker through this; the ask and the
    // thanks appear when due (`SupportPromptWatcher`).
    androidx.compose.runtime.SideEffect { app.support.openPage = open }
    if (!app.isTv) {
        androidx.compose.runtime.SideEffect {
            app.looks.goHomeAction = { stack.clear(); placeOpen = false; section = Region.Start }
        }
        LaunchedEffect(app.support.source.value) { app.looks.syncSupporter() }
        // Only while Start is the page in view with nothing opened above it (`GiftFlow.pagesAboveStart` on Apple).
        de.paulherter.swiftly.support.LooksWatcher(app, startBare = section == Region.Start && top.isEmpty())
        de.paulherter.swiftly.support.LookToneAnimator(app)
    }
    de.paulherter.swiftly.support.SupportPromptWatcher(app,
        ask = { de.paulherter.swiftly.support.supportSheetShow(app) },
        thanks = { de.paulherter.swiftly.support.supportThanksShow(app, open) })
    val back: () -> Unit = {
        val depth = stack[section].orEmpty().size
        if (depth > 0 && zoomOf(depth, stack[section]?.lastOrNull()) != null) job {
            val key = placeKey(depth)
            try {
                zoomClosing = key
                run.launch { zoomBack.animateTo(1f, Motion.toss()) }
                kotlinx.coroutines.delay(ZoomCloseMillis)
            } finally { withContext(NonCancellable) { remove(); zoomed.remove(key); zoomClosing = null; zoomBack.snapTo(1f) } }
        } else if (depth > 0) job {
            // The way back also counts when cancelled, so the completion is in the finally block.
            try {
                // Build the page below first, then move, as when opening. Otherwise it was built in the first
                // frame of the motion and closing stalled right at the start.
                push.snapTo(0.0001f)
                androidx.compose.runtime.withFrameNanos { }
                androidx.compose.runtime.withFrameNanos { }
                push.animateTo(1f, Motion.back())
            }
            finally { withContext(NonCancellable) { remove(); push.snapTo(0f) } }
        }
    }
    PredictiveBackHandler(enabled = top.isNotEmpty()) { events ->
        ongoing[0]?.let { if (it.isActive) { push.snapTo(push.targetValue); it.join() } }
        if (zoomOf(top.size, top.lastOrNull()) != null) {
            try {
                events.collect { e -> zoomBack.snapTo(1f - ZoomBackShrink * e.progress) }
                back()
            } catch (e: CancellationException) {
                run.launch { zoomBack.animateTo(1f, Motion.toss()) }
                throw e
            }
            return@PredictiveBackHandler
        }
        // The finger's velocity, so releasing flies on instead of starting over.
        var tempo = 0f
        var recent = 0L
        var value = push.value
        try {
            events.collect { e ->
                val now = System.nanoTime()
                if (recent > 0) { val dt = (now - recent) / 1e9f; if (dt > 0f) tempo = (e.progress - value) / dt }
                recent = now
                value = e.progress
                push.snapTo(e.progress)
            }
            // A little overshoot is fine, but a very fast fling shot far beyond.
            push.animateTo(1f, Motion.toss(), initialVelocity = tempo.coerceIn(0f, 6f))
            remove()
            push.snapTo(0f)
        } catch (e: CancellationException) {
            // Released before it was enough: the page glides back at its speed.
            val backTempo = tempo.coerceIn(-6f, 0f)
            run.launch { push.animateTo(0f, Motion.toss(), initialVelocity = backTempo) }
            throw e
        }
    }
    // The player has its own activity (picture-in-picture); a request starts it.
    val context = androidx.compose.ui.platform.LocalContext.current
    val play = app.play.value
    // Each request starts the player exactly once. Without `playHandOver`, a rebuilt main
    // activity started it again with the same request, and closing resumed the episode. See
    // `SwiftlyApplication.playHandOver`.
    LaunchedEffect(play) {
        if (play == null || play === app.playHandOver) return@LaunchedEffect
        app.playHandOver = play
        // From a handover without its own transition: the card lies above (`Uebergabe`).
        val on = if (Handoff.arrival != null) de.paulherter.swiftly.R.anim.hold else de.paulherter.swiftly.R.anim.player_enter
        context.startActivity(android.content.Intent(context, PlayerActivity::class.java),
            android.app.ActivityOptions.makeCustomAnimation(context, on, de.paulherter.swiftly.R.anim.hold).toBundle())
    }

    // Debug builds only: a page requested by launch extras (`DebugOpen`), taken once.
    LaunchedEffect(Unit) {
        // Kept for the first seconds: the screen may be rebuilt once after the session check.
        val want = DebugOpen.pending?.takeIf { System.currentTimeMillis() - it.since < 25000 } ?: return@LaunchedEffect
        val (region, pages) = want.target()
        section = region
        stack[region] = pages
        when (want.page) {
            "watchlist" -> open(Destination("merkliste", "Merkliste", "Merkliste"))
            "profile" -> open(Destination("profil", "Profil", "Profil"))
            "settings", "playback-settings", "appearance", "home-settings" -> if (wide) { stack[region] = emptyList(); open(Destination("profil", "Profil", "Profil")) }
            "selection-sheet" -> { kotlinx.coroutines.delay(1500)
                app.sheet.value = SheetRequest(translated("Sortieren"), Choices.sortings, "name") {} }
            "player" -> { kotlinx.coroutines.delay(1500); app.play.value = PlayRequest(want.itemId, null) }
        }
    }

    // **A row heading on the home page opens its library** (`StartRail.libraryJump`) in the row's
    // order, at the top of the area. The order is set as if picked on the page, so it stays.
    val libraryJump: (String, String) -> Unit = { art, sorting ->
        app.libraries.getOrPut(art) { LibraryState(art, app.store) }.also { state -> run.launch { state.adopt(app.rk); state.sortingSet(sorting) } }
        val b = if (art == "tvshows") Region.Series else Region.Movies
        stack[b] = emptyList()
        if (b != section) select(b)
    }

    // Disabled while standing in the section: back to Start.
    val downloadsAn = app.settings.downloadsAn
    // Live TV: the tab exists only when the core finds Live TV on the server.
    var liveStore by remember { mutableStateOf<LiveStore?>(null) }
    LaunchedEffect(app.accountId()) { liveStore = withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
    val liveOn = liveStore?.tabs?.contains(de.paulherter.swiftly.rustcore.AppTab.LIVE_TV) == true
    // Not before the core has told the tabs: an empty list at start is "unknown", not "no Live TV" (the debug open `-e page live` stayed on Home).
    LaunchedEffect(liveOn) { if (!liveOn && section == Region.LiveTv && liveStore?.tabs?.isNotEmpty() == true) select(Region.Start) }
    LaunchedEffect(wide, section) { if (!wide && (section == Region.Requests || section == Region.Watchlist)) select(Region.Start) }
    LaunchedEffect(downloadsAn, liveOn) { if ((!downloadsAn || liveOn) && section == Region.Downloads) select(Region.Start) }

    var tileMenu by remember { mutableStateOf<TileMenuRequest?>(null) }
    val barRoom = if (wide) 0.dp else Theme.stripHeight
    // The page margin follows the same switch as `LocalWide` (see `Theme.edgeSpacing`).
    if (Theme.windowWide.value != wide) Theme.windowWide.value = wide
    CompositionLocalProvider(LocalWide provides wide, LocalSectionSelect provides select,
                              LocalSectionMetric provides sectionMetric, LocalProgressShow provides app.settings.progress,
                              LocalTileMenu provides { w: TileMenuRequest -> tileMenu = w },
                              LocalTileActions provides remember(app, open) { TileActions(app, open) },
                              de.paulherter.swiftly.design.parts.LocalSwiftlyTileShowsProgress provides app.settings.progress,
                              de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook provides rememberPlayerMenuLook(),
                              de.paulherter.swiftly.LocalDownloadsMoved provides
                                  (if (downloadsAn && liveOn) app.downloads.entries.value.count { it.state == "laedt" || it.state == "wartet" } else 0),
                              LocalLoadingPulse provides LoadingPulse()) {
        SwiftlyZoomScope(zoomPick) {
        Row(Modifier.fillMaxSize().background(Theme.reason)) {
        // The place (the profile) rises over the whole window, the sidebar included (iOS: the cover sits above the split).
        var sidebarPx by remember { mutableIntStateOf(0) }
        if (wide) PadSidebar(app, section, away = placeOpen, marked = sidebarMark?.takeIf { it.section == section }?.id, liveOn = liveOn, select = select, open = openBookmark,
            modifier = Modifier.onSizeChanged { sidebarPx = it.width })
        Box(Modifier.weight(1f).fillMaxHeight().background(Theme.reason)) {
            // A zoomed page keeps the page below drawn: it grows out of a tile there and flies back into it.
            val topZoomed = zoomOf(top.size, top.lastOrNull()) != null
            val since = if ((moved || topZoomed) && top.isNotEmpty()) top.size - 1 else top.size
            for (depth in since..top.size) {
                val target = top.getOrNull(depth - 1)
                key(section, depth, target?.id) {
                    val isTop = depth == top.size
                    val zoom = zoomOf(depth, target)
                    if (zoom != null) {
                        val shown = if (zoomClosing == placeKey(depth)) null else zoom
                        SwiftlyZoomDestination(shown, Modifier.fillMaxSize().graphicsLayer {
                            val s = if (isTop) zoomBack.value else 1f; scaleX = s; scaleY = s
                            // Under a page that slides in on top, it recedes like any page below.
                            translationX = if (isTop) push.value * size.width else -0.25f * (1f - push.value) * size.width
                        }, onPullDismiss = if (isTop) back else null) {
                            Box(Modifier.fillMaxSize().background(Theme.reason)) {
                                stateHolder.SaveableStateProvider("${section.name}/$depth/${target?.id.orEmpty()}") {
                                    CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyZoomLevel provides placeKey(depth)) {
                                        SidebarSubpage(app, target!!, depth, sidebarMark, section, open, back)
                                    }
                                }
                            }
                        }
                    } else {
                    Box(Modifier.fillMaxSize()
                        .graphicsLayer {
                            translationX = if (isTop) push.value * size.width
                                           else if (topZoomed) 0f else -0.25f * (1f - push.value) * size.width
                        }
                        .background(Theme.reason)) {
                        // The page under a zooming title: only its content recedes with the flight, as under the system zoom (it settles at
                        // about 0.94 of its size and grows back as the title flies home); ground, header, tab row and profile stay.
                        val recede = remember(isTop, topZoomed) { { if (!isTop && topZoomed) ZoomRecede * zoomPick.progress.coerceIn(0f, 1f) else 0f } }
                        CompositionLocalProvider(de.paulherter.swiftly.LocalPageRecede provides recede) {
                        stateHolder.SaveableStateProvider("${section.name}/$depth/${target?.id.orEmpty()}") {
                            CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyZoomLevel provides placeKey(depth)) {
                                if (target == null) InitialPage(app, section, open, select, libraryJump, liveOn)
                                else SidebarSubpage(app, target, depth, sidebarMark, section, open, back)
                            }
                        }
                        }
                        // The page below darkens while the top one covers it.
                        if (!isTop && !topZoomed) Box(Modifier.matchParentSize().graphicsLayer { alpha = 1f - push.value }
                            .background(Color.Black.copy(alpha = 0.15f)))
                    }
                    }
                }
            }
            // Sheets from below cover the whole window, the sidebar included: their box reaches left over it.
            val overSidebar = if (!wide) Modifier.fillMaxSize() else Modifier.fillMaxSize().layout { measurable, constraints ->
                val wideWidth = constraints.maxWidth + sidebarPx
                val placed = measurable.measure(constraints.copy(minWidth = wideWidth, maxWidth = wideWidth))
                layout(constraints.maxWidth, placed.height) { placed.place(-sidebarPx, 0) }
            }
            Box(overSidebar) {
            PlaceSheet(placeOpen, close = { placeOpen = false }, onGone = { placeStack.clear() }, back = placeBack) {
                val calmPlace = de.paulherter.swiftly.shared.motionReduced()
                androidx.compose.animation.AnimatedContent(placeStack.toList(), label = "place",
                    transitionSpec = {
                        val deeper = targetState.size >= initialState.size
                        val spec = Motion.page<androidx.compose.ui.unit.IntOffset>()
                        Motion.orFade(calmPlace, androidx.compose.animation.slideInHorizontally(spec) { w -> if (deeper) w else -w / 4 } togetherWith
                            androidx.compose.animation.slideOutHorizontally(spec) { w -> if (deeper) -w / 4 else w })
                    }) { pages ->
                    pages.lastOrNull()?.let { page ->
                        stateHolder.SaveableStateProvider("place/${pages.size}/${page.id}") {
                            CompositionLocalProvider(LocalPlaceClose provides if (pages.size == 1) ({ placeOpen = false }) else null,
                                                     LocalPlaceDeepClose provides if (pages.size > 1) ({ placeOpen = false }) else null) {
                                Subpage(app, page, open, placeBack)
                            }
                        }
                    }
                }
            }
            }
            // Above everything, also above the bar: on iOS the sheet hangs behind `.sectionBar()`.
            // "Leave movie night · Rejoin" after closing the player (`SharedSheets`).
            // On a root page above the bar, otherwise at the edge like any hint.
            if (play == null) ReturnPathStrip(app, if (top.isEmpty()) barRoom + 12.dp else 34.dp)
            // A group message: the same strip as on every page; in the player it shows there.
            if (play == null) HintStrip(app.sharedError.value, Modifier.align(Alignment.BottomCenter)
                .padding(bottom = if (top.isEmpty()) barRoom else 0.dp)) { app.sharedError.value = null }
            // While the player runs, the sheet belongs to it. The one host of every card from below (filter, more, download, request,
            // season): on a tablet it is the area beside the sidebar, so the card is capped, centred there and only that area dims
            // (iOS `SheetModifier`: a host next to a sidebar keeps its card in its own area, `SheetWindowGap.side` is zero).
            if (play == null) SheetStatus(app)
            // Try-on bar while a look is only previewed and no sheet is open.
            if (play == null && app.looks.previewing.value && app.sheet.value == null) de.paulherter.swiftly.support.LookPreviewBar(app,
                Modifier.align(Alignment.BottomCenter).padding(bottom = (if (top.isEmpty()) barRoom else 0.dp) + 12.dp))
            // "Where to continue watching?": the card grows out of the badge.
            if (play == null) TakeoverStatus(app)
            // The playback of another device: its state is asked while the capsule stands; the sheet is pulled up from it.
            RemoteLivePoll(app)
            if (play == null) Box(overSidebar) { RemoteSheet(app) }
            // The tile menu above everything (`TileMenu`), and what it reports.
            if (play == null) TileMenuStatus(app, tileMenu, open) { tileMenu = null }
            if (play == null) HintStrip(app.message.value, Modifier.align(Alignment.BottomCenter)
                .padding(bottom = if (top.isEmpty()) barRoom else 0.dp)) { app.message.value = null }
        }
        }
        }
    }
}

/** Kinds that open as a place sheet. */
private val PlaceTypes = setOf("Profil", "Merkliste")
/** Kinds that open as a title page (the routing in `Subpage`), so a tap on their tile zooms. */
private val ZoomTitleTypes = setOf("Movie", "Series", "Episode", "BoxSet", "Playlist", "Video", "MusicVideo", "Trailer", "Season")
/** How long the page takes to fly home before it leaves the stack: the zoom spring (response 0.5, damping 0.9) has settled. */
private const val ZoomCloseMillis = 520L
/** How far the page shrinks under the predictive back gesture (Android's own back preview scales by about a tenth). */
private const val ZoomBackShrink = 0.1f
/** How far the page under a zoomed title shrinks (iOS system zoom, measured on the recording: about 6 %). */
private const val ZoomRecede = 0.06f

/**
 * Bottom room a root page keeps free under its scroll content: the tab bar's strip, the navigation-bar inset and 12
 * (`contentMargins(.bottom, stripHeight + 12)` of `TabPage`). Zero on deeper pages, which have no bar.
 */
val LocalTabRoom = androidx.compose.runtime.compositionLocalOf { 0.dp }

/**
 * A tab's root page. As on iOS the content runs to the bottom edge and the tab bar stands over it on the edge veil
 * (blur and tone, no line): the page is the bar's haze source.
 */
@Composable
private fun InitialPage(app: SwiftlyApplication, section: Region, open: (Destination) -> Unit, select: (Region) -> Unit,
                        libraryJump: (String, String) -> Unit, liveOn: Boolean) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val haze = dev.chrisbanes.haze.rememberHazeState()
    de.paulherter.swiftly.design.parts.SwiftlyRegisterPageHaze(haze)
    val navInset = androidx.compose.foundation.layout.WindowInsets.navigationBars
        .asPaddingValues().calculateBottomPadding()
    val floating = androidx.compose.runtime.remember { FloatingLayer() }
    Box(Modifier.fillMaxSize()) {
        val miniOn = app.offerings.value.isNotEmpty() && section != Region.Search
        val wide = LocalWide.current
        CompositionLocalProvider(LocalTabRoom provides (if (wide) 24.dp else de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight + navInset + 12.dp) +
                                     (if (miniOn) ElsewhereMiniRoom else 0.dp),
                                 LocalFloatingLayer provides floating,
                                 de.paulherter.swiftly.design.parts.LocalSwiftlyHaze provides haze) {
            // The ground is part of the bar's blur source: without it the blurred copy is transparent between the rows and the
            // sharp rows read through the bar's veil (see `HeaderAndContent`).
            Box(Modifier.fillMaxSize().hazeSource(haze).background(Theme.reason)) {
                when (section) {
                    Region.Start -> StartPage(app, open, libraryJump, toDownloads = { select(Region.Downloads) }, toLive = { select(Region.LiveTv) })
                    Region.Movies -> LibraryPage(app, "movies", translated("Filme"),
                                                     offeredFilters(listOf("alle", "angefangen", "merkliste", "ungesehen"), app.settings.watchlist), open)
                    // For series "unwatched" helps little; the same list as on iOS.
                    Region.Series -> LibraryPage(app, "tvshows", translated("Serien"),
                                                      offeredFilters(listOf("alle", "angefangen", "merkliste"), app.settings.watchlist), open)
                    Region.Downloads -> DownloadsPage(app, open)
                    Region.LiveTv -> LiveTvPage(app, open) { openPlayerInLiveMode(context) }
                    Region.Search -> SuchPage(app, open)
                    Region.Requests -> RequestsPlace(app, open)
                    Region.Watchlist -> WatchlistPage(app, open, back = { select(Region.Start) })
                }
            }
            if (!wide) Bar(section, app.settings.downloadsAn, liveOn,
                   app.downloads.entries.value.count { it.state == "laedt" || it.state == "wartet" }, select,
                   Modifier.align(Alignment.BottomCenter))
            // What plays on another device: the capsule rises from under the bar and stands above it.
            ElsewhereMiniPlace(app, miniOn, if (wide) navInset + 12.dp else de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight + navInset,
                               Modifier.align(Alignment.BottomCenter), wide)
            // What a page floats over the bar (the search field), drawn after it.
            Box(Modifier.fillMaxSize()) { floating.content?.invoke(this) }
        }
    }
}


/** The routing rule from `targetPlace`: series to series page, episode to its season, person to person page, otherwise title page. */
@Composable
private fun SidebarSubpage(app: SwiftlyApplication, target: Destination, depth: Int, mark: SidebarMark?, section: Region,
                           open: (Destination) -> Unit, back: () -> Unit) {
    val hidden = mark != null && mark.section == section && mark.depth == depth && mark.id == target.id
    CompositionLocalProvider(LocalBackHidden provides hidden) { Subpage(app, target, open, back) }
}

@Composable
internal fun Subpage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    when (KernRules.pageType(target.type)) {
        "Series", "Episode" -> SeriesPage(app, target, open, back)
        "Person" -> PersonPage(app, target, open, back)
        "Profil" -> ProfilePage(app, open, back)
        "Merkliste" -> WatchlistPage(app, open, back)
        // Another account on the connected server: the shared sign-in flow opened on the server in use with its kind (iOS `KontoView`
        // `ServerRoute(preset: serverURL, kind:)`): Jellyfin through the core's add-account flow, Plex at plex.tv, Emby its own page.
        "WeiteresKonto" -> AddServerFlow(app, ServerKind.from(app.kind()), app.activeServer(), back)
        // `role` carries the kind of a known server (the plus on its card); without it the picker comes first.
        "ServerAufnahme" -> AddServerFlow(app, target.role?.let { ServerKind.from(it) }, target.id.takeIf { it != "serveraufnahme" }, back, presetUser = target.user)
        "Genre" -> GenrePage(app, target, open, back)
        // A collection: with a section from the title menu, without from search or watchlist.
        "BoxSet" -> CollectionPage(app, target, open, back)
        "Playlist" -> PlaylistPage(app, target, open, back)
        "QuickConnect" -> QuickConnectPage(app, back)
        "Wiedergabeeinstellungen" -> PlaybackSettingsPage(app, back, open)
        "Untertitelaussehen" -> SubtitleLookPage(app, back)
        "Darstellung" -> PresentationPage(app, open, back)
        "Aussehen" -> PresentationPage(app, open, back, tiles = true)
        "Konto" -> KontoPage(app, open, back)
        "Einstellungen" -> SettingsPage(app, open, back)
        "Downloadeinstellungen" -> DownloadSettingsPage(app, back, open)
        // The download list pushed from the profile: where Downloads lives while Live TV has the tab's slot.
        "Downloadliste" -> DownloadsPage(app, open, back)
        "Seerr" -> SeerrSettingsPage(app, back)
        "EigeneKoepfe" -> OwnHeadersPage(app, back)
        "Hilfe" -> HelpPage(app, open, back)
        "Fehler" -> ReportPage(app, back)
        "Lizenzen" -> LicensesPage(open, back, app)
        "Lizenz" -> LicenseScreen(target, back, app)
        "Lizenzangebot" -> LicenseOfferingPage(back)
        "Seerrtitel" -> SeerrDetailPage(app, target, open, back)
        "SeerrAnfragen" -> SeerrRequestsPage(app, open, back)
        "Anfrage" -> RequestDetailPage(app, target, back)
        "Verwaltung" -> ManagementHubPage(app, open, back)
        "Genrewahl" -> GenreSelectionPage(app, back)
        "Bibliothekswahl" -> LibrarySelectionPage(app, back)
        "Bibliothekenschalter" -> LibraryTogglesPage(app, back)
        "Downloadserie" -> DownloadSeriesPage(app, target, back)
        else -> TitlePage(app, target, open, back)
    }
}

/** The phone's tab bar: `SwiftlyTabBar(.bottom)` with the app's accent and ground, the glyphs outline at rest, filled when selected. */
@Composable
private fun Bar(active: Region, downloads: Boolean, liveOn: Boolean, runningCount: Int, select: (Region) -> Unit, modifier: Modifier = Modifier) {
    // Downloads only when the feature is on; left of Search, which stays at the far right.
    // With Live TV the narrow bar would hold six tabs: Downloads moves into the profile (the count on the profile picture) and the bar keeps five
    // (iOS `Region.visibleOnes`, the core's `AppTabs`: Live TV takes the Downloads slot).
    val items = Region.entries.filter { (it != Region.Downloads || (downloads && !liveOn)) && (it != Region.LiveTv || liveOn)
        && it != Region.Requests && it != Region.Watchlist }.map { b ->
        val on = b == active
        de.paulherter.swiftly.design.parts.SwiftlyTabItem(
            id = b, title = translated(b.title),
            glyph = { Symbol(b.symbol, 24.dp, color = androidx.compose.material3.LocalContentColor.current, filled = on) },
            badge = if (b == Region.Downloads) runningCount else 0,
            identifier = "tab-${b.name}")
    }
    de.paulherter.swiftly.design.parts.SwiftlyTabBar(
        de.paulherter.swiftly.design.parts.SwiftlyTabBarMode.Bottom, items, active, modifier,
        look = de.paulherter.swiftly.design.parts.SwiftlyTabLook(accent = Theme.accent, ground = Theme.reason),
        select = select)
}
