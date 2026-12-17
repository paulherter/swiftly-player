package de.paulherter.swiftly.tv

import de.paulherter.swiftly.shared.Glyph
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.drawscope.scale
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import android.widget.Toast
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.Lifecycle

/**
 * Mirrors tvOS `Region`: navigation at the top, not the bottom. A bar at the bottom edge would
 * be too far from where people look. Watchlist has its own section; there are no downloads on TV.
 */
/** tvOS `Region`: the same order (Live TV after Serien) and the same glyphs as the phone's bottom bar. The watchlist is no
 *  tab but the filled bookmark at the right of the bar. */
enum class TvSection(val title: String, val glyph: Glyph) {
    Start("Start", Glyph.TabHome), Movies("Filme", Glyph.TabMovies), Series("Serien", Glyph.TabSeries), Live("Live TV", Glyph.PlayTv),
    Watchlist("Merkliste", Glyph.BookmarkFilled), Search("Suche", Glyph.TabSearch)
}

/**
 * What the home screen already knows about a title when it is opened (tvOS passes the same
 * `Item` to `DetailView`, so its header is there in the first frame). The detail page only gets
 * the id otherwise and its header would start empty until `Kern.title`/`Kern.series` answers.
 * `details` is already cut the way the target page shows the line (movie: year · runtime,
 * series: year only), so nothing jumps when the full data arrives.
 */
data class TvPreOff(val title: String, val details: String?, val rating: Double?, val sharing: String?,
                   val description: String?, val backdrop: String?)

/** Process-wide, small: the last handover per id. Read only until the full data is there. */
object TvHandoff {
    private val preOff = HashMap<String, TvPreOff>()
    fun remember(id: String, v: TvPreOff) { preOff[id] = v }
    fun of(id: String): TvPreOff? = preOff[id]
}

/** Reporter of the page currently drawn, see `TvBackdropReport`. */
val LocalBackdropReport = compositionLocalOf<(String?) -> Unit> { {} }

/**
 * A page reports its backdrop to `TvMain`, which draws it below the page stack.
 * `ready = false`: nothing reliable yet, `TvMain` keeps what is shown.
 */
@Composable
fun TvBackdropReport(image: String?, ready: Boolean = true) {
    val report = LocalBackdropReport.current
    LaunchedEffect(image, ready, report) { if (ready) report(image) }
}

/** Subpages that do not use the shared backdrop (counterpart of `TvSubpage`). Person and
 *  Seerr title draw their own (rotating banner, foreign URLs) on an opaque background. */
private val withoutSharedBackdrop = setOf("Person", "Genre", "BoxSet", "Playlist", "Profil", "WeiteresKonto", "ServerAufnahme",
    "Wiedergabeeinstellungen", "Untertitelaussehen", "Darstellung", "Einstellungen", "Seerr", "Verwaltung", "Seerrtitel", "Genrewahl", "Merkliste")

private fun pagesKey(b: TvSection, depth: Int, id: String?) = "${b.name}/$depth/${id.orEmpty()}"

/** How far the top bar reaches; pages start below it. */
val headerBottom = TvTheme.edgeTop + TvTheme.stripHeight + 12.dp

