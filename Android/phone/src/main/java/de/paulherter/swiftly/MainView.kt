package de.paulherter.swiftly

import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.layout
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.support.snows
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import dev.chrisbanes.haze.hazeSource
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPresentation
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPresentationRoot
import de.paulherter.swiftly.design.parts.SwiftlyZoomPick
import de.paulherter.swiftly.design.parts.SwiftlyZoomScope
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.navigationBars
import de.paulherter.swiftly.design.parts.LaunchTabs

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
 * The stacks and their motion are `PageStack`.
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
        app.seerrStartLoad(this)
        app.downloads.accountSet(app.accountId())
        app.serverNameLoad()
        app.postConnect()
        // Remote control: buttons in the dashboard, and other devices see this session to take over.
        app.rk.remoteControlStart().await()
    }
    DownloadsCatchUp(app)
    RequestsFollowServer(app)
    // "Continue watching here": every five seconds while the app is in front. It looks for a session
    // that did not exist before, and that should not wait ten seconds.
    @Suppress("DEPRECATION")
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            while (true) { app.offeringsFetch(); kotlinx.coroutines.delay(5000) }
        }
    }
    // One stack per section; `pfade[b.rawValue]` in `MainView`. A title opened by a tap on a tile grows out of it and back takes it
    // home (iOS `titleCover` with the zoom transition); everything opened from there slides.
    val run = rememberCoroutineScope()
    val zoomPick = remember { SwiftlyZoomPick() }
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val stacks = remember { Region.entries.associateWith { PageStackState(it.name, run, zoomPick, stateHolder, calm) } }
    // **Profil and Merkliste are places, not levels** (iOS `PlaceSheet`): a large sheet from below with its own stack; what they
    // open pushes inside the sheet, and the X, a drag down or back on its first page closes the whole place. A title from a tile in
    // there grows over the whole window, the sheet included: `cover` stands above it.
    val cover = remember { PageStackState("cover", run, zoomPick, stateHolder, calm, rooted = false) }
    val place = remember { PageStackState("place", run, zoomPick, stateHolder, calm).also { it.over = cover } }
    androidx.compose.runtime.SideEffect { (stacks.values + cover + place).forEach { it.reduce = calm } }
    var placeOpen by remember { mutableStateOf(false) }
    /** Everything opened goes at once, without a motion: the app stands on Start again. */
    fun home() { stacks.values.forEach { it.clear() }; cover.clear(); placeOpen = false; section = Region.Start }
    // On tap in the profile picker a still of the page flies away; underneath, stack and section
    // jump back here without animation, invisible meanwhile (`AccountSwitchTransition.back`).
    val backState = remember { AccountSwitchTransition.back }
    LaunchedEffect(AccountSwitchTransition.back) {
        if (AccountSwitchTransition.back != backState && AccountSwitchTransition.waits) home()
    }
    val stack = stacks.getValue(section)
    val top = stack.pages
    /** `sectionMetric`: the content grows from 0.995 to 1 on a section switch. */
    val sectionMetric = remember { Animatable(1f) }
    val pictureContext = androidx.compose.ui.platform.LocalContext.current
    // Wide window: the sidebar stands where the phone's bottom bar does, so the strips above the bar need no room.
    val wide = rememberWide(app)
    var stillTimes by remember { mutableIntStateOf(0) }
    val select: (Region) -> Unit = { b ->
        if (b == section) {
            // Apple's rule (iOS `retap`): pushed pages go first; at the root the page scrolls to the top, and Search opens its keyboard.
            if (stack.pages.isNotEmpty()) stack.popToRoot()
            else { stillTimes++; if (b == Region.Search) app.search.anotherTime++ }
        }
        else {
            section = b
            run.launch {
                // Hard cut, then a touch of growth. A crossfade let the background shine through both pages
                // (iOS, `sectionSwitch`).
                sectionMetric.snapTo(Motion.SectionMetric)
                sectionMetric.animateTo(1f, Motion.sectionSwitch())
            }
        }
    }

    var sidebarMark by remember { mutableStateOf<SidebarMark?>(null) }
    val open: (Destination) -> Unit = { z ->
        // The tap was on the page in front: its tiles registered under its place (`LocalSwiftlyZoomLevel`).
        val host = if (cover.pages.isNotEmpty()) cover else if (placeOpen) place else stack
        val picked = zoomPick.take(host.level(host.top))
        if (picked != null) prefetchHeroPicture(app, pictureContext, z)
        val from = picked?.takeIf { it.id == z.id && z.type in ZoomTitleTypes }
        // The watchlist is an area of the wide window (iOS `Region.watchlist`), a place sheet only on the phone.
        if (wide && z.type == "Merkliste") select(Region.Watchlist)
        else if (host === stack && z.type in PlaceTypes) { place.begin(z); placeOpen = true }
        else if (host === place && from != null) cover.push(z, from)
        else host.push(z, from)
    }
    // A bookmark in the sidebar: its title grows out of the row's cover on top of the area that is open, and the row stays marked
    // while that page is open.
    val openBookmark: (Destination) -> Unit = { z ->
        val from = zoomPick.take()?.takeIf { it.id == z.id }
        if (z.type == "Merkliste") open(z)
        else if (stack.top.let { !it.fromSidebar || it.target?.id != z.id }) {
            if (from != null) prefetchHeroPicture(app, pictureContext, z)
            sidebarMark = SidebarMark(z.id, section, top.size + 1)
            stack.push(z, from, fromSidebar = true)
        }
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
    de.paulherter.swiftly.share.Share.LinkWatcher(app, open)
    if (!app.isTv) {
        androidx.compose.runtime.SideEffect {
            app.looks.goHomeAction = { home() }
        }
        LaunchedEffect(app.support.source.value) { app.looks.syncSupporter() }
        // Only while Start is the page in view with nothing opened above it (`GiftFlow.pagesAboveStart` on Apple).
        de.paulherter.swiftly.support.LooksWatcher(app, startBare = section == Region.Start && top.isEmpty() && app.homeStands.value)
        de.paulherter.swiftly.support.LookToneAnimator(app)
    }
    de.paulherter.swiftly.support.SupportPromptWatcher(app,
        ask = { de.paulherter.swiftly.support.supportSheetShow(app) },
        thanks = { de.paulherter.swiftly.support.supportThanksShow(app, open) })
    // The player has its own activity (picture-in-picture); a request starts it.
    val context = androidx.compose.ui.platform.LocalContext.current
    val play = app.play.value
    // Each request starts the player exactly once. Without `playHandOver`, a rebuilt main
    // activity started it again with the same request, and closing resumed the episode. See
    // `SwiftlyApplication.playHandOver`.
    LaunchedEffect(ByIdentity(play)) {
        if (!app.playSlot.handOver(play)) return@LaunchedEffect
        // The content behind steps back as the player comes in; a handover has its own motion and leaves it where it is.
        SwiftlyPlayerPresentation.shared.setOpen(Handoff.arrival == null)
        context.startActivity(android.content.Intent(context, PlayerActivity::class.java), playerStartOptions(context))
    }

    // Whatever path ended the player, the content stands at rest again once the app is back in front.
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) { SwiftlyPlayerPresentation.playerLeaves() }
    }

    // Debug builds only: a page requested by launch extras (`DebugOpen`), taken once.
    LaunchedEffect(Unit) {
        // Kept for the first seconds: the screen may be rebuilt once after the session check.
        val want = DebugOpen.pending?.takeIf { System.currentTimeMillis() - it.since < 25000 } ?: return@LaunchedEffect
        val (region, pages) = want.target()
        section = region
        stacks.getValue(region).set(pages)
        when (want.page) {
            "watchlist" -> open(Destination("merkliste", "Merkliste", "Merkliste"))
            "profile" -> open(Destination("profil", "Profil", "Profil"))
            "settings", "playback-settings", "appearance", "home-settings" -> if (wide) { stacks.getValue(region).clear(); open(Destination("profil", "Profil", "Profil")) }
            "selection-sheet" -> { kotlinx.coroutines.delay(1500)
                app.sheet.value = SheetRequest(translated("Sortieren"), Choices.sortings, "name") {} }
            "player" -> { kotlinx.coroutines.delay(1500); app.play.value = PlayRequest(want.itemId, null) }
            "support" -> { kotlinx.coroutines.delay(1500); de.paulherter.swiftly.support.supportSheetShow(app) }
            "support-hint" -> app.support.noticeOpen.value = true
        }
    }

    // **A row heading on the home page opens its library** (`StartRail.libraryJump`) in the row's
    // order, at the top of the area. The order is set as if picked on the page, so it stays.
    val libraryJump: (String, String) -> Unit = { art, sorting ->
        app.libraries.getOrPut(art) { LibraryState(art, app.store) }.also { state -> run.launch { state.adopt(app.rk); state.sortingSet(sorting) } }
        val b = if (art == "tvshows") Region.Series else Region.Movies
        stacks.getValue(b).clear()
        if (b != section) select(b)
    }

    val downloadsAn = app.settings.downloadsAn
    // Live TV: the tab exists only when the core finds Live TV on the server.
    var liveStore by remember { mutableStateOf<LiveStore?>(null) }
    LaunchedEffect(app.accountId()) { liveStore = withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
    val liveOn = liveStore?.tabs?.contains(de.paulherter.swiftly.rustcore.AppTab.LIVE_TV) == true
    // Not before the core has told the tabs: an empty list at start is "unknown", not "no Live TV" (the debug open `-e page live` stayed on Home).
    LaunchedEffect(liveOn) { if (!liveOn && section == Region.LiveTv && liveStore?.tabs?.isNotEmpty() == true) select(Region.Start) }
    LaunchedEffect(wide, section) { if (!wide && (section == Region.Requests || section == Region.Watchlist)) select(Region.Start) }
    // Seerr refused the sign-in, or the admin switched requests off: the sidebar has no such row any more.
    // Not before the start has read what is stored: a restored section would leave for nothing.
    val requestsThere = app.seerrConnected.value || app.serverName.value == null
    LaunchedEffect(requestsThere, section) { if (!requestsThere && section == Region.Requests) select(Region.Start) }
    // The window lost its Downloads entry while standing in the section: back to Start.
    val downloadsThere = downloadsHasEntry(wide, downloadsAn, app.settings.downloadButtonShow, liveOn)
    LaunchedEffect(downloadsThere) { if (!downloadsThere && section == Region.Downloads) select(Region.Start) }

    val barRoom = if (wide) 0.dp else Theme.stripHeight
    // The page margin follows the same switch as `LocalWide` (see `Theme.edgeSpacing`).
    if (Theme.windowWide.value != wide) Theme.windowWide.value = wide
    CompositionLocalProvider(LocalWide provides wide, LocalSectionSelect provides select, LocalTabStillTimes provides stillTimes,
                              LocalSectionMetric provides sectionMetric, LocalProgressShow provides app.settings.progress,
                              LocalTileActions provides remember(app, open) { TileActions(app, open) },
                              de.paulherter.swiftly.design.parts.LocalSwiftlyTileShowsProgress provides app.settings.progress,
                              de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook provides rememberPlayerMenuLook(),
                              de.paulherter.swiftly.LocalDownloadsMoved provides
                                  (if (downloadsAn && liveOn) app.downloads.entries.value.count { it.state == "laedt" || it.state == "wartet" } else 0)) {
        SwiftlyPlayerPresentationRoot {
        SwiftlyZoomScope(zoomPick) {
        Row(Modifier.fillMaxSize().background(Theme.reason)) {
        // The place (the profile) rises over the whole window, the sidebar included (iOS: the cover sits above the split).
        var sidebarPx by remember { mutableIntStateOf(0) }
        if (wide) PadSidebar(app, section, away = placeOpen, marked = sidebarMark?.takeIf { it.section == section }?.id, liveOn = liveOn, select = select, open = openBookmark,
            modifier = Modifier.onSizeChanged { sidebarPx = it.width })
        Box(Modifier.weight(1f).fillMaxHeight().background(Theme.reason)) {
            // Every page beside the sidebar carries the window's top row, the pushed ones too.
            CompositionLocalProvider(LocalPushedTop provides if (wide) PushedTop(app, { select(Region.Search) }, open) else null) {
                PageStack(stack, takesBack = !placeOpen) { page ->
                    if (page.target == null) InitialPage(app, section, open, select, libraryJump, liveOn)
                    else StackSubpage(app, stack, page, open)
                }
            }
            // Sheets from below cover the whole window, the sidebar included: their box reaches left over it.
            val overSidebar = if (!wide) Modifier.fillMaxSize() else Modifier.fillMaxSize().layout { measurable, constraints ->
                val wideWidth = constraints.maxWidth + sidebarPx
                val placed = measurable.measure(constraints.copy(minWidth = wideWidth, maxWidth = wideWidth))
                layout(constraints.maxWidth, placed.height) { placed.place(-sidebarPx, 0) }
            }
            Box(overSidebar) {
            PlaceSheet(placeOpen, close = { placeOpen = false }, onGone = { place.clear() }) {
                PageStack(place, takesBack = placeOpen && cover.pages.isEmpty()) { page ->
                    val first = page === place.root
                    val shut = { placeOpen = false }
                    // The place is no area: it never snows there.
                    CompositionLocalProvider(de.paulherter.swiftly.support.LocalSeasonSnow provides false,
                                             LocalPlaceClose provides if (first) shut else null, LocalPlaceDeepClose provides if (first) null else shut) {
                        if (!first) StackSubpage(app, place, page, open)
                        else page.target?.let { Subpage(app, it, open, shut) }
                    }
                }
            }
            if (cover.shows) PageStack(cover) { page -> StackSubpage(app, cover, page, open) }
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
            // Over the profile, which covers the sidebar, the card belongs to the whole window and dims all of it.
            if (play == null) Box(if (placeOpen || cover.shows) overSidebar else Modifier.fillMaxSize()) { SheetStatus(app) }
            // Try-on bar while a look is only previewed and no sheet is open.
            if (play == null && app.looks.previewing.value && app.sheet.value == null) de.paulherter.swiftly.support.LookPreviewBar(app,
                Modifier.align(Alignment.BottomCenter).padding(bottom = (if (top.isEmpty()) barRoom else 0.dp) + 12.dp))
            // "Where to continue watching?": the card grows out of the badge, over the whole window.
            if (play == null) Box(overSidebar) { TakeoverStatus(app) }
            // The playback of another device: its state is asked while the capsule stands; the sheet is pulled up from it.
            RemoteLivePoll(app)
            if (play == null) Box(overSidebar) { RemoteSheet(app) }
            // What the tile menu and the pages report.
            if (play == null) HintStrip(app.message.value, Modifier.align(Alignment.BottomCenter)
                .padding(bottom = if (top.isEmpty()) barRoom else 0.dp)) { app.message.value = null }
        }
        }
        }
        }
    }
}

/** Kinds that open as a place sheet. */
private val PlaceTypes = setOf("Profil", "Merkliste")
/** Kinds that open as a title page (the routing in `Subpage`), so a tap on their tile zooms. */
private val ZoomTitleTypes = setOf("Movie", "Series", "Episode", "BoxSet", "Playlist", "Video", "MusicVideo", "Trailer", "Season", "Seerrtitel")
/**
 * Bottom room a root page keeps free under its scroll content, so its last line ends above the tab bar's veil
 * (`Theme.scrollRoom` of `TabPage`). Zero on deeper pages, which have no bar.
 */
val LocalTabRoom = androidx.compose.runtime.compositionLocalOf { 0.dp }

/** What stands on the bar itself, not in the scroll content: the strip, the navigation-bar inset, 12 and the mini player. Zero on deeper pages. */
val LocalBarRoom = androidx.compose.runtime.compositionLocalOf { 0.dp }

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
        val miniRoom = if (miniOn) ElsewhereMiniRoom else 0.dp
        CompositionLocalProvider(LocalTabRoom provides (if (wide) 24.dp + miniRoom
                                     else de.paulherter.swiftly.design.parts.SwiftlyTabTheme.scrollRoom(navInset.value, miniRoom.value).dp),
                                 LocalBarRoom provides (if (wide) 24.dp else de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight + navInset + 12.dp) + miniRoom,
                                 // Winter snows on Start, Filme, Serien, Live TV and Anfragen only.
                                 de.paulherter.swiftly.support.LocalSeasonSnow provides section.snows,
                                 LocalFloatingLayer provides floating, LocalPageEntrance provides if (section == Region.Start) null else 1,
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
                de.paulherter.swiftly.support.SnowFront(app)
            }
            val barPlace = Modifier.align(Alignment.BottomCenter)
            if (!wide) LaunchTabs { Bar(section, app.settings.downloadsAn, liveOn,
                   app.downloads.entries.value.count { it.state == "laedt" || it.state == "wartet" }, select, barPlace) }
            // What plays on another device: the capsule rises from under the bar and stands above it.
            ElsewhereMiniPlace(app, miniOn, if (wide) navInset + 12.dp else de.paulherter.swiftly.design.parts.SwiftlyTabBarStripHeight + navInset,
                               Modifier.align(Alignment.BottomCenter), wide)
            // What a page floats over the bar (the search field), drawn after it.
            Box(Modifier.fillMaxSize()) { floating.content?.invoke(this) }
        }
    }
}


