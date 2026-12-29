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
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.ui.draw.drawBehind
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import dev.chrisbanes.haze.hazeSource
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.Lifecycle

/** The sections whose page scrolls under the tabs (tvOS `Region.scrollsUnderTabs`). */
private val TvVeiled = listOf(TvSection.Movies, TvSection.Series, TvSection.Watchlist, TvSection.Search)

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

/** True for a page that is fading out over the one that took its place: it gives up focus and the shared picture at once. */
val LocalPageLeaving = compositionLocalOf { false }

/** How a page takes the place of another (tvOS `PageHandover`, `PageEntry`). */
internal enum class TvPageMove {
    /** At once, as every step back and every page that is not a title. */
    Cut,
    /** From the root of Start to a title: Start fades out over the new page, whose header stands where Start's did. */
    Handover,
    /** A title opened from anywhere else: the whole page fades in. */
    Whole,
    /** Back to the root of Start from a page that came with [Handover]: it fades out over Start. */
    Return,
}

internal fun tvPageMove(from: Int, to: Int, onStart: Boolean, title: Boolean, handedOver: Boolean): TvPageMove = when {
    to > from -> if (!title) TvPageMove.Cut else if (onStart && from == 0) TvPageMove.Handover else TvPageMove.Whole
    to == 0 && from == 1 && handedOver -> TvPageMove.Return
    else -> TvPageMove.Cut
}

/** Whether the page fades in whole. An episode opened from Start does too: its page shows the series, not the still Start stood on (tvOS `_entersWhole`). */
internal fun tvEntersWhole(move: TvPageMove, type: String?): Boolean =
    move == TvPageMove.Whole || (move == TvPageMove.Handover && type == "Episode")

private class TvPage(val depth: Int, val target: Destination?, val move: TvPageMove = TvPageMove.Cut) {
    val entersWhole = tvEntersWhole(move, target?.type)
    fun same(other: TvPage) = depth == other.depth && target?.id == other.target?.id
}

/** The page on screen of one section and, for a quarter of a second, the one it replaced. */
private class TvPageTurn(private val onStart: Boolean) {
    var page: TvPage? = null; private set
    var leaving by mutableStateOf<TvPage?>(null); private set
    var serial = 0; private set
    private var handedOver = false

    fun to(depth: Int, target: Destination?) {
        val old = page
        if (old != null && old.same(TvPage(depth, target))) return
        val move = if (old == null) TvPageMove.Cut
                   else tvPageMove(old.depth, depth, onStart, target != null && target.type !in withoutSharedBackdrop, handedOver)
        if (move == TvPageMove.Handover) handedOver = true else if (depth == 0) handedOver = false
        page = TvPage(depth, target, move)
        serial++
        leaving = if (move == TvPageMove.Handover || move == TvPageMove.Return) old else null
    }
    fun gone() { leaving = null }
}

/** What the main screen built after an account switch takes over from the one before (tvOS keeps its screen and only empties the stack). */
internal object TvSwitchMemory {
    private var section: TvSection? = null
    /** The switch came from "Wer schaut?": whoever starts there came to watch, so the focus belongs to the page. */
    var fromPicker = false
    var toProfile = false; private set
    fun keep(now: TvSection) { section = now; toProfile = !fromPicker; TvFocusClaim.heldByTab = !fromPicker; fromPicker = false }
    fun takeSection(): TvSection? = section.also { section = null }
    fun takeProfile(): Boolean = toProfile.also { toProfile = false }
}

/** Requests for a place in the top bar, each answered once: the bar is built anew after every page, and a request answered long ago took
 *  the focus from the tile the page was opened from. */
internal class TvFocusAsked {
    private var answered = 0
    fun takes(request: Int): Boolean = (request != answered).also { answered = request }
}

/** Whether Live TV has no tab and will get none: it [had] one, the account has it switched off, or the server has [none] to show.
 *  Otherwise the tab is still on its way (the server's answer comes after the switch). */
internal fun tvLiveGone(tab: Boolean, had: Boolean, on: Boolean, none: Boolean): Boolean = !tab && (had || !on || none)

/** How long after a page closed Back still belongs to that page (tvOS `MainView.backHold`). */
private const val BACK_HOLD_MS = 800L

/** Subpages that do not use the shared backdrop (counterpart of `TvSubpage`). Person and
 *  Seerr title draw their own (rotating banner, foreign URLs) on an opaque background. */