/**
 * Mirrors tvOS `MainView`. One stack per section; sections switch by cross-fade only (sliding
 * past each other looked like a bug). Subpages appear without a push. Back goes up one level, not
 * out of the app: first the panel, then the stack, then to Start.
 *
 * The jump from Start to a subpage has no animation, on purpose. tvOS disables the push animation
 * of its `NavigationStack` for exactly this change (`MainView.stack`); here
 * `key(b, depth, target?.id)` does the same by swapping the old page for `TvSubpage` without a
 * transition. It still looks smooth because backdrop and header facts are pixel-identical on both
 * pages (`HeaderInfo` in `TvStart.kt`, `TvDetailHeader` in `TvTitle.kt`). What is new fades in
 * in the target page itself (`inFade` in `TvDetail`/`TvSeries`), not in this router: button
 * row and rows come 300 ms after appearing, the header is there immediately.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TvMain(app: SwiftlyApplication) {
    var section by rememberSaveable { mutableStateOf(TvSection.Start) }
    TvLiveSetup(app)
    val stack = remember { mutableStateMapOf<TvSection, List<Destination>>() }
    // Account switch: under the freeze frame, stack and section jump back without animation.
    val backState = remember { de.paulherter.swiftly.AccountSwitchTransition.back }
    LaunchedEffect(de.paulherter.swiftly.AccountSwitchTransition.back) {
        if (de.paulherter.swiftly.AccountSwitchTransition.back != backState && de.paulherter.swiftly.AccountSwitchTransition.waits) {
            stack.clear(); section = TvSection.Start
        }
    }
    val stateHolder = rememberSaveableStateHolder()
    val context = LocalContext.current
    // "Zeig mir meine Startseite" after the thanks; a purchase or key changes what may be worn.
    SideEffect { app.looks.goHomeAction = { stack.clear(); section = TvSection.Start } }
    LaunchedEffect(app.support.source.value) { app.looks.syncSupporter() }
    // Switched off while open, the watchlist must not stay on screen without its tab.
    LaunchedEffect(app.settings.watchlist) {
        if (!app.settings.watchlist && section == TvSection.Watchlist) section = TvSection.Start
    }

    LaunchedEffect(Unit) {
        app.sessionCheck()
        app.seerrLoad()
        app.serverNameLoad()
        app.postConnect()
        app.rk.remoteControlStart().await()
    }
    // "Continue here": taken from the phone (`MainScreen`, `Takeover.kt`). tvOS shows the badge on
    // every root page. Every five seconds while the app is in front; `offeringsFetch()` stays
    // silent during playback.
    @Suppress("DEPRECATION")
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) { app.offeringsFetch(); delay(5000) }
        }
    }
    val play = app.play.value
    // The player cross-fades, 0.3 s, as on tvOS and on the phone (`player_enter`/`player_exit`, see
    // `PlayerActivity.kt`). `playHandOver` as in `MainScreen`: a request starts the player
    // exactly once, even if the activity is rebuilt.
    LaunchedEffect(play) {
        if (play == null || play === app.playHandOver) return@LaunchedEffect
        app.playHandOver = play
        FocusRemember.playerStarted()
        // From a handover without its own fade: the card lies on top (`Uebergabe`).
        val on = if (de.paulherter.swiftly.Handoff.arrival != null) de.paulherter.swiftly.R.anim.hold else de.paulherter.swiftly.R.anim.player_enter
        context.startActivity(Intent(context, PlayerActivity::class.java),
            android.app.ActivityOptions.makeCustomAnimation(context, on, de.paulherter.swiftly.R.anim.hold).toBundle())
    }
    // After the player, focus returns to the tile, episode or button playback was started from
    // (as on tvOS), whether the player ends via Back or on its own.
    LaunchedEffect(play == null) {
        if (play == null) { delay(TvTheme.focusDeadline); FocusRemember.playerTo() }
    }

    // Reported backdrops per page (`pagesKey`), see `TvBackdropsLayer`.
    val backdrops = remember { mutableStateMapOf<String, String?>() }
    val open: (Destination) -> Unit = { z -> stack[section] = stack[section].orEmpty() + z }
    val back: () -> Unit = {
        val alt = stack[section].orEmpty()
        alt.lastOrNull()?.let { backdrops.remove(pagesKey(section, alt.size, it.id)) }
        stack[section] = alt.dropLast(1)
    }
    // Debug builds only (`testOpen`): a page opened cold, once.
    LaunchedEffect(app.debugOpen.value) { app.debugOpen.value?.let { app.debugOpen.value = null; open(it) } }
    val top = stack[section].orEmpty()

    // Watch Next (`TvContinueWatchingShelf`) returns here via "swiftly://titel/<id>", the same address
    // as tvOS Top Shelf, but through the intent instead of `onOpenURL`. Same rule as
    // `continueWatchingAsking` for "Continue watching" on Start (`StartPage.kt`): with a resume point,
    // play directly, otherwise open the title page. Name and type are not known here yet, hence one
    // dedicated request instead of the helper function.
    LaunchedEffect(app.deepLink.value) {
        val address = app.deepLink.value ?: return@LaunchedEffect
        app.deepLink.value = null
        if (address.scheme != "swiftly" || address.host != "titel") return@LaunchedEffect
        // Only a Jellyfin id, like `PathPart.isId` in the package: no `..%2F` into the server address.
        val id = address.lastPathSegment?.takeIf { Regex("[A-Za-z0-9-]{1,64}").matches(it) } ?: return@LaunchedEffect
        section = TvSection.Start
        runCatching { titleRead(withContext(Dispatchers.IO) { app.rk.title(id).await() }) }.getOrNull()?.let { t ->
            if (t.planPresent) de.paulherter.swiftly.playDefault(app, id, t.resumeFrom) else open(Destination(id, t.name, t.type))
        }
    }

    // DEBUG only, for render shoots: launch extra `page` = movies | series | search | watchlist | profile | settings |
    // look | movie (or movie-detail) | series-detail | player (the last three with `pageId`). Release builds ignore it.
    LaunchedEffect(Unit) {
        if (!de.paulherter.swiftly.BuildConfig.DEBUG) return@LaunchedEffect
        val intent = (context as? android.app.Activity)?.intent ?: return@LaunchedEffect
        val page = intent.getStringExtra("page") ?: return@LaunchedEffect
        // The phone's extras (`itemId`, `page movie-detail`) work here too: the pruefers use one command line for both.
        val id = (intent.getStringExtra("pageId") ?: intent.getStringExtra("itemId")).orEmpty()
        de.paulherter.swiftly.AppLog.writeOut("[Debug] Seite $page $id")
        delay(2500)
        when (page) {
            "movies" -> section = TvSection.Movies
            "series" -> section = TvSection.Series
            "search" -> section = TvSection.Search
            "live" -> section = TvSection.Live
            "watchlist" -> section = TvSection.Watchlist
            "profile" -> open(Destination("profil", translated("Profil"), "Profil"))
            "settings" -> open(Destination("einstellungen", translated("Einstellungen"), "Einstellungen"))
            "look" -> open(Destination("untertitelaussehen", translated("Untertitelaussehen"), "Untertitelaussehen"))
            "support" -> app.support.tvPanel.value = de.paulherter.swiftly.support.TvSupportPanel.Ask
            "movie", "movie-detail" -> open(Destination(id, "", "Movie"))
            "series-detail" -> open(Destination(id, "", "Series"))
            // The debug sign-in by launch extras may still be running: ask again until the title answers.
            "player" -> for (attempt in 1..15) {
                val title = runCatching { titleRead(withContext(Dispatchers.IO) { app.rk.title(id).await() }) }
                    .onFailure { de.paulherter.swiftly.AppLog.writeOut("[Debug] Titel $id: ${it.message}") }.getOrNull()
                // Straight to the player (a title with several versions would ask first, which needs a tap).
                if (title != null) { app.play.value = de.paulherter.swiftly.PlayRequest(id, null); break }
                delay(1000)
            }
        }
    }

    /** Increments when a page sends the focus up to its own tab (tvOS `HeaderBar.tabFocus`). */
    var tabFocus by remember { mutableIntStateOf(0) }
    // Not while the live player is up: it answers Back itself (its sheet, its controls, then leaving).
    BackHandler(enabled = top.isEmpty() && section != TvSection.Start && !TvLiveHolder.playing) {
        // Live TV keeps Back while its own page holds the focus: what is open closes first (its own handlers), then the focus
        // goes up to the "Live TV" tab; the guide is never reset. From the tab bar Back goes to Start as everywhere.
        if (section == TvSection.Live && TvLiveHolder.pageHasFocus) tabFocus++ else section = TvSection.Start
    }
    BackHandler(enabled = top.isNotEmpty(), onBack = back)

    // The backdrop belongs to the stack, not to a page. On tvOS both pages hold the same URL when
    // opening (`HomeView.backdropsURL`), so nothing changes. Here every page used to build backdrop
    // and `TvImageReason` afresh: image briefly gone and faded in again, tint recalculated. Now the
    // page only reports its URL on top and it is drawn here, once. Start to detail with the same URL:
    // no rebuild, no fade. If the target page has not reported yet, the handover from Start counts,
    // otherwise the last shown image stays. A section change to a page without a backdrop still
    // fades out.
    val topTarget = top.lastOrNull()
    val topKey = pagesKey(section, top.size, topTarget?.id)
    val carriesBackdrop = if (topTarget == null) section == TvSection.Start else topTarget.type !in withoutSharedBackdrop
    val shown = remember { arrayOfNulls<String>(1) }
    val backdrop = when {
        !carriesBackdrop -> null
        backdrops.containsKey(topKey) -> backdrops[topKey]
        else -> topTarget?.let { TvHandoff.of(it.id)?.backdrop } ?: shown[0]
    }
    shown[0] = backdrop
    // Top bar and gradient: visible only at the root of a section, see the layer below.
    val content = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val bar = animateFloatAsState(if (top.isEmpty()) 1f else 0f,
        tween(TvTheme.barDuration, easing = TvTheme.barCurve), label = "kopfleiste")

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        TvBackdropsLayer(backdrop, shadow = carriesBackdrop)
        Crossfade(section, animationSpec = tween(250), label = "bereich") { b ->
            val target = stack[b].orEmpty().lastOrNull()
            val depth = stack[b].orEmpty().size
            key(b, depth, target?.id) {
                val key = pagesKey(b, depth, target?.id)
                val report = remember(key) { { url: String? -> backdrops[key] = url } }
                // Menu key or long OK on a tile: the tile menu as a panel (`tileMenuPanel`).
                CompositionLocalProvider(LocalBackdropReport provides report,
                    de.paulherter.swiftly.LocalProgressShow provides app.settings.progress,
                    de.paulherter.swiftly.LocalTileMenu provides { w -> de.paulherter.swiftly.tileMenuPanel(app, w, open) }) {
                stateHolder.SaveableStateProvider(key) {
                    if (target == null) {
                        Box(Modifier.fillMaxSize().focusRequester(content).focusGroup()) {
                            when (b) {
                                // Start draws no look glow at all (the extra glow must not be on Home).
                                TvSection.Start -> TvStartPage(app, open)
                                TvSection.Movies -> TvLibrary(app, "movies", de.paulherter.swiftly.offeredFilters(listOf("alle", "angefangen", "merkliste", "ungesehen"), app.settings.watchlist), open)
                                TvSection.Series -> TvLibrary(app, "tvshows", de.paulherter.swiftly.offeredFilters(listOf("alle", "angefangen", "merkliste"), app.settings.watchlist), open)
                                TvSection.Watchlist -> TvWatchlist(app, open)
                                TvSection.Search -> TvSearch(app, open)
                                TvSection.Live -> TvLiveHost()
                            }
                            // Mirrors `HeaderHistory` in `MainView`. Not on Start, where nothing scrolls under the bar
                            // any more (fixed hero zone); on the other root pages it does (the chip/filter row
                            // carries its own top spacing as part of the scrolling content, not as `contentPadding`).
                            // tvOS 1.1: only Filme and Serien, where the grid scrolls under the tabs, and only once it has
                            // moved (`LibraryScroll`); elsewhere a shade read as a bar of its own. Soft, 300 pt high.
                            // Also on Search (tvOS f45759b28), over the column of the hits only: the keyboard stays clear.
                            if (b == TvSection.Movies || b == TvSection.Series || b == TvSection.Search) {
                                val shade by animateFloatAsState(if (TvLibraryScroll.scrolled) 1f else 0f,
                                    tvTween(200, TvSpec.easeInOutCurve), label = "kopfschatten")
                                TvHeaderHistory(Modifier.align(Alignment.TopStart)
                                                    .padding(start = if (b == TvSection.Search) SearchLayout.historyLeft else 0.dp)
                                                    .graphicsLayer { alpha = bar.value * shade },
                                                soft = true)
                            }
                        }
                    } else {
                        TvSubpage(app, target, open, back)
                    }
                }
                }
            }
        }
        // The look's glow lies behind each page itself (`TvGlow`), never over it; the pages stay neutral black.
        TvScrimFollowsGlow(app)
        // The top bar is its own layer above the stack, not part of the root page. Mirrors
        // `MainView.barPresent` on tvOS: it fades out when a subpage opens and back in on return,
        // `.easeInOut(duration: 0.26)`. While it was part of the root page it vanished abruptly
        // when `key(b, depth, ...)` swapped the page.
        //
        // Hidden, it is not a focus target (like `.disabled(!barPresent)` on tvOS): `enter = Cancel`
        // lets no direction key in while it fades out or is invisible. At 0 it leaves the
        // composition entirely.
        if (bar.value > 0.001f || top.isEmpty()) {
            val barPresent = top.isEmpty()
            Box(Modifier.fillMaxWidth().graphicsLayer { alpha = bar.value }
                    .focusProperties { if (!barPresent) enter = { FocusRequester.Cancel } }.focusGroup()
                    .onPreviewKeyEvent { e ->
                        // Down from the bar finds the content even if the search finds nothing. Grids and lists of the
                        // root pages extend under the bar (content runs under the header), so their group does
                        // not start below the tab, and Compose dropped it as a target for "down": nothing
                        // happened on Movies, Series, Watchlist and Search. First the geometric search, else
                        // the first spot on the page.
                        if (e.type != KeyEventType.KeyDown || e.key != Key.DirectionDown) return@onPreviewKeyEvent false
                        // Live TV: Down lands on the guide cell (the chip row is reached with Up from the first row).
                        val grid = if (section == TvSection.Live) TvLiveHolder.grid else null
                        if (grid != null && runCatching { grid.requestFocus() }.isSuccess) return@onPreviewKeyEvent true
                        if (!focusManager.moveFocus(FocusDirection.Down)) runCatching { content.requestFocus() }
                        true
                    }) {
                HeaderBar(app, section, { section = it }, app.offerings.value, tabFocus) { open(Destination("profil", translated("Profil"), "Profil")) }
            }
        }
        TvLiveOverlay()
        // "Leave movie night · Rejoin" after the player closes.
        if (play == null) TvReturnPathStrip(app)
        // A group message: the same strip as on the pages; in the player, the player shows it.
        if (play == null) app.sharedError.value?.let {
            TvHintStrip(it, Modifier.align(Alignment.TopCenter).padding(top = 74.dp)) { app.sharedError.value = null }
        }
        // The shared hint line (`app.message`, set by shared code such as the tile menu when the server refuses a
        // change). The phone draws it in `MainView`; without this strip a refusal was silent on TV.
        if (play == null) app.message.value?.let {
            TvHintStrip(it, Modifier.align(Alignment.TopCenter).padding(top = 74.dp)) { app.message.value = null }
        }
        // While the player runs, the panel belongs to it.
        if (play == null) TvPanel(app)
        // "Wähl deinen Look": a full page; the buy page opens from it, so it lies below.
        if (play == null) TvLooksLayer(app)
        // "What's new" once after an update: a page of its own, above the looks it may open.
        if (play == null) TvWhatsNewLayer(app, startBare = section == TvSection.Start && top.isEmpty())
        // "Support Swiftly": the ask and the thanks as full panels.
        if (play == null) TvSupportLayer(app)
        // "Where to continue?" grows out of the badge.
        if (play == null) TvTakeoverStatus(app)
    }
}