/** An opened page of [stack]; its way back is the stack's. Opened from the sidebar it shows none (iOS `swiftlyBackHidden`). */
@Composable
private fun StackSubpage(app: SwiftlyApplication, stack: PageStackState, page: StackPage, open: (Destination) -> Unit) {
    val target = page.target ?: return
    CompositionLocalProvider(LocalBackHidden provides page.fromSidebar) { Subpage(app, target, open) { stack.back(page) } }
}

/** The routing rule from `targetPlace`: series to series page, episode to its season, person to person page, otherwise title page. */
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
        in de.paulherter.swiftly.share.Share.pages -> de.paulherter.swiftly.share.Share.Page(app, target.type, open, back)
        "Lizenzen" -> LicensesPage(open, back, app)
        "Lizenz" -> LicenseScreen(target, back, app)
        "Lizenzangebot" -> LicenseOfferingPage(back)
        "Seerrtitel" -> SeerrDetailPage(app, target, open, back)
        "SeerrAnfragen" -> SeerrRequestsPage(app, open, back)
        "Anfrage" -> RequestDetailPage(app, target, back)
        "Verwaltung" -> ManagementHubPage(app, open, back)
        "Verwaltungsmeldung" -> AdminIssuePage(app, target, back)
        "Serverprotokolle" -> ServerLogsPage(app, back)
        "Genrewahl" -> GenreSelectionPage(app, back)
        "Bibliothekswahl" -> LibrarySelectionPage(app, back)
        "Bibliothekenschalter" -> LibraryTogglesPage(app, back)
        "LiveProgramm" -> LiveGuidePage(app, open, back)
        "LiveSender" -> LiveChannelPage(app, target, back)
        "LiveSenderBearbeiten" -> LiveEditPage(app, back)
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
    val items = Region.entries.filter { (it != Region.Downloads || downloadsHasEntry(wide = false, downloads, mayLoad = downloads, liveOn)) && (it != Region.LiveTv || liveOn)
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