private val withoutSharedBackdrop = setOf("Person", "Genre", "BoxSet", "Playlist", "Profil", "WeiteresKonto", "ServerAufnahme",
    "Wiedergabeeinstellungen", "Untertitelaussehen", "Darstellung", "Einstellungen", "Seerr", "Verwaltung", "Seerrtitel", "Genrewahl", "Merkliste", "SenderBearbeiten", TV_CODE_PAGE)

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
    var section by rememberSaveable { mutableStateOf(TvSwitchMemory.takeSection() ?: TvSection.Start) }
    /** Increments when the focus goes to the profile picture (after an account switch). */
    var profileFocus by remember { mutableIntStateOf(if (TvSwitchMemory.takeProfile()) 1 else 0) }
    val profileAsked = remember { TvFocusAsked() }
    TvLiveSetup(app)
    val stack = remember { mutableStateMapOf<TvSection, List<Destination>>() }
    // Account switch: under the freeze frame, stack and section jump back without animation.
    val backState = remember { de.paulherter.swiftly.AccountSwitchTransition.back }
    LaunchedEffect(de.paulherter.swiftly.AccountSwitchTransition.back) {
        if (de.paulherter.swiftly.AccountSwitchTransition.back != backState && de.paulherter.swiftly.AccountSwitchTransition.waits) {
            // The section stays and the focus goes to the profile picture (tvOS `MainView`); the screen built for the new account does the same.
            TvSwitchMemory.keep(section)
            stack.clear()
            if (TvSwitchMemory.toProfile) profileFocus++
        }
    }
    val stateHolder = rememberSaveableStateHolder()
    val context = LocalContext.current
    // "Zeig mir meine Startseite" after the thanks; a purchase or key changes what may be worn.
    SideEffect { app.looks.goHomeAction = { stack.clear(); section = TvSection.Start } }
    LaunchedEffect(app.support.source.value) { app.looks.syncSupporter() }
    // Switched off while open, the watchlist must not stay on screen without its tab.
    // Not under an open page: the switch itself stands on one, and it closed under the finger.
    val watchlistRoot = stack[TvSection.Watchlist].isNullOrEmpty()
    LaunchedEffect(app.settings.watchlist, watchlistRoot) {
        if (!app.settings.watchlist && watchlistRoot && section == TvSection.Watchlist) section = TvSection.Start
    }

    // The same for Live TV: switched off while open, or the account that came in has none.
    LaunchedEffect(TvLiveHolder.model, section) {
        val live = TvLiveHolder.model ?: return@LaunchedEffect
        if (section != TvSection.Live) return@LaunchedEffect
        var had = false
        snapshotFlow {
            val tab = TvLiveHolder.tabOn
            if (tab) had = true
            val none = live.guideState.let { it is de.paulherter.swiftly.rustcore.LiveGuideState.NoLiveTv || it is de.paulherter.swiftly.rustcore.LiveGuideState.Empty }
            tvLiveGone(tab, had, app.settings.liveActive, none) && stack[TvSection.Live].isNullOrEmpty()
        }.collect { gone -> if (gone) section = TvSection.Start }
    }

    LaunchedEffect(Unit) {
        app.sessionCheck()
        app.seerrStartLoad(this)
        app.serverNameLoad()
        app.postConnect()
        app.rk.remoteControlStart().await()
    }
    RequestsFollowServer(app)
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
    LaunchedEffect(de.paulherter.swiftly.ByIdentity(play)) {
        if (!app.playSlot.handOver(play)) return@LaunchedEffect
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
    // The claim ends before the new page is composed: the page reads it then, and a tab pressed earlier left it without any focus.
    val open: (Destination) -> Unit = { z ->
        TvFocusClaim.heldByTab = false
        if (section == TvSection.Search) TvSearchReturn.toTile = TvSearchReturn.inHits
        stack[section] = stack[section].orEmpty() + z
    }
    val closedAt = remember { longArrayOf(-BACK_HOLD_MS) }
    val back: () -> Unit = {
        closedAt[0] = android.os.SystemClock.elapsedRealtime()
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
    de.paulherter.swiftly.OnceDue(app.deepLink, null) { address ->
        if (address?.scheme != "swiftly" || address.host != "titel") return@OnceDue null
        // Only a Jellyfin id, like `PathPart.isId` in the package: no `..%2F` into the server address.
        val id = address.lastPathSegment?.takeIf { Regex("[A-Za-z0-9-]{1,64}").matches(it) } ?: return@OnceDue null
        section = TvSection.Start
        runCatching { titleRead(withContext(Dispatchers.IO) { app.rk.title(id).await() }) }.getOrNull()?.let { t ->
            { if (t.planPresent) de.paulherter.swiftly.playDefault(app, id, t.resumeFrom) else open(Destination(id, t.name, t.type)) }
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
    val tabAsked = remember { TvFocusAsked() }
    // Not while the live player is up: it answers Back itself (its sheet, its controls, then leaving).
    BackHandler(enabled = top.isEmpty() && section != TvSection.Start && !TvLiveHolder.playing) {
        // The second press of a quick double Back belongs to the page that just closed, it does not leave the section.
        if (android.os.SystemClock.elapsedRealtime() - closedAt[0] < BACK_HOLD_MS) return@BackHandler
        // Live TV keeps Back while its own page holds the focus: what is open closes first (its own handlers), then the focus
        // goes up to the "Live TV" tab; the guide is never reset. From the tab bar Back goes to Start as everywhere.
        if (section == TvSection.Live && TvLiveHolder.pageHasFocus) tabFocus++ else {
            // Start takes the focus: held by the tab that was left, that tab stayed lit and OK opened it again.
            TvFocusClaim.heldByTab = false
            section = TvSection.Start
        }
    }
    BackHandler(enabled = top.isNotEmpty(), onBack = back)
    LaunchedEffect(top.size) { if (top.isNotEmpty()) TvFocusClaim.heldByTab = false }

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
    // Gone in the same frame a page opens, back over 260 ms (tvOS `MainView`).
    val bar = animateFloatAsState(if (top.isEmpty()) 1f else 0f,
        if (top.isEmpty()) tween(TvTheme.barDuration, easing = TvTheme.barCurve) else androidx.compose.animation.core.snap(), label = "kopfleiste")

    val hazes = remember { TvVeiled.associateWith { dev.chrisbanes.haze.HazeState() } }
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The veil over the tabs blurs its page and this ground under it: between the tiles a page is clear, and a blur of the page
        // alone would leave the sharp tiles showing through its soft edges.
        Box(Modifier.fillMaxSize().then(if (section in TvVeiled) Modifier.hazeSource(hazes.getValue(section)).background(Theme.reason) else Modifier)) {
            // Start follows the focus a little faster than a page fades (tvOS `HomeView`: 0.3 s).
            TvBackdropsLayer(backdrop, shadow = carriesBackdrop, duration = if (topTarget == null) 300 else 400)
            // Winter's snow: behind the pages' content, a few crystals in front (the same recipe as everywhere).
            de.paulherter.swiftly.support.SnowBehind(app)
        }
        Crossfade(section, animationSpec = tween(250), label = "bereich") { b ->
            val turn = remember { TvPageTurn(onStart = b == TvSection.Start) }
            turn.to(stack[b].orEmpty().size, stack[b].orEmpty().lastOrNull())
            val out = remember(turn.serial) { androidx.compose.animation.core.Animatable(1f) }
            val into = remember(turn.serial) { androidx.compose.animation.core.Animatable(if (turn.page?.entersWhole == true) 0f else 1f) }
            val reveal = tvTween<Float>(TV_REVEAL_MS)
            // Two drawn frames first, as `rememberTvFadeIn`: the clock would otherwise run through the page's heavy first frames.
            LaunchedEffect(turn.serial) {
                if (turn.leaving == null) return@LaunchedEffect
                withFrameNanos { }; withFrameNanos { }
                out.animateTo(0f, reveal)
                turn.gone()
            }
            LaunchedEffect(turn.serial) {
                if (into.value == 1f) return@LaunchedEffect
                withFrameNanos { }; withFrameNanos { }
                into.animateTo(1f, reveal)
            }
            Box(Modifier.fillMaxSize()) { for (page in listOfNotNull(turn.page, turn.leaving)) {
            val target = page.target
            val depth = page.depth
            key(b, depth, target?.id) {
                val goes = page === turn.leaving
                val key = pagesKey(b, depth, target?.id)
                val report = remember(key) { { url: String? -> backdrops[key] = url } }
                // Menu key or long OK on a tile: the tile menu as a panel (`tileMenuPanel`).
                CompositionLocalProvider(LocalBackdropReport provides report,
                    // A page on its way out takes no key any more; its focused tile keeps its look until it is gone.
                    LocalPageLeaving provides goes, LocalTvRises provides (page.move == TvPageMove.Handover && !page.entersWhole),
                    de.paulherter.swiftly.design.LocalFocusHold provides (de.paulherter.swiftly.design.LocalFocusHold.current || goes),
                    de.paulherter.swiftly.LocalProgressShow provides app.settings.progress,
                    de.paulherter.swiftly.LocalTileMenu provides { w -> de.paulherter.swiftly.tileMenuPanel(app, w, open) }) {
                TvFocusLock(LocalFocusLocked.current || goes) {
                Box(Modifier.fillMaxSize().graphicsLayer { alpha = if (goes) out.value else into.value }) {
                stateHolder.SaveableStateProvider(key) {
                    if (target == null) {
                        Box(Modifier.fillMaxSize().focusRequester(content).focusGroup()) {
                            val haze = hazes[b]
                            Box(Modifier.fillMaxSize().then(if (haze != null) Modifier.hazeSource(haze, zIndex = 1f) else Modifier)) {
                            when (b) {
                                // Start draws no look glow at all (the extra glow must not be on Home).
                                TvSection.Start -> TvStartPage(app, open)
                                TvSection.Movies -> TvLibrary(app, "movies", de.paulherter.swiftly.offeredFilters(listOf("alle", "angefangen", "merkliste", "ungesehen"), app.settings.watchlist), open)
                                TvSection.Series -> TvLibrary(app, "tvshows", de.paulherter.swiftly.offeredFilters(listOf("alle", "angefangen", "merkliste"), app.settings.watchlist), open)
                                TvSection.Watchlist -> TvWatchlist(app, open, underTabs = true)
                                TvSection.Search -> TvSearch(app, open, active = section == TvSection.Search)
                                TvSection.Live -> TvLiveHost()
                            }
                            }
                            // Mirrors `HeaderHistory` in `MainView`. Not on Start, where nothing scrolls under the bar
                            // any more (fixed hero zone); on the other root pages it does (the chip/filter row
                            // carries its own top spacing as part of the scrolling content, not as `contentPadding`).
                            // Only where something scrolls under the tabs, and only once it has moved (`LibraryScroll`); elsewhere a
                            // shade read as a bar of its own. The shared top veil, blur and shade together (tvOS `TVTopVeil`); before Android 12
                            // there is no blur to be had and the shade stands alone.
                            if (haze != null) {
                                val veil by animateFloatAsState(if (b in TvLibraryScroll.scrolled) 1f else 0f,
                                    tvTween(300, TvSpec.easeInOutCurve), label = "kopfschatten")
                                if (veil > 0f) CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyHaze provides
                                        haze.takeIf { de.paulherter.swiftly.design.parts.SwiftlyGlass.blurAvailable }) {
                                    de.paulherter.swiftly.design.parts.SwiftlyEdgeBlur(de.paulherter.swiftly.design.parts.SwiftlyEdge.Top,
                                        Modifier.align(Alignment.TopStart), strength = veil, together = true)
                                }
                            }
                        }
                    } else {
                        TvSubpage(app, target, open, back)
                    }
                }
                }
                }
                }
            }
            } }
        }
        de.paulherter.swiftly.support.SnowFront(app)
        // The look's glow lies behind each page itself (`TvGlow`), never over it; the pages stay neutral black.
        TvScrimFollowsGlow(app)
        // The top bar is its own layer above the stack, not part of the root page. Mirrors `MainView` on tvOS: **gone in the
        // same frame a page opens** (over the new page it was one more focus target and a second picture), back in on return,
        // `.easeInOut(duration: 0.26)`.
        if (top.isEmpty()) {
            Box(Modifier.fillMaxWidth().graphicsLayer { alpha = bar.value }.focusGroup()
                    .onPreviewKeyEvent { e ->
                        // Down from the bar finds the content even if the search finds nothing. Grids and lists of the
                        // root pages extend under the bar (content runs under the header), so their group does
                        // not start below the tab, and Compose dropped it as a target for "down": nothing
                        // happened on Movies, Series, Watchlist and Search. First the geometric search, else
                        // the first spot on the page.
                        if (e.type != KeyEventType.KeyDown || e.key != Key.DirectionDown) return@onPreviewKeyEvent false
                        TvFocusClaim.heldByTab = false
                        // Live TV: Down lands on the guide cell (the chip row is reached with Up from the first row).
                        val grid = if (section == TvSection.Live) TvLiveHolder.grid else null
                        if (grid != null && grid.findsTarget()) return@onPreviewKeyEvent true
                        if (section == TvSection.Movies || section == TvSection.Series) {
                            val near = TvBarDown.nearest()
                            if (near != null && near.findsTarget()) return@onPreviewKeyEvent true
                        }
                        if (!focusManager.moveFocus(FocusDirection.Down)) runCatching { content.requestFocus() }
                        true
                    }) {
                HeaderBar(app, section, { TvFocusClaim.heldByTab = it != TvSection.Search; section = it }, app.offerings.value, tabFocus, tabAsked, profileFocus, profileAsked) { open(Destination("profil", translated("Profil"), "Profil")) }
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
        if (play == null) TvWhatsNewLayer(app, startBare = section == TvSection.Start && top.isEmpty() && app.homeStands.value)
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
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(translated("Wo weiterschauen?"), style = TvTheme.subpageTitle, color = Theme.fontText)
                    Text(translated("Auf dem anderen Gerät hört die Wiedergabe auf. Hier läuft sie an derselben Stelle weiter."),
                         style = TvTheme.small.copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center), color = Theme.fontQuiet)
                }
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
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
                                Column(Modifier.weight(1f)) {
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
                    Box(Modifier.height(TvTheme.buttonHeight).clip(CircleShape)
                            .background(if (focus) TvTheme.focusWhite else Theme.raised)
                            .then(if (focus) Modifier else Modifier.border(0.5.dp, TvTheme.edge, CircleShape)).padding(horizontal = 18.dp),
                        contentAlignment = Alignment.Center) {
                        Text(translated("Abbrechen"), style = TvTheme.button, color = if (focus) Theme.reason else Theme.fontText)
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
private fun TvBackdropsLayer(image: String?, shadow: Boolean, duration: Int) {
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
        if (!TvScrollingBackdrop.claimed) Backdrop(stands, Modifier.align(Alignment.TopEnd), duration)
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
        // Another account on the connected server: the shared flow, opened at that server with its kind (`TVAddServerFlow`).
        "WeiteresKonto" -> TvAddServerFlow(app, ServerKind.from(app.kind()), app.activeServer(), back)
        // `role` carries the kind of a known server; without it the picker comes first.
        "ServerAufnahme" -> TvAddServerFlow(app, target.role?.let { ServerKind.from(it) },
            target.id.takeIf { it != "serveraufnahme" }, back, presetUser = target.user)
        "Wiedergabeeinstellungen" -> PlaybackSettingsPage(app, back, open)
        "Untertitelaussehen" -> TvSubtitleLook(app, back)
        "Darstellung" -> PresentationPage(app, open, back)
        "Einstellungen" -> SettingsPage(app, open, back)
        "Seerr" -> TvSeerrPage(app, back)
        "Verwaltung" -> TvManagementPage(app, back)
        "EigeneKoepfe" -> { androidx.activity.compose.BackHandler(onBack = back); TvOwnHeadersPage(app, back) }
        in de.paulherter.swiftly.share.Share.pages -> de.paulherter.swiftly.share.Share.Page(app, target.type, open, back)
        "Lizenzen" -> TvLicenses(app, back)
        "ProtokollLink" -> TvLogLinkPage(app, back)
        "SenderBearbeiten" -> TvLiveEditPage(app, back)
        "Seerrtitel" -> TvSeerrDetailPage(app, target, open, back)
        "Genrewahl" -> GenreSelectionPage(app, back)
        "Merkliste" -> TvWatchlist(app, open)
        TV_CODE_PAGE -> TvCodePage(app, target.id, back)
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
                       offerings: List<Offering>, tabFocus: Int, tabAsked: TvFocusAsked,
                       profileFocus: Int, profileAsked: TvFocusAsked, profile: () -> Unit) {
    val tabTargets = remember { HashMap<TvSection, FocusRequester>() }
    val scope = rememberCoroutineScope()
    LaunchedEffect(tabFocus) { if (tabAsked.takes(tabFocus)) runCatching { tabTargets[active]?.requestFocus() } }
    val profileSpot = remember { FocusRequester() }
    var profileLit by remember { mutableStateOf(false) }
    LaunchedEffect(profileFocus) {
        if (!profileAsked.takes(profileFocus)) return@LaunchedEffect
        // Asked until it holds: right after the switch the closing page can take the focus once more.
        for (frame in 0 until 30) { withFrameNanos { }; if (profileLit) break; runCatching { profileSpot.requestFocus() } }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.edgeTop).height(TvTheme.stripHeight)
            .onFocusChanged { if (!it.hasFocus) TvTabHold.active = false }.focusGroup(),
        verticalAlignment = Alignment.CenterVertically) {
        // Focus entering the tabs lands on the nearest tab, as measured on Apple TV (Up from the first tile reaches "Filme", not the open tab).
        Row(Modifier.focusGroup(),
            horizontalArrangement = Arrangement.spacedBy(TvTheme.tabGap)) {
            // The watchlist is no tab: it is the filled bookmark at the right, as on the iPhone (tvOS `HeaderBar`).
            TvSection.entries.filter { it != TvSection.Watchlist && (it != TvSection.Live || TvLiveHolder.tabOn) }
                .forEach { b -> PageTab(translated(b.title), b.glyph, b == active, tabTargets.getOrPut(b) { FocusRequester() }) {
                    if (b != active && (b == TvSection.Movies || b == TvSection.Series)) TvTabHold.active = true
                    select(b)
                    // Apple TV: choosing Live TV puts the focus into the first cell of the guide as soon as it exists.
                    if (b == TvSection.Live && b != active) scope.launch {
                        repeat(30) {
                            delay(80)
                            val grid = TvLiveHolder.grid
                            if (grid != null && runCatching { grid.requestFocus() }.getOrDefault(false)) return@launch
                        }
                    }
                } }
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
            // It fades in and grows from 90 % (tvOS); while it goes, it keeps the words it had.
            val offered = offerings.isNotEmpty() || groups.isNotEmpty()
            val last = remember { arrayOf(offerings to groups) }
            if (offered) last[0] = offerings to groups
            val calmBadge = de.paulherter.swiftly.shared.motionReduced()
            androidx.compose.animation.AnimatedVisibility(offered,
                enter = androidx.compose.animation.fadeIn(tvTween(TV_REVEAL_MS)).let { if (calmBadge) it else it + androidx.compose.animation.scaleIn(tvTween(TV_REVEAL_MS), 0.9f) },
                exit = androidx.compose.animation.fadeOut(tvTween(TV_REVEAL_MS)).let { if (calmBadge) it else it + androidx.compose.animation.scaleOut(tvTween(TV_REVEAL_MS), 0.9f) }) {
                TvTakeoverBadge(app, last[0].first, last[0].second)
            }
            // No heart in the bar: the TV shows no support entry here (tvOS E:5, E:153); it lives in the settings.
            if (app.settings.watchlist) WatchlistSymbol(active == TvSection.Watchlist) { select(TvSection.Watchlist) }
            // The profile circle as tall as the tabs, without a ring (`ProfileStyle` on tvOS). The account switch flies here; while the new image is on its way, none is shown.
            val transition = de.paulherter.swiftly.AccountSwitchTransition.transition
            val density = LocalDensity.current.density
            FocusArea(Modifier.focusRequester(profileSpot), magnifier = TvTheme.focusMagnifierSmall, focusChanged = { profileLit = it }, perform = profile) { focus ->
                Box(Modifier.size(TvTheme.tabHeight)
                        .onGloballyPositioned {
                            de.paulherter.swiftly.AccountSwitchTransition.targetReport(it.boundsInRoot(),
                                it.findRootCoordinates().size.width.toFloat(), margin = TvSpec.accountSwitchTargetMargin * density)
                        }
                        .graphicsLayer { alpha = if (transition != null && !transition.replaced) 0f else 1f }) {
                    val face = app.rk.userImage(160)
                    val miss = de.paulherter.swiftly.rememberPictureMiss(face)
                    androidx.compose.runtime.key(miss.tries) { SubcomposeAsyncImage(model = face, contentDescription = translated("Profil und Einstellungen"),
                        contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().clip(CircleShape).background(Theme.raised),
                        error = { AccountCircle(app.username(), null, TvTheme.tabHeight) },
                        onLoading = { miss.starts() }, onSuccess = { de.paulherter.swiftly.PictureProbe.shared.came(miss) }, onError = { miss.failed(de.paulherter.swiftly.PictureRetry.mayPass(it.result.throwable)) }) }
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
            // Set as type like the tabs' glyphs beside it, so drawn at the same share of its size.
            Symbol(Glyph.BookmarkFilled, TvTheme.tabGlyph * 0.913f, filled = true,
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
                .widthIn(max = tvDp(420f)).height(if (focus) 38.dp else 32.dp).clip(RoundedCornerShape(50))
                .background(Theme.reason).background(if (focus) TvTheme.focusWhite else Theme.accent.copy(alpha = 0.18f))
                .padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Symbol(firstOne?.let { takeoverCharacter(it.art) } ?: Glyph.ClusterFilled, 13.dp, color = foreground, strength = Strength.Medium)
            Column(Modifier.weight(1f, fill = false)) {
                Text(translated(when {
                        count > 1 -> "Läuft gerade"
                        offerings.isEmpty() -> "Gemeinsam schauen"
                        else -> "Hier weiterschauen"
                     }), style = TvTheme.button, color = foreground, maxLines = 1)
                // All of them, not only the first.
                if (focus) Text((offerings.map { it.titleLine } + groups.map { it.name }).joinToString(", "), style = TvTheme.small, color = foreground.copy(alpha = 0.75f),
                                maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // The counter when there is more than one, same as on the phone.
            if (count > 1) Box(Modifier.defaultMinSize(18.dp, 18.dp).clip(CircleShape).background(foreground).padding(horizontal = 5.dp),
                                contentAlignment = Alignment.Center) {
                Text("$count", style = TextStyle(fontFamily = de.paulherter.swiftly.shared.AppFont, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"),
                     color = if (focus) Color.White else Theme.onAccent)
            }
        }
    }
}

/**
 * Mirrors `SwiftlyTopTabTV` + `TVTabGlyph`: **the iPad sidebar row at the TV size**, glyph and name. Three states:
 * resting (quiet name, outline glyph, no surface), open (pure white name, filled glyph in the accent, on the shared glass without a rim) and
 * focused (white surface, dark glyph and name, the lift). Surface and colour switch at once; only the scale glides.
 */
@Composable
private fun PageTab(text: String, glyph: Glyph, selected: Boolean, target: FocusRequester, perform: () -> Unit) {
    var center by remember { mutableStateOf(0f) }
    FocusArea(Modifier.focusRequester(target).semantics { this.selected = selected }
                  .onGloballyPositioned { center = it.boundsInRoot().center.x },
              magnifier = TvTheme.focusPillMagnifier,
              focusChanged = { if (it) TvBarDown.tabCenter = center else if (TvBarDown.tabCenter == center) TvBarDown.tabCenter = null },
              perform = perform) { focus ->
        val shape = smoothRoundedShape(TvTheme.tabCorner)
        // The open tab rests on the one glass (chip level) without an edge line, its name pure white (`text.on-glass`); focus is the white surface.
        val ink = if (focus) Theme.reason else if (selected) de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color else Theme.fontQuiet
        Row(Modifier.height(TvTheme.tabHeight).clip(shape)
                .then(if (focus) Modifier.background(TvTheme.focusWhite)
                      else if (selected) Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Chip, shape, rim = false) else Modifier)
                .padding(horizontal = TvTheme.tabPadding),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.tabGlyphGap)) {
            // The glyph takes its 30 pt slot like tvOS's `TVTabGlyph` (set as type: the drawing is about 0.91 x the point size). `Symbol`'s
            // box is 1.2 x its size, which made every tab 6 px wider; the slot is fixed and the drawing sits in it.
            Box(Modifier.size(TvTheme.tabGlyph), contentAlignment = Alignment.Center) {
                Symbol(glyph, TvTheme.tabGlyph * 0.913f, filled = selected, color = if (selected && !focus) Theme.accent else ink)
            }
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
    // At its trigger the page behind stays as it is; the question in the middle covers it (tvOS `TVAskLayer`, 94 %).
    val place = w.tvPlace
    val anchored = place == TvPanelPlace.Under || place == TvPanelPlace.Beside
    val trigger = remember(w) { FocusRemember.lastPlace }
    // Own content without a title in the middle (watch together) stands on the covered page itself: no card around it.
    val bare = place == TvPanelPlace.Center && w.content != null && w.title.isEmpty()
    val veil = when { anchored -> Color.Transparent; place == TvPanelPlace.Center -> Theme.reason.copy(alpha = 0.94f); else -> Color.Black.copy(alpha = scrim) }
    val shown = remember(w) { androidx.compose.animation.core.Animatable(0f) }
    val fade = tvTween<Float>(TV_MENU_MS)
    LaunchedEffect(w) { shown.animateTo(1f, fade) }
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = shown.value }.background(veil)) {
        CompositionLocalProvider(LocalWithinPanel provides true) {
            Column(Modifier.layout { measurable, constraints ->
                        val window = androidx.compose.ui.unit.IntSize(constraints.maxWidth, constraints.maxHeight)
                        val edge = TvTheme.edgePage.roundToPx(); val air = 24.dp.roundToPx(); val gap = TvTheme.panelGap.roundToPx()
                        val placed = measurable.measure(constraints.copy(minWidth = 0, minHeight = 0, maxHeight = (window.height - 2 * air).coerceAtLeast(0)))
                        val at = tvPanelSpot(place, trigger, androidx.compose.ui.unit.IntSize(placed.width, placed.height), window, edge, air, gap)
                        layout(window.width, window.height) { placed.place(at) }
                    }.width(if (bare) 380.dp else TvTheme.panelWidth)
                    .onFocusChanged { inside = it.hasFocus }
                    .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
                // The question in the middle: its words stand over the card, not in it.
                if (place == TvPanelPlace.Center) TvPanelWords(w, inset = 0.dp)
                Column(if (bare) Modifier.fillMaxWidth() else Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerArea)).background(if (place == TvPanelPlace.Side) Theme.area else Theme.raised)
                    // Hairline instead of a shadow, like the iPhone sheets (Apple TV menu panel).
                    .border(0.5.dp, Theme.margin, smoothRoundedShape(TvTheme.cornerArea)).padding(if (place == TvPanelPlace.Side) 10.dp else if (anchored && w.content != null) 0.dp else TvTheme.panelInset)) {
                if (place != TvPanelPlace.Center) TvPanelWords(w, inset = TvTheme.rowInner)
                // Own content (the Seerr request panel draws the core's rows) instead of the entries.
                val own = w.content
                if (own != null) own(this, close) else
                Column(Modifier.weight(1f, fill = false).heightIn(max = 380.dp).verticalScroll(rememberScrollState())) {
                    w.entries.forEachIndexed { i, e ->
                        w.categories[e.value]?.let { over ->
                            TvPanelCategory(over)
                        }
                        val amount = pick
                        val mark = if (amount != null) e.value in amount else e.value == w.selected
                        val start = if (i == startRow) Modifier.focusRequester(firstOne) else Modifier
                        val press: () -> Unit = {
                            if (w.locked[e.value] == null) {
                                if (amount != null) pick = if (e.value in amount) amount - e.value else amount + e.value
                                else selectAndClose { w.select(e.value) }
                            }
                        }
                        if (place == TvPanelPlace.Side) TvRow(e.text, w.icons[e.value], right = w.locked[e.value], checkmark = mark, wraps = w.longRows, modifier = start, perform = press)
                        else TvMenuRow(e.text, start, symbol = w.icons[e.value], selected = mark, cautionary = e.value in w.cautionary, right = w.locked[e.value],
                                       wraps = w.longRows, perform = press)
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
}

/** How long a menu takes to appear (tvOS motion role `menu`). */
internal const val TV_MENU_MS = 220

/** The panel's title and the paragraph under it; without a title no row (the title menu of movies and series has none on tvOS). */
@Composable
private fun TvPanelWords(w: SheetRequest, inset: androidx.compose.ui.unit.Dp) {
    if (w.title.isNotEmpty()) Text(w.title, style = if (inset == 0.dp) TvTheme.rail else TvTheme.categoryLarge, color = Theme.fontText, maxLines = 2,
         modifier = Modifier.padding(horizontal = inset, vertical = 10.dp))
    w.subline?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet, maxLines = if (inset == 0.dp) 2 else Int.MAX_VALUE,
         modifier = Modifier.padding(start = inset, end = inset, bottom = if (w.note == null) 12.dp else 4.dp)) }
    if (inset == 0.dp) w.note?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(bottom = 12.dp)) }
}