/**
 * Mirrors tvOS `TVTakeoverSelection` with scrim (black 72 %) and
 * `.transition(.outPoint(BadgeOrigin.point))` in `MainView.swift`. The scrim fades, the
 * selection grows out of the badge (scale from 12 %, opacity faster than scale) and shrinks back
 * into it on close; same mechanics as `TakeoverStatus` on the phone, spring `Theme.spring`.
 * Points halved. Back closes; focus returns to the badge.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun TvTakeoverStatus(app: SwiftlyApplication) {
    val opened = app.takeoverSelection.value
    val remembered = remember { arrayOfNulls<de.paulherter.swiftly.TakeoverSelection>(1) }
    opened?.let { remembered[0] = it }
    val w = remembered[0] ?: return
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val on = remember { androidx.compose.animation.core.Animatable(0f) }
    LaunchedEffect(opened != null) {
        on.animateTo(if (opened != null) 1f else 0f,
            if (calm) de.paulherter.swiftly.shared.Motion.fadeReduced()
            else androidx.compose.animation.core.spring(dampingRatio = 0.9f, stiffness = 322f))
        if (opened == null) remembered[0] = null
    }
    LaunchedEffect(opened == null) { if (opened == null) { delay(TvTheme.focusDeadline); FocusRemember.reclaim() } }
    if (opened == null && on.value <= 0.001f) return
    val sharing = remember(w) { booleanArrayOf(false) }
    fun toward() {
        sharing[0] = true
        FocusRemember.backGive()
        if (app.takeoverSelection.value === w) app.takeoverSelection.value = null
    }
    BackHandler(enabled = opened != null) { toward() }
    val firstOne = remember(w) { FocusRequester() }
    var inside by remember(w) { mutableStateOf(false) }
    // Ask until the focus is inside: over the player, the closing settings sheet can still hold it for a moment.
    LaunchedEffect(w) {
        delay(TvTheme.focusDeadline)
        repeat(12) { if (inside) return@LaunchedEffect; runCatching { firstOne.requestFocus() }; delay(80) }
    }
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = on.value.coerceIn(0f, 1f) }.background(Color.Black.copy(alpha = 0.72f)))
        val frameRect = remember { arrayOf(androidx.compose.ui.geometry.Rect.Zero) }
        CompositionLocalProvider(LocalWithinPanel provides true) {
            Column(Modifier.align(Alignment.Center).padding(24.dp)
                    .onGloballyPositioned { frameRect[0] = it.boundsInRoot() }
                    .graphicsLayer {
                        val a = on.value
                        if (!calm && frameRect[0].width > 0 && w.provenance != androidx.compose.ui.geometry.Offset.Zero) {
                            val r = frameRect[0]
                            transformOrigin = androidx.compose.ui.graphics.TransformOrigin(
                                ((w.provenance.x - r.left) / r.width).coerceIn(-2f, 3f), ((w.provenance.y - r.top) / r.height).coerceIn(-2f, 3f))
                            val m = 0.12f + 0.88f * a
                            scaleX = m; scaleY = m
                        }
                        alpha = (a * 1.6f).coerceIn(0f, 1f)
                    }
                    .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup(),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(17.dp)) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    Text(translated("Wo weiterschauen?"), style = TvTheme.subpageTitle, color = Theme.font)
                    Text(translated("Auf dem anderen Gerät hört die Wiedergabe auf. Hier läuft sie an derselben Stelle weiter."),
                         style = TvTheme.small.copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center), color = Theme.fontQuiet)
                }
                Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
                    w.offerings.forEachIndexed { i, a ->
                        // Each row is a different device: cool, like the badge (`AbzeichenStil(otherDevice: true)`).
                        FocusArea(modifier = if (i == 0) Modifier.focusRequester(firstOne) else Modifier,
                                     magnifier = TvTheme.focusPillMagnifier, perform = { toward(); w.select(a) }) { focus ->
                            val front = if (focus) Theme.reason else Theme.accent
                            Row(Modifier.widthIn(max = 380.dp).fillMaxWidth().height(44.dp).clip(RoundedCornerShape(50))
                                    .background(Theme.reason).background(if (focus) TvTheme.focusWhite else Theme.accent.copy(alpha = 0.18f))
                                    .padding(horizontal = 14.dp),
                                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) {
                                    Symbol(takeoverCharacter(a.art), 14.dp, color = front, strength = Strength.Medium)
                                }
                                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                    Text(a.device ?: translated("Gerät"), style = TvTheme.button, color = front, maxLines = 1)
                                    Text(a.titleLine, style = TvTheme.small, color = front.copy(alpha = 0.75f), maxLines = 1,
                                         overflow = TextOverflow.Ellipsis)
                                }
                                Text(a.pointText, style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = front.copy(alpha = 0.75f))
                            }
                        }
                    }
                }
                // "Cancel" stays gray (`AbzeichenStil()`).
                FocusArea(magnifier = TvTheme.focusPillMagnifier, perform = { toward() }) { focus ->
                    Box(Modifier.height(TvTheme.buttonHeight).clip(RoundedCornerShape(50))
                            .background(if (focus) TvTheme.focusWhite else Theme.raised).padding(horizontal = 18.dp),
                        contentAlignment = Alignment.Center) {
                        Text(translated("Abbrechen"), style = TvTheme.button, color = if (focus) Theme.reason else Theme.font)
                    }
                }
            }
        }
    }
}

/**
 * Background, backdrop and header shadow for Start, movie and series pages: the layers each of
 * these pages used to carry itself (mirrors `imageReason`, `Backdrop`, `HeaderShadow` on tvOS).
 *
 * The old image stays until the new one is loaded (tvOS `switchImage`): `steht` changes only
 * when Coil has the new image in memory at the same size. Then `Backdrop` hits the cache, Coil
 * does not fade again (memory hits have no Coil cross-fade), and only the 300 ms fade of
 * `Backdrop` runs (400 ms ease in out, as `withAnimation(.easeInOut(duration: 0.4))` in tvOS `Backdrop`).
 */
@Composable
private fun TvBackdropsLayer(image: String?, shadow: Boolean) {
    val context = LocalContext.current
    val density = LocalDensity.current
    var stands by remember { mutableStateOf(image) }
    LaunchedEffect(image) {
        if (image != null && image != stands) {
            SingletonImageLoader.get(context).execute(ImageRequest.Builder(context).data(image)
                .size(with(density) { 590.dp.roundToPx() }, with(density) { 350.dp.roundToPx() }).build())
        }
        // A `null` counts only if it stays: on a page change the URL can be missing for a frame or two
        // until the new page has reported, which must not fade anything out. If a URL arrives
        // first, this effect is cancelled.
        if (image == null && stands != null) delay(150)
        stands = image
    }
    // The header shadow depends on the page type, not on the image. With `steht != null`, every gap
    // in the URL (page change, report one frame late) faded the shadow out and in for 300 ms while
    // the image stayed, which flickered when opening the series page. tvOS draws `HeaderShadow()`
    // unconditionally in `HomeView` and `DetailView`: the same layer, so nothing shows in the
    // transition. `shadow` is the same on Start, movie and series (`true`).
    val coverage by animateFloatAsState(if (shadow) 1f else 0f, tween(300), label = "kopfschatten")
    Box(Modifier.fillMaxSize()) {
        TvImageReason(stands)
        if (!TvScrollingBackdrop.claimed) Backdrop(stands, Modifier.align(Alignment.TopEnd))
        Box(Modifier.fillMaxWidth().alpha(coverage)) { HeaderShadow() }
    }
}

/** The routing rule from `targetPlace`; pages that exist only on the phone come from there. */
@Composable
private fun TvSubpage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    when (KernRules.pageType(target.type)) {
        "Series", "Episode" -> TvSeries(app, target, open)
        "Person" -> TvPerson(app, target, open)
        "Genre" -> TvGenre(app, target, open)
        // A collection: from the title menu with section, from search or watchlist without.
        "BoxSet" -> TvCollection(app, target, open)
        "Playlist" -> TvPlaylist(app, target, open)
        "Profil" -> TvProfile(app, open)
        // Another account on the connected server, by its kind (as `ProfileView` on tvOS): Plex and Emby on their
        // own sign-in pages, Jellyfin through name and password / Quick Connect.
        "WeiteresKonto" -> when (app.kind()) {
            ServerKind.Plex.raw -> TvPlexSignInPage(app, finished = back, back = back)
            ServerKind.Emby.raw -> TvEmbySignInPage(app, address = app.activeServer(), finished = back, back = back)
            else -> Box(Modifier.fillMaxSize().background(Theme.reason)) {
                TvLoginPage(app, app.serverName.value.orEmpty(), "", moreAccount = true, otherServer = back) { back() }
            }
        }
        // `role` carries the kind of a known server; without it the picker comes first.
        "ServerAufnahme" -> TvAddServerFlow(app, target.role?.let { ServerKind.from(it) },
            target.id.takeIf { it != "serveraufnahme" }, back, presetUser = target.user)
        "Wiedergabeeinstellungen" -> PlaybackSettingsPage(app, back, open)
        "Untertitelaussehen" -> TvSubtitleLook(app, back)
        "Darstellung" -> PresentationPage(app, open, back)
        "Einstellungen" -> SettingsPage(app, open, back)
        "Seerr" -> TvSeerrPage(app, back)
        "Verwaltung" -> TvManagementPage(app, open, back)
        "EigeneKoepfe" -> { androidx.activity.compose.BackHandler(onBack = back); TvOwnHeadersPage(app, back) }
        "Lizenzen" -> TvLicenses(app, back)
        "ProtokollLink" -> TvLogLinkPage(app, back)
        "Seerrtitel" -> TvSeerrDetailPage(app, target, open, back)
        "Genrewahl" -> GenreSelectionPage(app, back)
        "Merkliste" -> TvWatchlist(app, open)
        else -> TvDetail(app, target, open)
    }
}

/**
 * Mirrors `Kopfleiste`: tabs on the left, the badge, heart and profile on the right; left-aligned, not centered. There is no
 * logo in the bar: the first tab starts at the page edge, where the content below starts too.
 * Switching happens on click, not on focus: tvOS searches geometrically, and three attempts to
 * redirect that flickered.
 *
 * `offerings`: "Continue here" (`Uebernahmeabzeichen`), left of the profile picture, only when
 * something is playing on another device.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun HeaderBar(app: SwiftlyApplication, active: TvSection, select: (TvSection) -> Unit,
                       offerings: List<Offering>, tabFocus: Int, profile: () -> Unit) {
    val tabTargets = remember { HashMap<TvSection, FocusRequester>() }
    LaunchedEffect(tabFocus) { if (tabFocus > 0) runCatching { tabTargets[active]?.requestFocus() } }
    Row(Modifier.fillMaxWidth().padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.edgeTop).height(TvTheme.stripHeight).focusGroup(),
        verticalAlignment = Alignment.CenterVertically) {
        // Focus entering the tabs lands on the open tab, never on the nearest one (tvOS `.defaultFocus($atTab, section)`).
        Row(Modifier.focusProperties { enter = { tabTargets[active] ?: FocusRequester.Default } }.focusGroup(),
            horizontalArrangement = Arrangement.spacedBy(TvTheme.tabGap)) {
            // The watchlist is no tab: it is the filled bookmark at the right, as on the iPhone (tvOS `HeaderBar`).
            TvSection.entries.filter { it != TvSection.Watchlist && (it != TvSection.Live || TvLiveHolder.tabOn) }
                .forEach { b -> PageTab(translated(b.title), b.glyph, b == active, tabTargets.getOrPut(b) { FocusRequester() }) { select(b) } }
        }
        Spacer(Modifier.weight(1f))
        // Badge, bookmark and profile picture belong together: their own tighter gap, and a soft dark veil behind them so
        // they read on a bright cover (a radial fade far wider than the group, no edge anywhere).
        Row(Modifier.drawBehind {
                val r = 240.dp.toPx()
                // tvOS: an elliptical gradient 960 x 560 pt (480 x 280 dp) centred on the group.
                scale(scaleX = 1f, scaleY = 140f / 240f, pivot = center) {
                    drawCircle(Brush.radialGradient(0f to Color.Black.copy(alpha = 0.40f), 0.25f to Color.Black.copy(alpha = 0.30f),
                        0.5f to Color.Black.copy(alpha = 0.16f), 0.75f to Color.Black.copy(alpha = 0.06f), 1f to Color.Transparent,
                        center = center, radius = r), radius = r, center = center)
                }
            }, horizontalArrangement = Arrangement.spacedBy(TvTheme.headerGroupGap), verticalAlignment = Alignment.CenterVertically) {
            // One badge for "Continue here" and open groups together.
            val groups = app.gemeinsam.value.openGroups
            if (offerings.isNotEmpty() || groups.isNotEmpty()) TvTakeoverBadge(app, offerings, groups)
            // No heart in the bar: the TV shows no support entry here (tvOS E:5, E:153); it lives in the settings.
            if (app.settings.watchlist) WatchlistSymbol(active == TvSection.Watchlist) { select(TvSection.Watchlist) }
            // The profile circle as tall as the tabs, without a ring (`ProfileStyle` on tvOS). The account switch flies here; while the new image is on its way, none is shown.
            val transition = de.paulherter.swiftly.AccountSwitchTransition.transition
            val density = LocalDensity.current.density
            FocusArea(magnifier = TvTheme.focusMagnifierSmall, perform = profile) { focus ->
                Box(Modifier.size(TvTheme.tabHeight)
                        .onGloballyPositioned {
                            de.paulherter.swiftly.AccountSwitchTransition.targetReport(it.boundsInRoot(),
                                it.findRootCoordinates().size.width.toFloat(), margin = TvSpec.accountSwitchTargetMargin * density)
                        }
                        .graphicsLayer { alpha = if (transition != null && !transition.replaced) 0f else 1f }) {
                    SubcomposeAsyncImage(model = app.rk.userImage(160), contentDescription = translated("Profil"),
                        contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().clip(CircleShape).background(Theme.raised),
                        error = { AccountCircle(app.username(), null, TvTheme.tabHeight) })
                    // tvOS `ProfileStyle`: no ring, never the accent; the picture rests under a light veil (`pictureDimIdle`) that opens on focus.
                    if (!focus) Box(Modifier.fillMaxSize().background(Theme.reason.copy(alpha = 0.22f), CircleShape))
                }
            }
        }
    }
}

/** tvOS `WatchlistGlyph` + `SymbolStyle`: only the filled bookmark, no surface at rest; accent while the watchlist is open,
 *  a white circle with the dark symbol in focus. Colour switches at once, only the size glides (focus rule 1). */
@Composable
private fun WatchlistSymbol(open: Boolean, perform: () -> Unit) {
    val label = translated("Merkliste")
    FocusArea(Modifier.semantics { contentDescription = label; selected = open }, magnifier = TvTheme.focusPillMagnifier,
              perform = perform) { focus ->
        Box(Modifier.size(TvTheme.tabHeight).background(if (focus) TvTheme.focusWhite else Color.Transparent, CircleShape),
            contentAlignment = Alignment.Center) {
            Symbol(Glyph.BookmarkFilled, TvTheme.tabGlyph, filled = true,
                   color = if (focus) Theme.reason else if (open) Theme.accent else Theme.font)
        }
    }
}

private fun takeoverCharacter(art: String): Glyph = when (art) {
    "telefon" -> Glyph.Phone
    "tablet" -> Glyph.Tablet
    "rechner" -> Glyph.Laptop
    "fernseher" -> Glyph.Tv
    else -> Glyph.PlayTv
}

/**
 * Mirrors tvOS `Uebernahmeabzeichen`: "Playing on iPhone, continue here"; one line at rest, the
 * title joins on focus. On the phone the same action sits in `TakeoverCharacter` (`Takeover.kt`);
 * the logic (`rk.adopt`, `Angebot`) is shared, only the drawing is tvOS-specific:
 * capsule instead of circle.
 *
 * Several offers open `TvPanel` instead of a dedicated selection sheet, as on tvOS
 * (`TVTakeoverSelection`): the panel already has icon, checkmark and selection, a second sheet
 * would copy the same action.
 */
@Composable
private fun TvTakeoverBadge(app: SwiftlyApplication, offerings: List<Offering>, groups: List<SharedGroup>) {
    val context = LocalContext.current
    val run = rememberCoroutineScope()
    var takesOver by remember { mutableStateOf(false) }
    // Where the badge sits (root pixels); selection and card grow from there (`BadgeOrigin`).
    val center = remember { arrayOf(androidx.compose.ui.geometry.Offset.Zero) }
    val density = androidx.compose.ui.platform.LocalDensity.current.density
    val calm = de.paulherter.swiftly.shared.motionReduced()
    fun adopt(a: Offering) {
        if (takesOver) return
        takesOver = true
        run.launch { de.paulherter.swiftly.hereContinueWatching(app, context, a, center[0], density, calm); takesOver = false }
    }
    val firstOne = offerings.firstOrNull()
    val count = offerings.size + groups.size
    // Mirrors `OfferingBadge.tapOn` (iOS): only a handover as before; only a group: "Join";
    // otherwise the selection with both.
    FocusArea(magnifier = TvTheme.focusPillMagnifier, perform = {
        if (groups.isNotEmpty()) {
            if (offerings.isEmpty() && groups.size == 1) tvJoinOpen(app, groups.first())
            else tvSelectionOpen(app, ::adopt)
        }
        else if (offerings.size == 1 && firstOne != null) adopt(firstOne)
        // Several devices: the selection grows out of the badge (`TVTakeoverSelection`, `TvTakeoverStatus`).
        else app.takeoverSelection.value = de.paulherter.swiftly.TakeoverSelection(offerings, center[0]) { adopt(it) }
    }) { focus ->
        // Mirrors `AbzeichenStil(otherDevice: true)` in `TVComponents.swift`. Not translucent: at rest
        // the accent at 18 percent over the opaque page background, on focus a full white surface
        // with dark text/icon.
        val foreground = if (focus) Theme.reason else Theme.accent
        Row(Modifier.onGloballyPositioned { center[0] = it.boundsInRoot().center }
                .height(if (focus) 38.dp else 32.dp).clip(RoundedCornerShape(50))
                .background(Theme.reason).background(if (focus) TvTheme.focusWhite else Theme.accent.copy(alpha = 0.18f))
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Symbol(firstOne?.let { takeoverCharacter(it.art) } ?: Glyph.ClusterFilled, 13.dp, color = foreground, strength = Strength.Medium)
            Column {
                Text(translated(when {
                        count > 1 -> "Läuft gerade"
                        offerings.isEmpty() -> "Gemeinsam schauen"
                        else -> "Hier weiterschauen"
                     }), style = TvTheme.button, color = foreground, maxLines = 1)
                if (focus) Text(firstOne?.titleLine ?: groups.first().name, style = TvTheme.small, color = foreground.copy(alpha = 0.75f),
                                maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // The counter when there is more than one, same as on the phone.
            if (count > 1) Box(Modifier.defaultMinSize(18.dp, 18.dp).clip(CircleShape).background(foreground).padding(horizontal = 5.dp),
                                contentAlignment = Alignment.Center) {
                Text("$count", style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"),
                     color = if (focus) Color.White else Theme.onAccent)
            }
        }
    }
}

/**
 * Mirrors `SwiftlyTopTabTV` + `TVTabGlyph`: **the iPad sidebar row at the TV size**, glyph and name. Three states:
 * resting (quiet name, outline glyph, no surface), open (white name, filled glyph in the accent, the selected surface) and
 * focused (white surface, dark glyph and name, the lift). Surface and colour switch at once; only the scale glides.
 */
@Composable
private fun PageTab(text: String, glyph: Glyph, selected: Boolean, target: FocusRequester, perform: () -> Unit) {
    FocusArea(Modifier.focusRequester(target).semantics { this.selected = selected }, magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        val shape = smoothRoundedShape(TvTheme.tabCorner)
        val ink = if (focus) Theme.reason else if (selected) Theme.font else Theme.fontQuiet
        Row(Modifier.height(TvTheme.tabHeight).clip(shape)
                .background(if (focus) TvTheme.focusWhite else if (selected) SwiftlyTokens.Colors.surfaceSelected.color else Color.Transparent)
                .padding(horizontal = TvTheme.tabPadding),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.tabGlyphGap)) {
            Symbol(glyph, TvTheme.tabGlyph, filled = selected, color = if (selected && !focus) Theme.accent else ink)
            Text(text, style = TvTheme.tabLabel, maxLines = 1, color = ink)
        }
    }
}

/**
 * Mirrors `Handlungstafel`: the same actions as the phone sheet (`app.sheet`), as a panel on the
 * right edge. Focus stays inside until it closes; Back closes only the panel.
 *
 * Focus returns to the row that opened the panel (selection or Back), see `FocusRemember` in
 * `TvTheme.kt`. Without that, focus landed randomly after closing, e.g. on the "+" button in the
 * accounts strip of the profile page, whatever row had opened the panel.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TvPanel(app: SwiftlyApplication,
            /** The dark over what lies below: 55 % over pages, 72 % over the player (tvOS: the watch-together card over the picture). */
            scrim: Float = 0.55f) {
    val w = app.sheet.value
    LaunchedEffect(w == null) { if (w == null) { delay(TvTheme.focusDeadline); FocusRemember.reclaim() } }
    if (w == null) return
    // `exit = Cancel` keeps the focus search in the panel, but also blocks a programmatic
    // `requestFocus` outward (Compose asks `exit` when leaving any group). So `sharing` opens the
    // exit just for handing focus back.
    val sharing = remember(w) { booleanArrayOf(false) }
    // First hand focus back to the trigger, then remove the panel: the other way round, focus would
    // fall onto the first focusable node for a few frames (see `FocusRemember.backGive`).
    val close = {
        sharing[0] = true
        FocusRemember.backGive()
        if (app.sheet.value === w) app.sheet.value = null
    }
    // A row may open the next panel right away (`select` sets `app.sheet` again); then focus stays
    // in the panel and nothing is closed.
    val selectAndClose = { perform: () -> Unit ->
        perform()
        if (app.sheet.value === w) close()
    }
    BackHandler(onBack = close)
    var pick by remember(w) { mutableStateOf(w.moreCompartment) }
    val firstOne = remember(w) { FocusRequester() }
    // Focus starts on the selected entry (the running season of ten), the first one otherwise.
    val startRow = remember(w) { w.entries.indexOfFirst { it.value == w.selected }.coerceAtLeast(0) }
    var inside by remember(w) { mutableStateOf(false) }
    // Ask until the focus is inside: over the player, the closing settings sheet can still hold it for a moment.
    LaunchedEffect(w) {
        delay(TvTheme.focusDeadline)
        repeat(12) { if (inside) return@LaunchedEffect; runCatching { firstOne.requestFocus() }; delay(80) }
    }
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = scrim))) {
        CompositionLocalProvider(LocalWithinPanel provides true) {
            Column(Modifier.align(Alignment.CenterEnd).padding(end = TvTheme.edgePage).width(310.dp)
                    .clip(smoothRoundedShape(TvTheme.cornerArea)).background(Theme.area)
                    // Hairline instead of a shadow, like the iPhone sheets (Apple TV menu panel).
                    .border(0.5.dp, Theme.margin, smoothRoundedShape(TvTheme.cornerArea)).padding(10.dp)
                    .onFocusChanged { inside = it.hasFocus }
                    .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
                // Without a title, no header row: the title menu of movies and series has none on tvOS.
                if (w.title.isNotEmpty()) Text(w.title, style = TvTheme.categoryLarge, color = Theme.font, maxLines = 2,
                     modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp))
                w.subline?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet,
                     modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp)) }
                // Own content (the Seerr request panel draws the core's rows) instead of the entries.
                val own = w.content
                if (own != null) own(this, close) else
                Column(Modifier.heightIn(max = 380.dp).verticalScroll(rememberScrollState())) {
                    w.entries.forEachIndexed { i, e ->
                        w.categories[e.value]?.let { over ->
                            // Mirrors the section header of `Handlungstafel`: divider, then the heading in capitals,
                            // `schriftSehrLeise`, `railsHeaderPadding` on top (24 to 12), 8 to 4 below; indented
                            // like the row text, everything on one edge.
                            Box(Modifier.padding(horizontal = 16.dp).fillMaxWidth().height(1.dp).background(Theme.line))
                            Text(over.uppercase(), style = Theme.group, color = Theme.fontVeryQuiet,
                                 modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = 4.dp))
                        }
                        val amount = pick
                        TvRow(e.text, w.icons[e.value], right = w.locked[e.value],
                                checkmark = if (amount != null) e.value in amount else e.value == w.selected,
                                wraps = w.longRows,
                                modifier = if (i == startRow) Modifier.focusRequester(firstOne) else Modifier) {
                            if (w.locked[e.value] != null) return@TvRow
                            if (amount != null) pick = if (e.value in amount) amount - e.value else amount + e.value
                            else selectAndClose { w.select(e.value) }
                        }
                    }
                }
                w.completion?.let { completion ->
                    val amount = pick.orEmpty()
                    TvRow(w.completionText(amount.size)) { if (amount.isNotEmpty()) selectAndClose { completion(amount) } }
                }
            }
        }
    }
}
