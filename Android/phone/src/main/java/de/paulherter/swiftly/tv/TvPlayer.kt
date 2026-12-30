package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.host.CoreWords
import de.paulherter.swiftly.rustcore.PlayerStartVeil
import de.paulherter.swiftly.rustcore.playerMidFailure
import de.paulherter.swiftly.rustcore.playerStartFailure
import de.paulherter.swiftly.rustcore.AppLifecycle
import de.paulherter.swiftly.rustcore.LifecycleDecision
import de.paulherter.swiftly.rustcore.lifecycleWallNow
import de.paulherter.swiftly.rustcore.SubtitleSearchIntent
import de.paulherter.swiftly.rustcore.SubtitleSearchPhase
import de.paulherter.swiftly.rustcore.SubtitleSearchVm
import de.paulherter.swiftly.rustcore.subtitleSearchOffered
import de.paulherter.swiftly.rememberSubtitleSearch
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.runtime.withFrameNanos
import android.os.SystemClock
import de.paulherter.swiftly.AppLog
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.EaseOut
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.basicMarquee
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEvent
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.foundation.lazy.items
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.PlayRequest
import de.paulherter.swiftly.Episode
import de.paulherter.swiftly.R
import de.paulherter.swiftly.PlayPlan
import de.paulherter.swiftly.ChapterMass
import de.paulherter.swiftly.PlayItem
import de.paulherter.swiftly.chapterBarRead
import de.paulherter.swiftly.SharedEvent
import de.paulherter.swiftly.GroupsEvent
import de.paulherter.swiftly.GroupsRow
import de.paulherter.swiftly.Season
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.TechBadge
import de.paulherter.swiftly.Choice
import de.paulherter.swiftly.activity
import de.paulherter.swiftly.episodesRead
import de.paulherter.swiftly.episodesPreload
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.design.SwiftlyFadeLayer
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.KernRules
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.measureControlsTop
import de.paulherter.swiftly.seriesRead
import de.paulherter.swiftly.selectionRead
import de.paulherter.swiftly.timeText
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.abs
import kotlin.math.roundToInt
import androidx.compose.animation.core.EaseInOut
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.foundation.layout.offset
import de.paulherter.swiftly.shared.motionReduced
import androidx.compose.runtime.rememberUpdatedState
import de.paulherter.swiftly.design.parts.swiftlyCuttable
import de.paulherter.swiftly.design.parts.swiftlyGap

/**
 * Player screen for TV; mirrors tvOS `PlayerScreen` and `PlayerEbenen`.
 *
 * Playback mechanics (VLC, tick, reports, media session) live in `PlayItem` (`PlayerPage.kt`),
 * shared with the phone player. This file only covers what differs on a TV: remote instead of touch.
 *
 * **Look (as on tvOS):** flat pure-black dimming, title and meta line top left, only icon buttons
 * top right (audio & subtitles, episodes, settings), bar at the bottom. No close button, no pause
 * glyph in the middle, no skip buttons; the D-pad operates it and Back closes.
 *
 * **Remote:** OK pauses or confirms a collected seek target; left/right collect for 350 ms before
 * seeking **once**, since VLC rebuilds the stream on every seek. Up goes to the icons on top
 * (to the skip pill first if it is shown).
 * Back: discard seek target, close layer, hide controls, hide overlay, close player.
 */
@Composable
fun TvPlayer(app: SwiftlyApplication, wish: PlayRequest, close: () -> Unit) {
    val context = LocalContext.current
    val activity = remember(context) { context.activity() }
    val run = rememberCoroutineScope()

    // The player runs in its own activity (`PlayerActivity`), so a `FocusRemember.letzter` from the
    // previous screen belongs to a foreign composition. `FocusRemember.prePlayer` (set in `TvMain`)
    // holds the way back.
    LaunchedEffect(Unit) { FocusRemember.lastOne = null }

    val mediaWork = remember { PlayItem(app, context, run) }
    val area = remember { arrayOfNulls<android.widget.FrameLayout>(1) }
    val captionArea = remember { arrayOfNulls<android.widget.FrameLayout>(1) }
    @Suppress("DEPRECATION")
    val lifeRun = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    val lifecycle = remember { AppLifecycle() }
    // Counts up on every return to a title that Home paused.
    val returns = remember { mutableIntStateOf(0) }
    DisposableEffect(lifeRun) {
        val observer = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) mediaWork.backgroundReport()
            // **Home means pause.** A TV has no small window for the player to retreat to; without this VLC
            // kept playing behind the home screen, audible only. The core machine (`AppLifecycle`, the same as
            // iOS and tvOS) decides the pause; this shell only reports facts and acts.
            // The pause is reported through VLC's `Paused`.
            if (event == androidx.lifecycle.Lifecycle.Event.ON_STOP) {
                val kept = activity?.isChangingConfigurations == true || activity?.isInPictureInPictureMode == true
                // **Watching together, leaving the app leaves the group** (tvOS `leave()`): a pause sent from here stopped everyone else's film.
                if (!kept && mediaWork.inGroup) {
                    AppLog.writeOut("[Player] verlassen: aus der Gruppe")
                    mediaWork.finish(close)
                    return@LifecycleEventObserver
                }
                if (!kept) mediaWork.screenLeft()
                val answer = lifecycle.enteredBackground(mediaWork.playsByItself, false, kept, lifecycleWallNow())
                if (answer is LifecycleDecision.Pause) {
                    AppLog.writeOut("[Player] verlassen: anhalten")
                    mediaWork.homePause()
                }
            }
            if (event == androidx.lifecycle.Lifecycle.Event.ON_START) {
                // **Coming back does not play by itself** (tvOS): the core's "play on" is the phone's; here the controls stand and Play is a press.
                lifecycle.returned(lifecycleWallNow())
                if (mediaWork.screenBack()) { returns.intValue++; AppLog.writeOut("[Player] zurueck: bleibt angehalten") }
            }
            if (event == androidx.lifecycle.Lifecycle.Event.ON_START && !mediaWork.player.isAttached()) {
                area[0]?.let { mediaWork.player.attach(it) }
                captionArea[0]?.let { mediaWork.player.attachCaptions(it) }
            }
        }
        lifeRun.addObserver(observer)
        onDispose { lifeRun.removeObserver(observer) }
    }

    DisposableEffect(mediaWork) {
        mediaWork.installEventListener()
        onDispose { mediaWork.cleanUp() }
    }
    DisposableEffect(mediaWork.session) {
        mediaWork.installSession()
        onDispose { mediaWork.sessionCleanUp() }
    }
    LaunchedEffect(mediaWork.plan, mediaWork.duration > 0) { mediaWork.metaDataUpdate() }
    LaunchedEffect(app.settings.techBadge, mediaWork.plan) { mediaWork.techBadgeTick(app.settings.techBadge) }
    LaunchedEffect(wish, mediaWork.openTry) { mediaWork.openAndTick(wish, close) }
    // Preload seasons and the current season so the episode layer is ready on open.
    LaunchedEffect(mediaWork.plan?.itemId) {
        val p = mediaWork.plan
        if (p != null && p.episode && p.seriesIdentifier != null) episodesPreload(app, p.seriesIdentifier, p.seasonIdentifier)
    }

    // **Kick the frame clock before the first frame, then leave it alone** (see `TvImageTick`).
    val frameRateAllowed = remember { app.store.rememberValue("bildrateAnpassen") != "0" }
    LaunchedEffect(Unit) {
        while (isActive && TvImageTick.stillPostMeasure()) {
            if (mediaWork.playerFree) activity?.let { TvImageTick.adapt(it, mediaWork.player, frameRateAllowed) }
            delay(300)
        }
    }
    DisposableEffect(activity) {
        onDispose { activity?.let { TvImageTick.resolve(it) } }
    }

    var visible by remember { mutableStateOf(true) }
    var touched by remember { mutableIntStateOf(0) }
    // **Time left or end time**, as on phone and Apple TV: "-12:34" or "Ends at 22:41", same spot;
    // the choice persists. Down on the bar toggles it (`keyButton`).
    // The same setting the TV settings row writes (`endTimeInPlayer`, key `endzeitImPlayer`).
    var asEnd by remember { mutableStateOf(app.settings.endTimeInPlayer) }
    fun asEndSet(an: Boolean) { asEnd = an; app.settings.endTimeInPlayer = an }
    /** `tracks`, `episodes` or `settings`. */
    var openLayer by remember { mutableStateOf<String?>(null) }
    // The core's menus (box in the capsule's place, and the season box under the "Staffel N" pill of the Folgen panel).
    val menuSession = remember { de.paulherter.swiftly.PlayerMenuSession() }
    /** The watch-together card was opened from the settings sheet (its close hands the focus back to that button). */
    val togetherOpen = remember { booleanArrayOf(false) }
    // The season list is a second box that hangs from the Folgen panel; it has its own session, so opening it does not swap the Folgen box out.
    val seasonSession = remember { de.paulherter.swiftly.PlayerMenuSession() }
    var seasonList by remember { mutableStateOf<List<Season>>(emptyList()) }
    var seasonShown by remember { mutableStateOf<String?>(null) }
    var seasonChosen by remember { mutableStateOf<String?>(null) }
    // **Folgen is a box of the menu session** (like Einstellungen), not a layer of its own; only the subtitle search is still a layer.
    val folgenShown = menuSession.isOpen && menuSession.kind == de.paulherter.swiftly.MenuKind.Folgen
    val layerOpen = openLayer != null || folgenShown

    LaunchedEffect(visible) { mediaWork.controlsChanged(visible) }
    // A title that stands at its end (broken off, or a group that still picks): the controls come up over the last frame, as on the phone.
    LaunchedEffect(mediaWork.endShown) { if (mediaWork.endShown) visible = true }
    LaunchedEffect(visible, mediaWork.running, openLayer, touched, menuSession.kind) {
        if (visible && mediaWork.running && openLayer == null && menuSession.kind == null) { delay(TvPlayerRules.CONTROLS_STAY_MS); visible = false }
    }
    de.paulherter.swiftly.HintTimer(mediaWork.hint, mediaWork.hintStays || mediaWork.chainHeld, TvPlayerRules.HINT_MS) { mediaWork.hint = null }
    LaunchedEffect(mediaWork.holdReleasedCount) { if (mediaWork.holdReleasedCount > 0) { visible = true; touched++ } }

    fun showItem() { visible = true; touched++ }

    // Seeking: collect, then jump **once** (mirrors tvOS `PlayerScreen.jump`).
    var seekTarget by remember { mutableStateOf<Double?>(null) }
    val lastStep = remember { longArrayOf(0L) }
    var collector by remember { mutableStateOf<Job?>(null) }
    fun markDiscard() { collector?.cancel(); seekTarget = null }
    fun scrub(um: Int) {
        if (!visible) { showItem(); return }
        val now = SystemClock.elapsedRealtime()
        val sinceLast = now - lastStep[0]
        lastStep[0] = now
        showItem()
        val target = (seekTarget ?: mediaWork.position) + um
        if (seekTarget == null && sinceLast > 450) { mediaWork.vault(target); return }
        seekTarget = target
        collector?.cancel()
        collector = run.launch { delay(350); seekTarget?.let { mediaWork.vault(it) }; seekTarget = null }
    }

    val remoteHandset = remember { FocusRequester() }
    /** After pause and play the bar has the focus again (tvOS), unless something open holds it. */
    fun barTake() {
        if (!layerOpen && !menuSession.isOpen && !seasonSession.isOpen && app.sheet.value == null) runCatching { remoteHandset.requestFocus() }
    }

    fun runSet(should: Boolean, source: String) {
        // On the page "Verbindung unterbrochen" (F-654) Play is its lit button, in a group too, as `PlayItem.toggle` on the phone.
        // Pause only keeps the film still: no controls and no focus on the bar, or no button answers the remote any more.
        if (mediaWork.midFailed) {
            AppLog.writeOut("[Taste] $source: ${if (should) "erneut versuchen" else "bleibt angehalten"}")
            if (should) { runCatching { remoteHandset.requestFocus() }; mediaWork.midAgain() } else mediaWork.halt()
            return
        }
        // **In a group this is a request** (iOS `ausfuehren`/`togglePlaying`): the button flips only when
        // the command comes back, then for everyone at once.
        if (mediaWork.inGroup) {
            markDiscard()
            if (should != mediaWork.running) app.rk.syncPlayPleaseToggle(mediaWork.running)
            AppLog.writeOut("[Taste] $source: Bitte an die Gruppe")
            showItem()
            barTake()
            return
        }
        // Pause/resume means "here", not "there": a pending target is discarded.
        markDiscard()
        // Resuming after a long pause steps back a little (`PauseJumpBack`, via `resume`).
        if (should) mediaWork.playWanted() else mediaWork.halt()
        AppLog.writeOut("[Taste] $source: ${if (should) "abspielen" else "anhalten"}")
        showItem()
        barTake()
    }
    // Back from Home: paused, the controls up, the focus on the bar unless something open holds it.
    LaunchedEffect(returns.intValue) {
        if (returns.intValue == 0 || mediaWork.midFailed) return@LaunchedEffect
        showItem()
        barTake()
    }
    // Another episode runs now (button, key, list): the controls name it, the focus stands on the bar. From the card they stay away.
    LaunchedEffect(mediaWork.switchedCount) { if (mediaWork.switchedCount > 0) { showItem(); barTake() } }
    // **Play/pause toggles against what the engine is asked to do**, not against its report ([PlayItem.playsOn]): a report comes after the
    // command and stays out while the stream buffers, and a remembered wish goes stale when something else pauses. Both cost a press.
    fun toggle(source: String) { lifecycle.userChose(); runSet(if (mediaWork.midFailed) true else if (mediaWork.inGroup) !mediaWork.running else !mediaWork.playsOn, source) }

    // **Holding left/right** (mirrors tvOS `holdBegins`): the key repeat starts after about half a second;
    // from then on the film pauses and the marker runs, 10, then 30, then 90 s per second (a step faster
    // every two seconds). Releasing jumps there and plays on. Before, every repeat added a full step
    // (a constant, far too fast run of 200 s per second and more).
    val holding = remember { booleanArrayOf(false) }
    val holdRan = remember { booleanArrayOf(false) }
    val holdTimes = remember { longArrayOf(0L, 0L) }
    /** When the first picture came, on the key events' clock. */
    val pictureAt = remember { arrayOfNulls<Long>(1) }
    LaunchedEffect(mediaWork.imageFree) { pictureAt[0] = if (mediaWork.imageFree) SystemClock.uptimeMillis() else null }
    fun holdStep(direction: Int, pressedAt: Long) {
        if (mediaWork.duration <= 0) return
        if (!holding[0] && !TvPlayerRules.holdMaySeek(pressedAt, pictureAt[0])) return
        val now = SystemClock.elapsedRealtime()
        if (!holding[0]) {
            val base = seekTarget ?: mediaWork.position
            holding[0] = true
            holdTimes[0] = now; holdTimes[1] = now
            collector?.cancel()
            holdRan[0] = !mediaWork.inGroup && mediaWork.playsOn
            if (holdRan[0]) runSet(false, "Halten")
            seekTarget = base
            AppLog.writeOut("[Spulen] Halten ${if (direction < 0) "links" else "rechts"}")
        }
        val held = (now - holdTimes[0]) / 1000.0
        val pace = if (held < 2) 10.0 else if (held < 4) 30.0 else 90.0
        val next = (seekTarget ?: mediaWork.position) + direction * pace * (now - holdTimes[1]) / 1000.0
        holdTimes[1] = now
        seekTarget = next.coerceIn(0.0, mediaWork.duration)
        showItem()
    }
    fun holdEnd(jump: Boolean) {
        if (!holding[0]) return
        holding[0] = false
        val target = seekTarget
        markDiscard()
        if (jump && target != null) mediaWork.vault(target)
        if (holdRan[0]) { holdRan[0] = false; if (jump) mediaWork.playOn() else mediaWork.resume() }
        showItem()
    }

    // **Holding OK** (mirrors the phone's hold on the picture, `PlayItem.holdStart`/`holdEnd`, one engine path for both):
    // with the controls hidden and the film playing, OK held for about half a second runs the engine at 2x until the key
    // is released. The chosen speed is never touched. So that a hold cannot pause first, a short press acts on the
    // release (as the phone acts on the tap that ends); a hold swallows its release. The short press only brings
    // the controls (tvOS); the film plays on.
    val okTimer = remember { arrayOfNulls<Job>(1) }
    val okIsDown = remember { booleanArrayOf(false) }
    val okRuns = remember { booleanArrayOf(false) }
    fun okForget() { okIsDown[0] = false; okRuns[0] = false; okTimer[0]?.cancel(); okTimer[0] = null }
    // The end of the title does not close the player under an open menu or while a marker stands on the bar.
    androidx.compose.runtime.SideEffect {
        mediaWork.keepOpen(layerOpen || menuSession.isOpen || seasonSession.isOpen || app.sheet.value != null || seekTarget != null || holding[0])
    }
    val holdWhy = if (layerOpen || menuSession.isOpen || seasonSession.isOpen || seekTarget != null || holding[0] || !mediaWork.running)
        "layer=$layerOpen menu=${menuSession.isOpen} season=${seasonSession.isOpen} marker=${seekTarget != null} run=${holding[0]} running=${mediaWork.running}" else null
    val holdWhyNow by rememberUpdatedState(holdWhy)
    // Whatever takes the picture away from the key ends the hold: a layer or menu, a marker, a pause, another title, leaving the app.
    LaunchedEffect(holdWhy) { if (holdWhy != null) { mediaWork.holdEnd(); okForget() } }
    DisposableEffect(lifeRun) {
        val leave = androidx.lifecycle.LifecycleEventObserver { _, event ->
            if (event == androidx.lifecycle.Lifecycle.Event.ON_PAUSE) { mediaWork.holdEnd(); okForget() }
        }
        lifeRun.addObserver(leave)
        onDispose { lifeRun.removeObserver(leave); mediaWork.holdEnd() }
    }
    fun okDown() {
        okForget()
        okIsDown[0] = true
        okTimer[0] = run.launch {
            delay(500)
            val active = lifeRun.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.RESUMED)
            okRuns[0] = mediaWork.holdStart(holdWhyNow, active)
        }
    }
    /** The release of OK: ends a hold and swallows the key; otherwise it is the short press that waited for it. False if no press is pending. */
    fun okUp(): Boolean {
        if (!okIsDown[0]) return false
        val held = okRuns[0]
        okForget()
        if (held) mediaWork.holdEnd() else showItem()
        return true
    }

    // The core holds the chain ("Schaust du noch?"): the controls show and focus lands on Play (the idle surface, OK plays).
    LaunchedEffect(mediaWork.chainHeldCount) { if (mediaWork.chainHeldCount > 0) { visible = true; touched++; runCatching { remoteHandset.requestFocus() } } }
    val buttonTracks = remember { FocusRequester() }
    val buttonEpisodes = remember { FocusRequester() }
    val buttonSettings = remember { FocusRequester() }
    val offeringFocus = remember { FocusRequester() }
    /** Up with hidden controls: the button attaches late, so it takes focus itself. */
    val topRequest = remember { booleanArrayOf(false) }
    /** Releases the layer's locked exit so focus can be restored. */
    val layersOutput = remember { booleanArrayOf(false) }

    val plan = mediaWork.plan
    val hasEpisodes = plan?.episode == true && plan.seriesIdentifier != null
    // **The first stop of the capsule is Folgen** (when the series or chapters have it), else Untertitel.
    val barFirst = if (hasEpisodes || mediaWork.chapterCount > 0) buttonEpisodes else buttonTracks
    val title = plan?.headerLine?.takeIf { it.isNotEmpty() } ?: plan?.title.orEmpty()
    val meta = plan?.let {
        if (it.episode && it.seasonNr != null && it.episodeNr != null) tvEpisodeMeta(it.seasonNr, it.episodeNr, it.title)
        else if (it.episode) it.subtitle.takeIf { u -> u.isNotEmpty() }
        else it.secondaryLine?.takeIf { n -> n.isNotEmpty() }
    }

    // **No controls before the first frame, only the loader** (tvOS: `firstImagePresent`).
    // Under the full-screen sheets (Untertitel & Ton, Einstellungen) the controls yield (tvOS `controlsPresent`): the sheet carries
    // its own title, and bar, title and meta line showed through its glass.
    val sheetOpen = menuSession.isOpen && (menuSession.kind == de.paulherter.swiftly.MenuKind.Tracks || menuSession.kind == de.paulherter.swiftly.MenuKind.Settings)
    val controlsTarget = visible && mediaWork.imageFree && !layerOpen && !sheetOpen && !mediaWork.midFailed
    // Reduce Motion: the controls leave by the same short crossfade in which the sheet arrives (never a cut with an empty frame).
    val reducedMotion = de.paulherter.swiftly.shared.motionReduced()
    val coverage by de.paulherter.swiftly.design.animateAlphaAsState(
        if (controlsTarget) 1f else 0f,
        if (reducedMotion) de.paulherter.swiftly.shared.Motion.fadeReduced()
        else if (controlsTarget) tween(180, easing = Motion.soft) else tween(340, easing = Motion.soft),
        reducedMotion, "steuerung")
    // The captions stand above the bar while the controls show (the core's rule, as on the phone).
    val barTop = remember { de.paulherter.swiftly.ControlsTop() }
    de.paulherter.swiftly.SubtitleClearanceEffect(mediaWork.player, controlsTarget, barTop, tv = true)
    // While a layer is open the controls stay attached (invisible): the button that opened the layer
    // must be able to take focus on close, **before** the layer goes away.
    // **Also in the frame after closing:** `coverage` is still 0 there and the fade-in only starts.
    // Without `controlsTarget` the controls dropped out for that one frame, the focused button went with
    // them, and focus landed on the bar instead of the button.
    val itemWitnessPresent = coverage > 0.01f || layerOpen || controlsTarget || sheetOpen
    val titleTarget = controlsTarget || folgenShown
    val titleCoverage by de.paulherter.swiftly.design.animateAlphaAsState(if (titleTarget) 1f else 0f,
        if (reducedMotion) de.paulherter.swiftly.shared.Motion.fadeReduced() else tween(200), reducedMotion, "titel")

    fun toTop() {
        val alreadyPresent = coverage > 0.01f
        showItem()
        if (alreadyPresent) runCatching { barFirst.requestFocus() } else topRequest[0] = true
    }

    // The subtitle search closes into the "Untertitel & Ton" sheet (not into the controls): its glass waits for the sheet.
    var searchHandover by remember { mutableStateOf(false) }
    // The running picture under the subtitle search's glass.
    val searchPicture = remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    // The same for the Folgen sheet (tvOS: its own full-screen glass): the running picture, blurred under the tint.
    val folgenPicture = remember { mutableStateOf<androidx.compose.ui.graphics.ImageBitmap?>(null) }
    fun unfoldLayer(which: String) {
        searchHandover = false
        AppLog.writeOut("[Ebene] auf $which")
        layersOutput[0] = false
        seasonChosen = null
        openLayer = which
        touched++
    }
    // **Back from the subtitle search**: one level up, into "Untertitel & Ton" with the focus on its "Untertitel suchen" tool.
    fun searchBack() {
        searchHandover = true
        AppLog.writeOut("[Ebene] suche zurück")
        layersOutput[0] = true
        openLayer = null
        menuSession.tvTool = 2
        menuSession.open(de.paulherter.swiftly.MenuKind.Tracks)
    }
    // **Back to the button that opened the layer**: focus first, then the layer goes.
    fun layerClose() {
        val was = openLayer ?: return
        searchHandover = false
        AppLog.writeOut("[Ebene] zu $was")
        layersOutput[0] = true
        seasonChosen = null
        val target = when (was) { "suche" -> buttonTracks; else -> buttonSettings }
        if (!target.findsTarget()) runCatching { remoteHandset.requestFocus() }
        openLayer = null
        showItem()
        // While the layer is up, the buttons below are locked, so the request above has no effect.
        // Repeat two frames later, when the controls are back.
        run.launch {
            repeat(2) { withFrameNanos { } }
            runCatching { target.requestFocus() }
        }
    }

    // **The overlay** without controls (mirrors `cardPresent`/`offeringLayer`): while shown, it holds focus.
    // Afterwards focus goes to the remote surface, not to a button, also when "Skip intro" hides
    // itself after six seconds.
    val cardPresent = mediaWork.overlay != CoreWords.Einblendung.NOTHING && mediaWork.imageFree && !controlsTarget && !layerOpen && !mediaWork.switches && !mediaWork.midFailed
    // **The next-episode card** (`TVEpisodesCard`): the overlay's countdown case, or while it zooms.
    // With controls open it waits (`OfferingLayer.cardWaitsControls`).
    val episodesCardPresent = mediaWork.cardsSwitch != null || (cardPresent && mediaWork.overlay == CoreWords.Einblendung.CARD)
    LaunchedEffect(episodesCardPresent) {
        if (mediaWork.cardsSwitch == null) AppLog.writeOut(if (episodesCardPresent) "[Karte] erscheint bei ${mediaWork.position.toInt()} s von ${mediaWork.duration.toInt()} s"
                                                         else "[Karte] geht (Zurück oder Steuerung)")
    }
    // From the card the controls stay hidden and focus goes to the idle surface (`focus = .idle`).
    LaunchedEffect(mediaWork.cardsSwitch == null) { if (mediaWork.cardsSwitch == null && !controlsTarget && !layerOpen) runCatching { remoteHandset.requestFocus() } }
    LaunchedEffect(cardPresent) {
        if (cardPresent) {
            runCatching { offeringFocus.requestFocus() }
            delay(80)
            runCatching { offeringFocus.requestFocus() }
            AppLog.writeOut("Angebot: ein (${mediaWork.overlay}), Fokus auf dem Knopf")
        } else if (!controlsTarget && !layerOpen) {
            runCatching { remoteHandset.requestFocus() }
        }
    }
    // **Focus follows the controls** instead of vanishing with them (mirrors `onChange(of: controlsPresent)`):
    // on a fading button, OK would open an invisible layer.
    LaunchedEffect(controlsTarget) {
        if (!controlsTarget && !layerOpen && !cardPresent) runCatching { remoteHandset.requestFocus() }
    }

    // While seeking, the pill makes way for the preview above the bar.
    val offeringPresent = mediaWork.offeringArt != CoreWords.Angebot.NOBODY && mediaWork.offerText.isNotEmpty() && mediaWork.imageFree && !mediaWork.midFailed && !layerOpen
        && !mediaWork.switches && seekTarget == null
        && (mediaWork.overlay != CoreWords.Einblendung.NOTHING || (controlsTarget && mediaWork.offeringArt == CoreWords.Angebot.NEXT && !app.settings.hideNextButton))

    /** The offer button is on screen: not while the next-episode card is there. */
    val offerShown = offeringPresent && mediaWork.overlay != CoreWords.Einblendung.CARD && mediaWork.cardsSwitch == null

    // If the pill disappears under focus (pressed, section over, seeking), focus moves to the surface,
    // otherwise it would be left on nothing.
    var pillHasFocus by remember { mutableStateOf(false) }
    LaunchedEffect(offeringPresent) { if (!offeringPresent && pillHasFocus) runCatching { remoteHandset.requestFocus() } }

    // **Back**: same order as `onExitCommand` on tvOS. The season picker in the episode layer attaches
    // later and therefore goes first.
    BackHandler {
        when {
            // The season list hangs under the Folgen box and answers first, then the box: one level back, then closed (focus returns to its button).
            seasonSession.isOpen -> seasonSession.backOrClose()
            menuSession.isOpen -> menuSession.backOrClose()
            // The layer lies on top, so it answers first; a stale marker must not swallow the press.
            // The subtitle search is a page of "Untertitel & Ton": Back returns to that sheet, on its tool.
            openLayer == "suche" -> { if (seekTarget != null) markDiscard(); searchBack() }
            openLayer != null -> { if (seekTarget != null) markDiscard(); layerClose() }
            // One press clears marker and bar together, otherwise Back seems dead until the bar times out.
            seekTarget != null -> {
                holdEnd(jump = false)
                markDiscard()
                runCatching { remoteHandset.requestFocus() }
                visible = false
                AppLog.writeOut("[Zurück] Marke verworfen, Steuerung aus")
            }
            controlsTarget -> {
                runCatching { remoteHandset.requestFocus() }
                visible = false
                AppLog.writeOut("[Zurück] Steuerung aus")
            }
            cardPresent -> { mediaWork.offeringClose(); AppLog.writeOut("[Angebot] Zurück schließt") }
            else -> mediaWork.finish(close)
        }
    }

    // **Only the bar interprets directions.** `onKeyEvent` on the outer box also receives what a
    // focused button top right does not consume.
    var barFocus by remember { mutableStateOf(false) }
    fun keyButton(e: KeyEvent): Boolean {
        if (layerOpen || !barFocus) return false
        if (e.type != KeyEventType.KeyDown) return false
        when (e.key) {
            Key.DirectionCenter, Key.Enter, Key.NumPadEnter, Key.Spacebar -> {
                if (e.nativeKeyEvent.repeatCount > 0) return true
                val target = seekTarget
                if (target != null) { showItem(); markDiscard(); mediaWork.vault(target) }
                // Playing with the controls hidden: the press waits for the release, a hold of half a second is the 2x hold.
                else if (!controlsTarget && mediaWork.running) okDown()
                // With the controls hidden OK only brings them, it never pauses or plays.
                else if (!controlsTarget) showItem()
                else toggle("Klick")
            }
            Key.DirectionLeft -> if (e.nativeKeyEvent.repeatCount > 0) holdStep(-1, e.nativeKeyEvent.downTime) else scrub(-mediaWork.backS)
            Key.DirectionRight -> if (e.nativeKeyEvent.repeatCount > 0) holdStep(1, e.nativeKeyEvent.downTime) else scrub(mediaWork.preS)
            Key.MediaRewind -> scrub(-mediaWork.backS)
            Key.MediaFastForward -> scrub(mediaWork.preS)
            Key.MediaNext -> if (mediaWork.hasNext) run.launch { mediaWork.nextEpisode() }
            // **With the controls hidden Up goes to the first button, like Down** (tvOS); from the bar there is nothing above.
            Key.DirectionUp -> if (!controlsTarget) toTop() else showItem()
            Key.Menu -> if (mediaWork.imageFree && e.nativeKeyEvent.repeatCount == 0) { showItem(); menuSession.open(de.paulherter.swiftly.MenuKind.Settings) }
            // **Down goes to the pill row under the bar**, also on the first press while the controls are still hidden (tvOS:
            // the row lies under the bar; remaining time or end is the shared setting, not a remote gesture).
            Key.DirectionDown -> toTop()
            else -> return false
        }
        return true
    }

    // **Play/pause applies everywhere in the player** (`onPlayPauseCommand`), also on a button, in a layer, and while nothing holds the
    // focus: the activity hands the key over before the focus is asked ([TvPlayKeys]). Held keys do not repeat.
    fun playKey(n: android.view.KeyEvent): Boolean {
        mediaWork.present()
        if (n.action != android.view.KeyEvent.ACTION_DOWN || n.repeatCount > 0) return true
        when (n.keyCode) {
            android.view.KeyEvent.KEYCODE_MEDIA_PLAY -> runSet(true, "Abspieltaste")
            android.view.KeyEvent.KEYCODE_MEDIA_PAUSE -> runSet(false, "Pausetaste")
            else -> toggle("Wiedergabetaste")
        }
        return true
    }
    val playKeyNow by rememberUpdatedState<(android.view.KeyEvent) -> Boolean> { playKey(it) }
    DisposableEffect(Unit) {
        val taker: (android.view.KeyEvent) -> Boolean = { playKeyNow(it) }
        TvPlayKeys.taker = taker
        onDispose { if (TvPlayKeys.taker === taker) TvPlayKeys.taker = null }
    }

    // The other keys that count whatever has the focus.
    fun playbackKey(e: KeyEvent): Boolean {
        mediaWork.present() // any key: someone is there, the core's chain of automatic episodes starts again
        val k = e.key
        if (e.type == KeyEventType.KeyUp && (k == Key.DirectionCenter || k == Key.Enter || k == Key.NumPadEnter || k == Key.Spacebar) && okUp()) return true
        if (holding[0] && e.type == KeyEventType.KeyUp && (k == Key.DirectionLeft || k == Key.DirectionRight)) { holdEnd(jump = true); return true }
        return false
    }

    CompositionLocalProvider(LocalWithinPanel provides true) {
    Box(Modifier.fillMaxSize().background(Color.Black).onPreviewKeyEvent { playbackKey(it) }) {
    Box(Modifier.fillMaxSize()
            .focusRequester(remoteHandset).onFocusChanged { barFocus = it.isFocused }.focusable().onKeyEvent { keyButton(it) }) {
        AndroidView(factory = { ctx -> android.widget.FrameLayout(ctx).also { area[0] = it; mediaWork.videoArea = it; mediaWork.player.attach(it) } },
                    modifier = Modifier.fillMaxSize())

        // **The "2×" pill while OK is held**: the phone's pill (`HoldPill`) at the top centre, TV sizes.
        de.paulherter.swiftly.HoldPill(mediaWork.holdBoost, Modifier.align(Alignment.TopCenter).zIndex(4f).padding(top = TvTheme.edgeTop)) { TvHoldLabel() }

        if (!mediaWork.imageFree && mediaWork.cardsSwitch == null) {
            Box(Modifier.fillMaxSize().background(Color.Black), contentAlignment = Alignment.Center) {
                if (mediaWork.startVeil == PlayerStartVeil.FAILED) {
                    // **The start failed** (error or the core's start timeout): "Das startet nicht", focus on "Erneut versuchen"
                    // (`startFailedVeil` on tvOS). Back closes as everywhere.
                    val failure = remember { de.paulherter.swiftly.playerFailureWords(playerStartFailure(), mediaWork.formatRefused) }
                    val retryFocus = remember { FocusRequester() }
                    LaunchedEffect(Unit) { delay(80); runCatching { retryFocus.requestFocus() } }
                    TvEmpty(translated(failure.header), translated(failure.text), symbol = Glyph.Warning,
                            button = translated(failure.primary) to { mediaWork.startAgain() },
                            buttonModifier = Modifier.focusRequester(retryFocus),
                            quietButton = translated(failure.quiet) to { mediaWork.finish(close) }, top = 0.dp, disc = false)
                } else TvLoader(size = 34.dp)
            }
        }

        // **Only the ring, no pause glyph**: when paused the bar shows it. Also while the stream is rebuilt
        // after a drop (tvOS: `timeStands || restoring`).
        val stalled = !mediaWork.midFailed && (mediaWork.restoring || (mediaWork.running && (mediaWork.buffers || mediaWork.pictureMissing)))
        var stallShown by remember { mutableStateOf(false) }
        LaunchedEffect(stalled, mediaWork.imageFree) { if (stalled && mediaWork.imageFree) { delay(de.paulherter.swiftly.HOLD_LOADER_MS); stallShown = true } else stallShown = false }
        if (mediaWork.imageFree && mediaWork.cardsSwitch == null && (mediaWork.switches || (stalled && stallShown))) {
            Box(Modifier.align(Alignment.Center)) { TvLoader(size = STALL_RING) }
        }
        // A stall that lasts says so below the ring, as on the phone and the Apple TV (`rememberPlayerHold`: after eight seconds).
        TvStallHint(de.paulherter.swiftly.rememberPlayerHold(
            stalled && mediaWork.imageFree && mediaWork.cardsSwitch == null && !mediaWork.switches, mayHint = true))

        // **With the card up, the scrim dims the picture** as with open controls, and the card sits in front.
        val cardScrim by de.paulherter.swiftly.design.animateAlphaAsState(if (episodesCardPresent && mediaWork.cardsSwitch == null) 1f else 0f,
            if (reducedMotion) de.paulherter.swiftly.shared.Motion.fadeReduced()
            else if (episodesCardPresent) tween(180, easing = Motion.soft) else tween(340, easing = Motion.soft), reducedMotion, "kartenschleier")
        if (cardScrim > 0.01f && !itemWitnessPresent) Box(Modifier.fillMaxSize().graphicsLayer { alpha = cardScrim }.background(PlayerScrim))
        if (!mediaWork.inGroup && (mediaWork.plan?.nextEpisode != null || mediaWork.cardsSwitch != null)) {
            val m = mediaWork.cardsMetrics
            Box(Modifier.fillMaxSize().onPreviewKeyEvent { e ->
                    // Without controls every direction brings them up; the card then waits (gone, countdown paused).
                    val bearing = e.key == Key.DirectionUp || e.key == Key.DirectionDown || e.key == Key.DirectionLeft || e.key == Key.DirectionRight
                    if (!bearing || !episodesCardPresent || mediaWork.cardsSwitch != null) return@onPreviewKeyEvent false
                    if (e.type == KeyEventType.KeyDown) { AppLog.writeOut("[Karte] Richtungstaste holt die Steuerung"); showItem() }
                    true
                }) {
                de.paulherter.swiftly.EpisodeCard(mediaWork, episodesCardPresent, card = { w, h, d ->
                    val width = m.width
                    val height = width * 9f / 16f
                    val x = w / d - TvTheme.edgePage.value - width
                    val y = h / d - TvTheme.edgeTop.value - m.rows - height
                    androidx.compose.ui.geometry.Rect(x * d, y * d, (x + width) * d, (y + height) * d)
                }, focus = offeringFocus) { mediaWork.offeringClose() }
            }
        }

        if (itemWitnessPresent) {
            // The design's one gradient over the whole picture (mirrors `scrim`): .65 black at the top, clear from
            // 32 % to 62 %, .8 black at the bottom.
            Box(Modifier.fillMaxSize().graphicsLayer { alpha = de.paulherter.swiftly.design.parts.SwiftlyVeilCurve.veil(coverage) }.background(PlayerScrim))
        }
        // **The captions above the gradient, below the controls** (r12-r8): inside the video frame they lay under it and came out grey.
        de.paulherter.swiftly.CaptionHost(mediaWork.player, captionArea, shown = mediaWork.imageFree || mediaWork.cardsSwitch != null)
        // Title and episode line together, in px (0 until they stood once); the tech badge starts below them.
        var titleHeight by remember { mutableIntStateOf(0) }
        if (itemWitnessPresent) {
            Box(Modifier.fillMaxSize().graphicsLayer { alpha = coverage }
                    .padding(start = TvTheme.edgePage, end = TvTheme.edgePage, top = TvTheme.edgeTop, bottom = TvPlayerPillMetric.bottom)) {
                val seeks = seekTarget != null
                // **The pill row makes way by a fade, never a cut** (seeking, a menu opening): it was `alpha(0f)` in one frame, three
                // frames before the sheet's own fade began, the brightest element of the picture gone at once.
                val pillsAway = seeks || menuSession.isOpen
                val pillsCoverage by de.paulherter.swiftly.design.animateAlphaAsState(if (pillsAway) 0f else 1f,
                    if (reducedMotion) de.paulherter.swiftly.shared.Motion.fadeReduced() else tween(140, easing = Motion.soft), reducedMotion, "pillenreihe")
                // Room on the left for the title (drawn by `stehender Title`) and the meta line below.
                Row(Modifier.fillMaxWidth().align(Alignment.TopStart), verticalAlignment = Alignment.Top) {
                    Column(Modifier.weight(1f).onSizeChanged { titleHeight = it.height }, verticalArrangement = Arrangement.spacedBy(TvPlayerMetric.titleSpacing)) {
                        Text(title, style = TvPlayerMetric.title, maxLines = 1, modifier = Modifier.alpha(0f))
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            // **In a group the group is shown here**: state, so accent color.
                            val group = if (mediaWork.inGroup) app.gemeinsam.value.group else null
                            if (group != null) GroupsRow(group.name, app.gemeinsam.value.withWhom, TvPlayerMetric.meta.fontSize)
                            else meta?.let { Text(it, style = TvPlayerMetric.meta, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                            if (plan != null && !plan.lossless && plan.method.isNotEmpty()) {
                                Symbol(Glyph.Warning, 12.dp, color = Theme.warning)
                                Text(plan.method, style = TvPlayerMetric.meta, color = Theme.warning, maxLines = 1)
                            }
                        }
                    }
                }
                // Title top left, bar and the pill row at the bottom, nothing between (tvOS `itemWitness`).
                Column(Modifier.align(Alignment.BottomStart).fillMaxWidth()) {
                Box(Modifier.fillMaxWidth().measureControlsTop(barTop)
                        .semantics(mergeDescendants = true) {
                            contentDescription = translated("Abspielstelle")
                            // With chapter: "12:00 / 45:00, chapter name"; the name comes from the server, untranslated.
                            stateDescription = timeText(mediaWork.position) + " / " + timeText(mediaWork.duration) +
                                (if (mediaWork.chapterCount > 0) app.rk.chapterName(mediaWork.position).let { if (it.isEmpty()) "" else ", $it" } else "")
                        }) {
                    TvTimeBar(app, { mediaWork.position }, mediaWork.duration, seekTarget, mediaWork.running, barFocus && controlsTarget, asEnd, mediaWork.chapterCount,
                        mediaWork.trickplayDetail != null, mediaWork.plan?.marks.orEmpty()) { mediaWork.trickplayImage(it) }
                }
                // **The row of labelled pills under the bar** (tvOS `buttonRow`): Folgen (a series or a film with chapters),
                // Untertitel & Ton, Einstellungen, from the left. No X: Back closes. They make way while seeking; under an open
                // sheet they stay attached (invisible) so the button that opened it takes the focus back on close.
                val showsFolgen = hasEpisodes || mediaWork.chapterCount > 0
                // Focus has moved into the sheet the moment it opens: the white focus pill stays as it was while the row fades (`LocalFocusHold`).
                CompositionLocalProvider(de.paulherter.swiftly.design.LocalFocusHold provides menuSession.isOpen) {
                TvPlayerPills(listOfNotNull(
                        if (showsFolgen) TvPill(Glyph.Pile, translated(if (hasEpisodes) "Folgen" else "Kapitel"), buttonEpisodes) {
                            menuSession.open(de.paulherter.swiftly.MenuKind.Folgen) } else null,
                        TvPill(Glyph.Subtitle, translated("Untertitel & Ton"), buttonTracks) { menuSession.open(de.paulherter.swiftly.MenuKind.Tracks) },
                        TvPill(Glyph.SliderControl, translated("Einstellungen"), buttonSettings) { menuSession.open(de.paulherter.swiftly.MenuKind.Settings) }),
                    Modifier.padding(top = TvPlayerPillMetric.top).graphicsLayer { alpha = pillsCoverage }
                        .onPreviewKeyEvent { e ->
                            if (e.type == KeyEventType.KeyDown) showItem()
                            when (e.key) {
                                Key.DirectionUp -> { if (e.type == KeyEventType.KeyDown) runCatching { remoteHandset.requestFocus() }; true }
                                Key.DirectionDown -> true
                                else -> false
                            }
                        },
                    // Right of the last pill lies the offer button, while there is one.
                    end = if (offerShown) offeringFocus else null)
                }
                LaunchedEffect(Unit) {
                    if (topRequest[0]) {
                        topRequest[0] = false
                        repeat(5) { if (barFirst.findsTarget()) return@LaunchedEffect; delay(TvTheme.focusDeadline) }
                    }
                }
                }
            }
        }

        // **The offer button** at the right end of the button row, in the same place with and without controls (tvOS `offeringLayer`).
        // Reduce Motion: the plain `AnimatedVisibility` takes the system's zero duration scale and cuts; the fade layer does not.
        val offerHost: @Composable (@Composable () -> Unit) -> Unit = { body ->
            if (reducedMotion) SwiftlyFadeLayer(offerShown, Modifier.align(Alignment.BottomEnd), de.paulherter.swiftly.shared.Motion.fadeReduced()) { body() }
            else AnimatedVisibility(visible = offerShown, modifier = Modifier.align(Alignment.BottomEnd),
                enter = fadeIn(tween(180, easing = Motion.soft)), exit = fadeOut(tween(340, easing = Motion.soft))) { body() }
        }
        offerHost {
            Box(Modifier.padding(end = TvTheme.edgePage, bottom = TvPlayerPillMetric.bottom)
                    .onFocusChanged { pillHasFocus = it.hasFocus }
                    .onPreviewKeyEvent { e ->
                        val bearing = e.key == Key.DirectionUp || e.key == Key.DirectionDown || e.key == Key.DirectionLeft || e.key == Key.DirectionRight
                        if (!bearing) return@onPreviewKeyEvent false
                        if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent true
                        if (!controlsTarget) {
                            // Without controls every direction brings them up. A card is thereby dismissed; a skip button
                            // stays.
                            AppLog.writeOut("Angebot: Richtungstaste holt die Steuerung")
                            showItem()
                            runCatching { remoteHandset.requestFocus() }
                        } else when (e.key) {
                            Key.DirectionUp -> { showItem(); runCatching { remoteHandset.requestFocus() } }
                            Key.DirectionLeft -> { showItem(); runCatching { buttonSettings.requestFocus() } }
                            else -> {}
                        }
                        true
                    }) {
                val skipShare = mediaWork.buttonCountdown
                TvOfferingPill(mediaWork.offerText,
                    share = skipShare,
                    seconds = skipShare?.let { kotlin.math.ceil((1 - it) * de.paulherter.swiftly.SKIP_BUTTON_SECONDS).toInt() },
                    running = mediaWork.running, length = de.paulherter.swiftly.SKIP_BUTTON_SECONDS,
                    modifier = Modifier.focusRequester(offeringFocus)) {
                    AppLog.writeOut("Angebot: gedrückt (${mediaWork.offeringArt})")
                    mediaWork.offeringRun()
                }
            }
        }

        // **What happens in the group, briefly on top**, so nobody wonders why the film stopped.
        val event = if (mediaWork.inGroup) app.gemeinsam.value.event else null
        val rememberedEvent = remember { arrayOfNulls<SharedEvent>(1) }
        event?.let { rememberedEvent[0] = it }
        val eventBody: @Composable () -> Unit = {
            rememberedEvent[0]?.let { e -> androidx.compose.runtime.key(e.id) { GroupsEvent(e, style = TvTheme.body, symbolText = 20.dp, height = 56.dp) } }
        }
        val eventSpot = Modifier.align(Alignment.TopCenter).padding(top = TvTheme.edgeTop + TvPlayerMetric.button + TvTheme.tileSpacing)
        if (reducedMotion) SwiftlyFadeLayer(event != null, eventSpot, de.paulherter.swiftly.shared.Motion.fadeReduced()) { eventBody() }
        else AnimatedVisibility(event != null, eventSpot, enter = fadeIn(tween(180, easing = Motion.soft)), exit = fadeOut(tween(340, easing = Motion.soft))) { eventBody() }
        // A group message (`SyncPlayError`): taken here, so the page below does not show it too; it stands at the top (see the end of this box).
        val sharedError = app.sharedError.value
        var groupNote by remember { mutableStateOf<String?>(null) }
        LaunchedEffect(sharedError) { sharedError?.let { groupNote = it; app.sharedError.value = null } }

        mediaWork.hint?.let {
            Text(it, style = TvTheme.body.copy(textAlign = androidx.compose.ui.text.style.TextAlign.Center), color = Theme.font,
                 // Above the bar, so it never covers the button row.
                 modifier = Modifier.align(Alignment.BottomCenter).padding(start = 96.dp, end = 96.dp, bottom = TvPlayerPillMetric.bottom + TvPlayerPillMetric.height +
                         TvPlayerPillMetric.top + TvPlayerMetric.bar + TvPlayerMetric.overBar)
                     .background(Color.Black.copy(alpha = 0.6f), CircleShape).padding(horizontal = 14.dp, vertical = 8.dp))
        }

        // **The tech badge**: takes neither focus nor input. It starts below the title line and **slides
        // with the controls**: with controls hidden it moves up to where they were. Movement instead of
        // fade, 0.2 s easeInOut; with reduced motion it jumps.
        if (app.settings.techBadge && mediaWork.techFixed.isNotEmpty()) {
            val reduced = motionReduced()
            val up by animateFloatAsState(if (controlsTarget) 0f else 1f,
                if (reduced) snap() else tween(200, easing = EaseInOut), label = "technikschild")
            val top = tvTechTop(with(LocalDensity.current) { titleHeight.toDp() })
            val distance = with(LocalDensity.current) { (top - TvTheme.edgeTop).toPx() }
            TechBadge(mediaWork.techFixed, mediaWork.techLive, { mediaWork.position }, mediaWork.duration,
                app.settings.techBadgeMeasure, far = true,
                Modifier.align(Alignment.TopStart)
                    .padding(start = TvTheme.edgePage, top = top)
                    .offset { IntOffset(0, -(up * distance).roundToInt()) })
        }

        // The page goes by itself when the server is back (F-651): its button had the focus, the remote needs it again.
        val midFailedBefore = remember { booleanArrayOf(false) }
        LaunchedEffect(mediaWork.midFailed) {
            if (midFailedBefore[0] && !mediaWork.midFailed) barTake()
            midFailedBefore[0] = mediaWork.midFailed
        }
        // **The stream broke off** (tvOS `midFailure`): the core's words over the dimmed last picture, focus on "Erneut versuchen". Back closes.
        if (mediaWork.midFailed && mediaWork.imageFree) {
            val failure = remember { de.paulherter.swiftly.playerFailureWords(playerMidFailure(), mediaWork.formatRefused) }
            val retryFocus = remember { FocusRequester() }
            var retryHas by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) {
                if (menuSession.isOpen) menuSession.close()
                if (openLayer != null) layerClose()
                if (seekTarget != null) markDiscard()
                visible = false
                // The controls that just left hand the focus to the picture once more: ask again until the button has it.
                for (wait in listOf(80L, 250L, 600L)) { delay(wait); if (!retryHas) runCatching { retryFocus.requestFocus() } }
            }
            Box(Modifier.fillMaxSize().background(PlayerScrim), contentAlignment = Alignment.Center) {
                TvEmpty(translated(failure.header), translated(failure.text), symbol = Glyph.Warning,
                        button = translated(failure.primary) to { runCatching { remoteHandset.requestFocus() }; mediaWork.midAgain() },
                        buttonModifier = Modifier.focusRequester(retryFocus).onFocusChanged { retryHas = it.hasFocus },
                        quietButton = translated(failure.quiet) to { mediaWork.finish(close) }, top = 0.dp, disc = false)
            }
        }

        // **The menus**: the core builds every level; the box takes the capsule's place (the season box hangs under the pill).
        TvPlayerMenuLayer(menuSession, { de.paulherter.swiftly.playerMenus(app, mediaWork, menuSession, emptyList(), seasonList, seasonShown) },
            playing = { mediaWork.player.isPlaying }, copy = { first -> mediaWork.player.sheetPicture(first) },
            press = { a ->
                de.paulherter.swiftly.playerMenuPress(app, mediaWork, menuSession, run, close, emptyList(), { seasonChosen = it },
                    { unfoldLayer("suche") }, {}, a,
                    // **"Gemeinsam schauen" from the player** (tvOS `.startTogether`): the menu closes and the create card lies over
                    // the player; the player takes no focus meanwhile (the panel holds it and answers Back).
                    together = {
                        togetherOpen[0] = true
                        mediaWork.plan?.let { p -> tvCreateOpen(app, p.itemId, p.headerLine?.takeIf { it.isNotEmpty() } ?: p.title) }
                    })
            })
        TvPlayerMenuLayer(seasonSession, { de.paulherter.swiftly.playerMenus(app, mediaWork, seasonSession, emptyList(), seasonList, seasonShown) },
            press = { a -> de.paulherter.swiftly.playerMenuPress(app, mediaWork, seasonSession, run, close, emptyList(), { seasonChosen = it },
                { unfoldLayer("suche") }, {}, a, together = {}) })
        val lastKind = remember { arrayOfNulls<de.paulherter.swiftly.MenuKind>(1) }
        LaunchedEffect(menuSession.isOpen, menuSession.kind) {
            val k = menuSession.kind
            if (menuSession.isOpen && k != null) {
                lastKind[0] = k
                if (k == de.paulherter.swiftly.MenuKind.Folgen) { layersOutput[0] = false; seasonChosen = null }
                menuSession.tracksArrived = { mediaWork.player.tracksArrived }
                menuSession.pictureShown = { mediaWork.player.picturesShown }
                menuSession.audioSelected = mediaWork.audioSelectedId(); menuSession.subtitleSelected = mediaWork.player.spuTrack
            } else if (!menuSession.isOpen) {
                // **Closing a menu returns focus to the capsule button that opened it**, never to the timeline.
                val target = when (lastKind[0]) {
                    de.paulherter.swiftly.MenuKind.Tracks -> buttonTracks; de.paulherter.swiftly.MenuKind.Settings -> buttonSettings
                    de.paulherter.swiftly.MenuKind.Folgen -> buttonEpisodes; else -> null }
                // The Folgen box lies in a closed focus group; it lets focus out now.
                if (lastKind[0] == de.paulherter.swiftly.MenuKind.Folgen) layersOutput[0] = true
                // **Focus goes back to the capsule button twice**: once as the box closes, and again when the box has left the
                // composition (`kind` null): its focused row disappearing used to drop focus to the idle surface, so the
                // next Left + OK did nothing.
                if (k == null) lastKind[0] = null
                // The watch-together card over the player holds the focus while it is open; it returns to the button below.
                if (target != null && app.sheet.value == null) { showItem(); focusPut(target) }
            }
        }
        // The card closed: the focus goes back to the Einstellungen button it came from.
        LaunchedEffect(app.sheet.value == null) {
            if (app.sheet.value == null && togetherOpen[0]) { togetherOpen[0] = false; delay(TvTheme.focusDeadline); showItem(); focusPut(buttonSettings) }
        }

        // **The layers**: full screen over the picture, closed focus group: focus stays inside until
        // Back closes it.
        var lastLayer by remember { mutableStateOf("folgen") }
        de.paulherter.swiftly.design.parts.RunPlayerBackdrop(folgenShown, folgenPicture, { mediaWork.player.isPlaying }) { first -> mediaWork.player.sheetPicture(first) }
        de.paulherter.swiftly.design.parts.RunPlayerBackdrop(openLayer == "suche", searchPicture, { mediaWork.player.isPlaying }) { first -> mediaWork.player.sheetPicture(first) }
        LaunchedEffect(openLayer, folgenShown) { if (openLayer != null) lastLayer = openLayer!! else if (folgenShown) lastLayer = "folgen" }
        // The Folgen box opens and closes with the motion of the other menu boxes; the search layer keeps its plain fade.
        // **The search glass is the card, the sheet crossfades over it.** Back from the subtitle search hands over to "Untertitel & Ton"
        // (a sheet drawn above this host): the glass stays fully up until the sheet is in, then goes. Fading it out at once showed the
        // film at full brightness for two frames (the sheet starts at alpha 0, one frame after it is mounted).
        LaunchedEffect(layerOpen) { if (layerOpen) searchHandover = false }
        val layerBody: @Composable () -> Unit = {
            @OptIn(ExperimentalComposeUiApi::class)
            Box(Modifier.fillMaxSize()
                    // **Open for a panel above** (tile menu of an episode): otherwise `Cancel` would lock its
                    // `requestFocus` too, it would show without focus, and OK would go to the tile below.
                    // **Open for the season box too** (it is drawn outside this group): `Cancel` made its first-row `requestFocus`
                    // fail, so the box showed but focus stayed on the Staffel button and DOWN went to the Folge 1 card.
                    .focusProperties { exit = { if (layersOutput[0] || app.sheet.value != null || seasonSession.isOpen) FocusRequester.Default else FocusRequester.Cancel } }
                    .focusGroup()) {
                // **No blur:** VLC draws into a `SurfaceView`, which the system composites separately, so a
                // `RenderEffect` does not reach it (same as on the phone, `Ebenengrund` in PlayerPage.kt).
                // Substitute: pure black, 80 %.
                val shownLayer = openLayer ?: if (folgenShown) "folgen" else lastLayer
                // The subtitle search brings the sheets' own full-screen glass; the Folgen layer has its own, and when it is closing no scrim may
                // appear (it came in at full strength the frame the layer started to fade: the whole picture dipped, measured r4-c0).
                if (openLayer != null && shownLayer != "suche") Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.8f)))
                when (shownLayer) {
                    "suche" -> TvSearchLayer(mediaWork, searchPicture) { layerClose() }
                    "folgen" -> plan?.takeIf { hasEpisodes || mediaWork.chapterCount > 0 }?.let { p ->
                        val chapterList = remember(mediaWork.chapterCount) { de.paulherter.swiftly.chapterListRead(app.rk.chapterList(mediaWork.position)) }
                        TvEpisodesLayer(app, p, hasEpisodes, title, folgenPicture, layerOpen && !searchHandover, reducedMotion, seasonSession, seasonChosen, { l, sel -> seasonList = l; seasonShown = sel },
                                chapterList, { mediaWork.trickplayImage(it) }, { at -> menuSession.close(); mediaWork.vault(at) }) { f ->
                            menuSession.close()
                            // Choosing the running episode means: keep watching.
                            if (f.id != p.itemId) run.launch { mediaWork.episodeSelect(f.id) }
                        }
                    }
                }
            }
        }
        // While the layer fades out its rows keep their focus look (`LocalFocusHold`): focus is already back on the button, and the
        // white row ("Deutsch") went out in one frame while the list was still fully there.
        val heldLayerBody: @Composable () -> Unit = { CompositionLocalProvider(de.paulherter.swiftly.design.LocalFocusHold provides !layerOpen) { layerBody() } }
        if (reducedMotion) SwiftlyFadeLayer(layerOpen, Modifier.fillMaxSize(), de.paulherter.swiftly.shared.Motion.fadeReduced(),
                instantIn = openLayer == "suche", holdMs = if (searchHandover) 200 else 0) { heldLayerBody() }
        else AnimatedVisibility(visible = layerOpen,
                enter = fadeIn(tween(200, easing = menuCloseCurve)),
                exit = if (searchHandover) fadeOut(tween(40, delayMillis = 450))
                       else fadeOut(tween(140, easing = menuCloseCurve))) { heldLayerBody() }

        // **The title top left, one layer above everything**; it stays when the episode layer is open.
        if (titleCoverage > 0.01f) {
            Row(Modifier.fillMaxWidth().graphicsLayer { alpha = titleCoverage }
                    .padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.edgeTop)) {
                Text(title, style = TvPlayerMetric.title, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.weight(1f))
            }
        }

        // What went wrong in "Gemeinsam schauen": the pages' strip at the top edge (tvOS `SwiftlyToast`), above everything.
        groupNote?.let { TvHintStrip(it, Modifier.align(Alignment.TopCenter).padding(top = TvTheme.edgeTop)) { groupNote = null } }
    }
    }
    }
}

/** The word of the "2×" pill at the TV's sizes. */
@Composable
private fun TvHoldLabel() {
    Row(Modifier.clip(CircleShape).background(Theme.reason.copy(alpha = 0.82f)).padding(horizontal = TvPlayerMetric.holdSide, vertical = TvPlayerMetric.holdTop),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {   // token-lint: allow icon-to-text gap of the 2x pill, no token has 5
        Symbol(Glyph.DoubleSpeed, TvPlayerMetric.holdIcon, color = Theme.font, filled = true)
        Text("2×", style = Theme.tile.copy(fontSize = TvPlayerMetric.previewTime, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum"),
             color = Theme.font, maxLines = 1)
    }
}

/**
 * Player dimensions on TV: `Playermass` in `Sources/tvOS/PlayerLayers.swift`, halved
 * (tvOS works in 1920 pt width, Android TV in 960 dp).
 */
private object TvPlayerMetric {
    val title = TvTheme.titleLarge.copy(letterSpacing = (-0.6).sp)
    val meta = TvTheme.small
    /** The row's times and the chapter's name: 26 pt regular in the app's face, tabular (tvOS `timeToken`). */
    val time = TvTheme.tileCaption.copy(letterSpacing = 0.sp, fontFeatureSettings = "tnum")
    val previewTime = 15.sp
    /** The "2×" pill of the OK hold: the phone's capsule, one step larger for three meters. */
    val holdIcon = 14.dp
    val holdSide = 14.dp
    val holdTop = 7.dp
    val titleSpacing = 5.dp
    val button = 44.dp
    val buttonSpacing = 4.dp
    val overBar = 14.dp
    val bar = 16.dp
    /** Bottom edge of the player: 90 pt. */
    val bottom = 45.dp
    val column = 250.dp
    val columnSpacing = 57.dp
    /** For when the columns would not otherwise fit (settings with quality or group). */
    val columnsSpacingNarrow = 20.dp
    val columnsTop = 106.dp
    /** Layers column (tvOS 1.1): heading 36/700 (18 sp), gap 16 pt, rows 72 pt, delay block 28 pt below the last row. */
    val heading = 18.sp
    val headingGap = 8.dp
    val rowHeight = 36.dp
    val delayTop = 14.dp
    /** Row inset 20 pt, so heading, row and delay share one text edge; 40 pt bleed keeps the lifted focus row unclipped. */
    val inset = 10.dp
    val bleed = 20.dp
    fun iconRail(count: Int) = button * count + buttonSpacing * (count - 1)
}

/** The ring over a stalled picture (tvOS: 86 pt). */
private val STALL_RING = 43.dp

/** "Verbindung unterbrochen" below the ring in the middle, never on it; no focus and no button (tvOS `connectionHint`). */
@Composable
internal fun TvStallHint(hold: de.paulherter.swiftly.PlayerHold) {
    de.paulherter.swiftly.design.SwiftlyVisibility(hold == de.paulherter.swiftly.PlayerHold.HINT, Modifier.fillMaxSize(),
        enter = androidx.compose.animation.fadeIn(tween(200)), exit = androidx.compose.animation.fadeOut(tween(200))) {
        Box(Modifier.fillMaxSize()) {
            Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().fillMaxHeight(0.5f)
                    .padding(top = STALL_RING / 2 + SwiftlyTokens.Spacing.xl.dp), contentAlignment = Alignment.TopCenter) {
                de.paulherter.swiftly.ConnectionHint(TvTheme.corner)
            }
        }
    }
}

/** Loading ring for the TV picture: larger than on the phone, read from three meters. */
@Composable
private fun TvLoader(size: androidx.compose.ui.unit.Dp) {
    de.paulherter.swiftly.Loader(size = size, strength = if (size > 40.dp) 3.5.dp else 3.dp)
}

/** The countdown line of the skip pill. */
private val offerLine = Color(16, 16, 16).copy(alpha = 0.35f)

/**
 * **The skip pill** (`PillsStyle` on tvOS): at rest a dark surface with white text, focused a white
 * surface with dark text and magnifier, like the icon buttons. The countdown is a line along its bottom
 * edge; in the player the accent color belongs only to the bar's handle.
 */
@Composable
private fun TvOfferingPill(text: String, share: Double?, seconds: Int?, running: Boolean, length: Double,
                            modifier: Modifier = Modifier, perform: () -> Unit) {
    val fillContent = de.paulherter.swiftly.continuousFill(share, running, length)
    // A capsule like tvOS `PillsStyle` and the neighbour pills (`TvPlayerPill`), not a rounded rectangle.
    val form = androidx.compose.foundation.shape.CircleShape
    FocusArea(modifier = modifier.semantics(mergeDescendants = true) {
        if (seconds != null) stateDescription = translated("Startet in %lld Sekunden", seconds)
    }, magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        // **No shadows**, also not under the skip pill: a soft shadow turns to mud at three
        // meters, and it would be the only platform with shadows. Focus is the white surface alone, it does not grow (16.12.).
        val font = if (focus) Theme.reason else Theme.font
        Row(Modifier.height(36.dp).clip(form).background(if (focus) TvTheme.focusWhite else Color.Black.copy(alpha = 0.55f))
                .drawBehind {
                    val line = 3.dp.toPx()
                    if (share != null) drawRect(offerLine, topLeft = androidx.compose.ui.geometry.Offset(0f, size.height - line),
                        size = androidx.compose.ui.geometry.Size(size.width * fillContent, line))
                }
                .padding(horizontal = 18.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Symbol(Glyph.Skip, 14.dp, color = font, strength = Strength.Semibold)
            Text(text, style = de.paulherter.swiftly.design.parts.partFont(de.paulherter.swiftly.design.SwiftlyPending.tvSkipLabel), color = font, maxLines = 1)
        }
    }
}

// Clamp with the sheet width even while fetching a new sheet. Only the time is drawn on a miss.
internal fun tvPreviewCenter(target: Int, track: Int, contentWidth: Int, reservedWidth: Int): Int {
    val half = maxOf(contentWidth, reservedWidth) / 2
    return target.coerceIn(half, maxOf(track - half, half))
}

/**
 * Time, bar, time left; mirrors `TimeBar` in `Sources/tvOS/PlayerScreen.swift`. **Not a focus
 * target**: the remote is evaluated on the surface, the bar only draws the state. When paused the
 * pause glyph stands beside the bar; it and both times keep their room, so the bar never moves. While seeking the bar thickens, the handle appears in accent color,
 * above it the trickplay image with the target time (without trickplay only the time).
 */
@Composable
private fun TvTimeBar(app: SwiftlyApplication, position: () -> Double, duration: Double, mark: Double?, running: Boolean, focused: Boolean, asEnd: Boolean,
                         chapterCount: Int, hasTrickplay: Boolean, marks: List<Double> = emptyList(),
                         preview: (Double) -> android.graphics.Bitmap?) {
    val seeks = mark != null
    // `position` is a lambda: it is read here, not on every tick in the whole player.
    val now = position()
    val shown = mark ?: now
    fun share(s: Double): Float = if (duration > 0) (s / duration).coerceIn(0.0, 1.0).toFloat() else 0f
    val ride = tvTween<Float>(TV_SELECT_MS)
    val handleScale by animateFloatAsState(if (seeks) 1f else 0.4f, ride, label = "griffSkala")
    val handleCoverage by animateFloatAsState(if (seeks) 1f else 0f, ride, label = "griffDeckung")
    val digits = TvPlayerMetric.time

    Row(Modifier.fillMaxWidth().height(TvPlayerMetric.bar), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        // The room of the longest time (the title's own length, digits as 8) and of the pause glyph is kept from the first second to
        // the last: on pause and play only the glyph fades, times and bar stand still (tvOS `SwiftlyPlayerTimeRow`).
        val widest = remember(duration) { timeText(duration).map { if (it.isDigit()) '8' else it }.joinToString("") }
        val signShown by animateFloatAsState(if (running) 0f else 1f, ride, label = "pausezeichen")
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box {
                Text(widest, Modifier.graphicsLayer { alpha = 0f }.clearAndSetSemantics {}, style = digits, maxLines = 1)
                Text(timeText(now), style = digits, color = Theme.font, maxLines = 1)
            }
            Symbol(Glyph.Pause, 13.dp, Modifier.padding(start = 8.dp).graphicsLayer { alpha = signShown }, color = Theme.font, strength = Strength.Medium)
        }
        BoxWithConstraints(Modifier.weight(1f).fillMaxHeight(), contentAlignment = Alignment.CenterStart) {
            val width = maxWidth
            val state = share(now)
            val target = share(shown)
            // **One segment per chapter** (mirrors `ChapterMask`): the core computes gaps and too-narrow cuts
            // (`ChapterBar`); without chapters one segment across the full width. While seeking only the
            // segment containing the target rises to 6, the others stay at 4. Gap size as on the phone: tvOS
            // uses 4 pt at an 8 pt bar, here 2 dp at 4 dp.
            val bar = remember(chapterCount, duration, width) {
                chapterBarRead(app.rk.chapterBar(duration, width.value.toDouble(), ChapterMass.minWidth, ChapterMass.gap))
            }
            // Under the focus the piece that plays stands up too, and the track is a step lighter (tvOS `SwiftlyProgressTrack`).
            val elevated = TvPlayerRules.pieceRaised(seeks, focused) { app.rk.chapterPiece(target.toDouble(), duration, width.value.toDouble(), ChapterMass.minWidth).toInt() }
            val lighter = if (focused || seeks) SwiftlyTokens.Colors.trackQuiet.color else Color.Transparent
            val fromState = width * minOf(state, target)
            Box(Modifier.fillMaxSize().swiftlyCuttable(), contentAlignment = Alignment.CenterStart) {
            bar.pieces.forEachIndexed { i, piece ->
                key(i) {
                    val stripe by animateDpAsState(if (i == elevated) 7.dp else 5.dp, tvTween(TV_SELECT_MS), label = "balken")
                    Box(Modifier.offset(x = piece.x.dp).width(piece.width.dp).height(stripe)
                        .clip(CircleShape).background(SwiftlyTokens.Colors.playerTrack.color).background(lighter)) {
                        // Up to the actual position: that part has been seen.
                        Box(Modifier.width((fromState - piece.x.dp).coerceIn(0.dp, piece.width.dp)).fillMaxHeight().background(Theme.font))
                        // The span between position and target: how far from here the seek lands.
                        if (seeks) Box(Modifier.offset(x = fromState - piece.x.dp).width(width * abs(target - state)).fillMaxHeight()
                            .background(Color.White.copy(alpha = 0.55f)))
                    }
                }
            }
            // **Section boundaries as gaps** (tvOS `sectionLimits`): where the intro ends and the outro begins. Cut through track, bar and
            // stretch, as wide as between two chapters, so the film shows in them; none right at an edge, it would read as fraying.
            if (duration > 0) marks.map { it / duration }.filter { it > 0.01 && it < 0.99 }.forEach { spot ->
                val gap = ChapterMass.gap.dp
                Box(Modifier.offset(x = width * spot.toFloat() - gap / 2).width(gap).height(9.dp).swiftlyGap())
            }
            }
            Box(Modifier.offset(x = width * target - 9.dp).size(18.dp)
                    .graphicsLayer { scaleX = handleScale; scaleY = handleScale; alpha = handleCoverage }
                    .background(Theme.accent, CircleShape))
            if (seeks) {
                val image = preview(shown)
                val imageWidth = 200.dp
                // Bottom edge just above the bar, horizontally above the handle; at the edges the box stays
                // fully on the bar.
                Column(Modifier.align(Alignment.TopStart).layout { measurable, _ ->
                        val p = measurable.measure(Constraints())
                        layout(0, 0) {
                            val total = width.roundToPx()
                            val reserved = if (hasTrickplay) imageWidth.roundToPx() else 0
                            val x = tvPreviewCenter((total * target).roundToInt(), total, p.width, reserved) - p.width / 2
                            p.place(x, -p.height - 4.dp.roundToPx())
                        }
                    },
                    horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    val previewShape = smoothRoundedShape(tvDp(SwiftlyTokens.Radius.control))
                    image?.let {
                        Image(it.asImageBitmap(), contentDescription = null, contentScale = ContentScale.Crop,
                            modifier = Modifier.size(imageWidth, 112.5.dp).clip(previewShape)
                                .border(TvSpec.hairline / 2, SwiftlyTokens.Colors.glassEdge.color, previewShape))
                    }
                    // **With a chapter its name precedes the time**, on one line and at most as wide as the thumbnail;
                    // a long name is truncated, never the time.
                    val name = if (chapterCount > 0) app.rk.chapterName(shown) else ""
                    Row(Modifier.widthIn(max = imageWidth).background(SwiftlyTokens.Colors.playerLabelSurface.color, CircleShape).padding(horizontal = 4.dp, vertical = 1.5.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterHorizontally)) {
                        if (name.isNotEmpty()) {
                            Text(name, style = TvPlayerMetric.time.copy(fontFeatureSettings = null), color = Theme.font, maxLines = 1,
                                 overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                        }
                        Text(timeText(shown), style = TvPlayerMetric.time.copy(fontSize = TvPlayerMetric.previewTime, fontWeight = FontWeight.SemiBold), color = Theme.font, maxLines = 1)
                    }
                }
            }
        }
        val rest = (duration - now).coerceAtLeast(0.0)
        val context = LocalContext.current
        val text = if (asEnd) translated("Endet um %@",
            android.text.format.DateFormat.getTimeFormat(context).format(java.util.Date(System.currentTimeMillis() + (rest * 1000).toLong())))
            else "−" + timeText(rest)
        val widestRest = remember(widest, asEnd) {
            if (asEnd) translated("Endet um %@", android.text.format.DateFormat.getTimeFormat(context)
                .format(java.util.GregorianCalendar(2000, 0, 1, 22, 58).time).map { if (it.isDigit()) '8' else it }.joinToString(""))
            else "−$widest"
        }
        Box(contentAlignment = Alignment.CenterEnd) {
            Text(widestRest, Modifier.graphicsLayer { alpha = 0f }.clearAndSetSemantics {}, style = digits, maxLines = 1)
            Text(text, style = digits, color = Theme.font, maxLines = 1)
        }
    }
}

// MARK: Layers (mirrors tvOS `PlayerLayers.swift`)

/** Puts focus into a layer: the first request often falls into the pass that attaches the target. */
private suspend fun focusPut(target: FocusRequester) {
    repeat(6) { if (target.findsTarget()) return; delay(TvTheme.focusDeadline) }
}

/** Width of a `Wahlspalte`, set by `ColumnsRail` so all columns fit. */
private val LocalColumnsWidth = compositionLocalOf { TvPlayerMetric.column }

/**
 * Columns side by side, centered; at the bottom they end at the screen edge, overflow scrolls.
 * **All columns are on screen.** Four or five columns of 250 dp are wider than the TV (960 dp);
 * the row ran off to the right and `Row` gave the last columns no width, so focus never arrived.
 * If they do not fit, the row tightens and the columns get narrower.
 */
@Composable
private fun ColumnsRail(count: Int, content: @Composable RowScope.() -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage).padding(top = TvPlayerMetric.columnsTop)) {
        val n = count.coerceAtLeast(1)
        val broad = TvPlayerMetric.column * n + TvPlayerMetric.columnSpacing * (n - 1)
        val spacing = if (broad <= maxWidth) TvPlayerMetric.columnSpacing else TvPlayerMetric.columnsSpacingNarrow
        val width = minOf(TvPlayerMetric.column, (maxWidth - spacing * (n - 1)) / n)
        CompositionLocalProvider(LocalColumnsWidth provides width) {
            // Left-aligned from the page margin (tvOS 1.1), no longer centred.
            Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(spacing, Alignment.Start), content = content)
        }
    }
}

/** Fixed heading, only the rows below scroll; by focus, each column on its own. */
@Composable
private fun SelectionColumn(title: String, list: LazyListState, content: LazyListScope.() -> Unit) {
    Column(Modifier.width(LocalColumnsWidth.current).fillMaxHeight()) {
        // 36 / 700 / -0.6 pt (18 sp, -0.3 sp) in a 1.15 line box, 16 pt above the rows.
        Text(title, style = TvTheme.subpageTitle.copy(fontSize = TvPlayerMetric.heading, fontWeight = FontWeight.Bold,
                                                       letterSpacing = (-0.3).sp),
             color = Theme.font, maxLines = 1,
             modifier = Modifier.height(TvPlayerMetric.heading.value.dp * 1.15f).semantics { heading() })
        Spacer(Modifier.height(TvPlayerMetric.headingGap))
        // The list is widened by the bleed on both sides and its content pushed back in.
        val bleed = with(LocalDensity.current) { TvPlayerMetric.bleed.roundToPx() }
        LazyColumn(Modifier.weight(1f).focusGroup().layout { measurable, c ->
                       val w = c.maxWidth + 2 * bleed
                       val p = measurable.measure(c.copy(minWidth = w, maxWidth = w))
                       layout(c.maxWidth, p.height) { p.place(-bleed, 0) }
                   }, state = list, verticalArrangement = Arrangement.spacedBy(0.dp),
                   contentPadding = PaddingValues(start = TvPlayerMetric.bleed, end = TvPlayerMetric.bleed,
                                                  bottom = TvTheme.edgeTop + 30.dp), content = content)
    }
}

/**
 * Checkmark and name (`LayersRowStyle`). Focus is a white row with dark semibold text, wide magnifier and
 * lift; otherwise selected is white semibold, the rest quiet medium. Row 72 pt, check 30 in a 32 slot, gap 20.
 */
@Composable
private fun LayersRow(text: String, selected: Boolean, modifier: Modifier = Modifier, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth().semantics { this.selected = selected }, magnifier = TvTheme.focusPillMagnifier,
              lift = true, liftCorner = TvTheme.corner, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().height(TvPlayerMetric.rowHeight)
                .background(if (focus) TvTheme.focusWhite else Color.Transparent, smoothRoundedShape(TvTheme.corner))
                .padding(horizontal = TvPlayerMetric.inset),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            val color = if (focus) Theme.reason else if (selected) Theme.font else Theme.fontQuiet
            Box(Modifier.width(16.dp), contentAlignment = Alignment.Center) {
                if (selected) Symbol(Glyph.Checkmark, 15.dp, color = color, strength = Strength.Semibold)
            }
            // Track names come from the file, verbatim.
            // A name that does not fit runs through while focused (tvOS `Marquee`), otherwise it truncates.
            @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
            Text(text, style = TvTheme.body.copy(fontWeight = if (selected || focus) FontWeight.SemiBold else FontWeight.Medium),
                 color = color, maxLines = 1, softWrap = false,
                 overflow = if (focus && !motionReduced()) TextOverflow.Clip else TextOverflow.Ellipsis,
                 modifier = if (focus && !motionReduced()) Modifier.basicMarquee(iterations = Int.MAX_VALUE, initialDelayMillis = 1200, repeatDelayMillis = 1500, velocity = 55.dp) else Modifier)
        }
    }
}

/**
 * The series' episodes: the same tile row as on the series page (`TvEpisodesTile`). The title sits
 * exactly where it was in the picture (placeholder here, the player draws the title); the season
 * pill takes the place of the meta line, the tiles follow with clear spacing. **On open the row is
 * already there** (preloaded) and focus is on the running episode.
 */
@OptIn(ExperimentalFoundationApi::class, ExperimentalComposeUiApi::class)
@Composable
private fun TvEpisodesLayer(app: SwiftlyApplication, plan: PlayPlan, hasEpisodes: Boolean, title: String,
                            picture: androidx.compose.runtime.State<androidx.compose.ui.graphics.ImageBitmap?>, open: Boolean, reduce: Boolean, session: de.paulherter.swiftly.PlayerMenuSession, chosen: String?,
                            onSeasons: (List<Season>, String?) -> Unit, chapters: de.paulherter.swiftly.ChapterList, preview: (Double) -> android.graphics.Bitmap?,
                            jump: (Double) -> Unit, start: (Episode) -> Unit) {
    // Series: Folgen (+ Kapitel when the file has chapters); film: Kapitel only (the core's `PanelTab` rule).
    val seriesIdentifier = plan.seriesIdentifier.takeIf { hasEpisodes }.orEmpty()
    var tab by remember { mutableStateOf(if (hasEpisodes) de.paulherter.swiftly.FolgenTab.Episodes else de.paulherter.swiftly.FolgenTab.Chapters) }
    val chapterFocus = remember { FocusRequester() }
    val chapterTab = remember { FocusRequester() }
    val runningId = plan.itemId
    // Mirrors `passendeStaffel(toward:)`: the season of the running episode.
    fun matching(list: List<Season>, remembered: String?) =
        list.firstOrNull { it.id == plan.seasonIdentifier }?.id ?: list.firstOrNull { it.id == remembered }?.id ?: list.firstOrNull()?.id
    val preloaded = remember(seriesIdentifier) { app.seriesCache[seriesIdentifier] }
    var seasons by remember(seriesIdentifier) { mutableStateOf(preloaded?.playerSeasons.orEmpty()) }
    var selected by remember(seriesIdentifier) { mutableStateOf(preloaded?.let { matching(it.playerSeasons, it.selected) }) }
    var episodes by remember(seriesIdentifier) { mutableStateOf(selected?.let { de.paulherter.swiftly.playerStrip(app.episodesCache[it]) }.orEmpty()) }
    val run = rememberCoroutineScope()
    val reveal = remember { Animatable(1f) }
    // tvOS `EpisodesStrip.approach`: the row starts at its first episode unless the running one lies beyond the tiles shown.
    val screenWidth = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp.dp
    val shown = ((screenWidth - TvTheme.edgePage * 2 + TvTheme.tileSpacing) / (TvTheme.landscapeWidth + TvTheme.tileSpacing)).toInt()
    fun approach(list: List<de.paulherter.swiftly.Episode>): Int = list.indexOfFirst { it.id == runningId }.let { if (it < shown) 0 else it }
    val strip = rememberLazyListState(approach(episodes))
    val running = remember { FocusRequester() }
    val pill = remember { FocusRequester() }
    val focusLaid = remember { booleanArrayOf(false) }
    val pillFocus = remember { booleanArrayOf(false) }

    // **The season picker, entries built once on open**: rebuilt from the tick, the rows were replaced
    // and focus jumped.
    // The season box is the core's menu (`PlayerMenuLevel.Seasons`); this layer tells the player which seasons exist.
    val seasonMenuWas = remember { booleanArrayOf(false) }

    // **After a change to the watch state** (tile menu) refetch, same follow-up as in the phone's
    // episode layer (`EpisodesLayer.episodesRefresh`).
    suspend fun episodesRefresh() {
        val g = selected ?: return
        try {
            val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, g).await() })
            if (selected == g) episodes = f
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }

    /** The list could not be loaded and there is none to show: why, in the core's word. */
    var failed by remember(seriesIdentifier) { mutableStateOf(false) }
    var cause by remember(seriesIdentifier) { mutableStateOf<String?>(null) }
    /** The server gave no list this time; what shows is an earlier one, and the layer asks again. */
    var seasonsMissing by remember(seriesIdentifier) { mutableStateOf(false) }
    suspend fun load() {
        if (!hasEpisodes) return
        failed = false
        try {
            val s = de.paulherter.swiftly.seriesForPlayer(app, seriesIdentifier)
            seasons = s.playerSeasons; seasonsMissing = s.seasonsMissing
            if (selected == null || seasons.none { it.id == selected }) selected = matching(seasons, s.selected)
            val g = selected ?: return
            if (episodes.isEmpty()) de.paulherter.swiftly.playerStrip(app.episodesCache[g])?.let { episodes = it }
            val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, g).await() })
            // If another season has been chosen in the meantime, its episodes are used.
            if (selected == g) episodes = f
        } catch (e: CancellationException) { throw e } catch (e: Exception) { cause = de.paulherter.swiftly.failureWord(e); failed = true }
    }
    LaunchedEffect(seriesIdentifier) {
        load()
        // Not after a failure that shows its reason: there the retry button asks.
        for (wait in de.paulherter.swiftly.seasonsAskedAgain) { if (!hasEpisodes || (seasons.isNotEmpty() && !seasonsMissing) || failed) break; delay(wait); load() }
    }

    // Focus on the running episode once the row is there, but not if it is already on the pill.
    LaunchedEffect(episodes.isNotEmpty(), tab) {
        if (tab != de.paulherter.swiftly.FolgenTab.Episodes || episodes.isEmpty() || focusLaid[0] || pillFocus[0]) return@LaunchedEffect
        focusLaid[0] = true
        val i = episodes.indexOfFirst { it.id == runningId }
        if (i >= 0 && strip.layoutInfo.visibleItemsInfo.none { it.index == i }) strip.scrollToItem(approach(episodes))
        focusPut(running)
    }
    // Without episodes the pill keeps focus, otherwise it would stay on the invisible button behind it.
    LaunchedEffect(Unit) {
        delay(300)
        if (tab == de.paulherter.swiftly.FolgenTab.Episodes && !focusLaid[0] && !pillFocus[0]) runCatching { pill.requestFocus() }
    }
    // Chapters: focus on the running chapter's tile once the tab shows (also for a film, where it is the only tab).
    LaunchedEffect(tab) { if (tab == de.paulherter.swiftly.FolgenTab.Chapters) { delay(120); focusPut(chapterFocus) } }

    fun seasonSelect(s: Season) {
        if (s.id == selected) return
        selected = s.id
        failed = false
        run.launch {
            reveal.snapTo(0f)
            val remembered = de.paulherter.swiftly.playerStrip(app.episodesCache[s.id])
            if (remembered != null) episodes = remembered
            try {
                val f = if (remembered != null) remembered else episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, s.id).await() })
                if (selected == s.id) episodes = f
            } catch (e: CancellationException) { throw e } catch (e: Exception) {
                // The chosen season has no list: never the last season's episodes under its name.
                if (selected == s.id) { episodes = emptyList(); cause = de.paulherter.swiftly.failureWord(e); failed = true }
            }
            strip.scrollToItem(approach(episodes))
            reveal.animateTo(1f, tween(250, easing = EaseOut))
            // Fresh from the server in case the cache was old.
            if (remembered != null) try {
                val f = episodesRead(withContext(Dispatchers.IO) { app.rk.playerEpisodes(seriesIdentifier, s.id).await() })
                if (selected == s.id) episodes = f
            } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
    }

    LaunchedEffect(seasons, selected) { onSeasons(seasons, selected) }
    LaunchedEffect(chosen) { chosen?.let { id -> seasons.firstOrNull { it.id == id }?.let { seasonSelect(it) } } }
    LaunchedEffect(session.isOpen, session.kind) {
        if (session.isOpen && session.kind == de.paulherter.swiftly.MenuKind.Seasons) seasonMenuWas[0] = true
        // **Back to the button once the box has left the composition** (`kind` null): while its focused row is still there,
        // its own `Cancel` exit refuses the request, and the first 180 ms of retries ran out before the 140 ms close motion ended.
        else if (!session.isOpen && session.kind == null && seasonMenuWas[0]) { seasonMenuWas[0] = false; focusPut(pill) }
    }

    // **The Folgen sheet** (tvOS `TVFolgenBox(sheet: true)`): the page title right above what it names, the season button under
    // it, then the series page's tile row (`EpisodesStrip(running:)`) with "Läuft" on the running episode's picture, centred in
    // the height. Chapters (a film's, or the Kapitel tab) keep their list. The season list opens under its button.
    // **The glass is the screen's full size and only fades with the layer; the content grows from the middle** (tvOS `SwiftlyPlayerFullMenu`:
    // the glass is never scaled, so no edge shows inside the screen while it opens). Without the picture copy yet: the plain dark step.
    var entered by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { entered = true }
    val contentScale by animateFloatAsState(if (reduce || (open && entered)) 1f else (de.paulherter.swiftly.design.SwiftlyTokens.Motion.menu.scale ?: 1f),
        de.paulherter.swiftly.design.motion<Float>(de.paulherter.swiftly.design.SwiftlyMotion.Role.Sheet, exit = !open), label = "folgenScale")
    Box(Modifier.fillMaxSize()) {
        de.paulherter.swiftly.design.parts.SwiftlyPlayerGlassBackdrop(picture, wide = true)
        Column(Modifier.align(Alignment.CenterStart).fillMaxWidth().graphicsLayer { scaleX = contentScale; scaleY = contentScale },
               verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(translated(if (hasEpisodes) "Folgen" else "Kapitel"), style = TvTheme.titleLarge, color = Theme.font,
                 modifier = Modifier.padding(start = TvTheme.edgePage))
            // The button's label on the title's and the tiles' edge: its inset hangs out to the left.
            if (hasEpisodes) Row(Modifier.padding(start = TvTheme.edgePage - 12.dp)
                    .onGloballyPositioned { c -> val r = c.boundsInRoot(); TvFolgenAnchor.under.value = androidx.compose.ui.geometry.Offset(r.left, r.bottom) },
                    horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                if (tab == de.paulherter.swiftly.FolgenTab.Episodes) {
                    if (seasons.isNotEmpty()) FolgenTabButton(seasons.firstOrNull { it.id == selected }?.name ?: translated("Staffel"), true, seasons.size > 1,
                            Modifier.focusRequester(pill), focusChanged = { pillFocus[0] = it }) {
                        AppLog.writeOut("[Ebene] Staffel-Knopf")
                        session.open(de.paulherter.swiftly.MenuKind.Seasons)
                    }
                    else FolgenTabButton(translated("Folgen"), true, false, Modifier.focusRequester(pill), focusChanged = { pillFocus[0] = it }) {}
                } else FolgenTabButton(translated("Folgen"), false, false, Modifier.focusRequester(pill), focusChanged = { pillFocus[0] = it }) {
                    tab = de.paulherter.swiftly.FolgenTab.Episodes
                }
                if (chapters.rows.isNotEmpty()) FolgenTabButton(translated("Kapitel"), tab == de.paulherter.swiftly.FolgenTab.Chapters, false,
                        Modifier.focusRequester(chapterTab)) { tab = de.paulherter.swiftly.FolgenTab.Chapters }
            }
            if (tab == de.paulherter.swiftly.FolgenTab.Chapters) {
                Column(Modifier.padding(start = TvTheme.edgePage).width(TvFolgenMetric.width)) {
                    val now = chapters.rows.indexOfFirst { it.current }.coerceAtLeast(0)
                    LazyColumn(Modifier.heightIn(max = TvFolgenMetric.listMax), state = rememberLazyListState(now)) {
                        itemsIndexed(chapters.rows, key = { _, c -> c.index }) { i, c ->
                            val bitmap = preview(c.start)
                            FolgenChapterRow(if (i == now) Modifier.focusRequester(chapterFocus) else Modifier, bitmap, c.heading(chapters.numberTitle),
                                             if (c.current) "${translated("Läuft")} · ${c.startText}" else c.startText, c.current) { jump(c.start) }
                        }
                    }
                }
            } else if (episodes.isNotEmpty()) {
                // The series page's row: same tiles, gap and margins; the running episode stands in view and takes the focus.
                CompositionLocalProvider(LocalBringIntoViewSpec provides TvStaticRail) {
                    LazyRow(state = strip, modifier = Modifier.graphicsLayer { alpha = reveal.value }.focusProperties { up = pill }.focusGroup(),
                            contentPadding = PaddingValues(start = TvTheme.edgePage, end = TvTheme.edgePage, top = TvTheme.titleSpacing, bottom = TvTheme.railsPadding),
                            horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
                        items(episodes, key = { it.id }) { f ->
                            // Long OK or the menu key: the tile menu, in the player only with the watch state
                            // (`TileMenuRequest.inPlayer`); the tile itself starts the episode.
                            val menu = de.paulherter.swiftly.LocalTileMenu.current
                            val lengthy: (() -> Unit)? = menu?.let { m -> {
                                m(de.paulherter.swiftly.TileMenuRequest(f.id, f.name.ifEmpty { f.title }, "Episode",
                                    f.image, true, f.subline, inPlayer = true,
                                    afterwards = { run.launch { episodesRefresh() } }))
                            } }
                            TvEpisodesTile(f, if (f.id == runningId) Modifier.focusRequester(running) else Modifier,
                                           lengthy = if (f.missing) null else lengthy, running = f.id == runningId) { if (!f.missing) start(f) }
                        }
                    }
                }
            } else if (failed) TvDisruption(app, cause, top = TvTheme.titleSpacing, retry = { runCatching { pill.requestFocus() }; run.launch { load() } })
        }
    }
}

/** Where the season list opens: under the season button of the Folgen sheet (root coordinates, set while the sheet is shown). */
internal object TvFolgenAnchor {
    val under = androidx.compose.runtime.mutableStateOf<androidx.compose.ui.geometry.Offset?>(null)
}

/** Sizes of the Folgen box (tvOS `TVFolgenMetric`, 860 pt halved); the season box hangs from it (`TvPlayerMenuLayer`). */
internal object TvFolgenMetric {
    val width = 430.dp
    val listMax = 350.dp
    val row = 36.dp
    /** A tab and a row (tvOS `SwiftlyMenuMetric.TV.rowRadius` and `pad`: 16 and 24 pt). */
    val rowRadius = 8.dp
    val rowPad = 12.dp
    /** The chapter row (tvOS `ChapterRowLook.tv`: 160 x 90 pt frame, corner 8, gaps 20 and 4, 12 above and below, tick 30 in 32). */
    val still = androidx.compose.ui.unit.DpSize(80.dp, 45.dp)
    val stillRadius = 4.dp
    val rowGap = 10.dp
    val textGap = 2.dp
    val rowVertical = 6.dp
    val check = 15.dp
    val checkSlot = 16.dp
}

/** A tab of the Folgen box's header: white with dark text on focus, the open one carries a line under its label. */
@Composable
private fun FolgenTabButton(text: String, on: Boolean, chevron: Boolean, modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    FocusArea(modifier.semantics { selected = on }, magnifier = 1f, focusChanged = focusChanged, perform = perform) { lit ->
        val ink = if (lit) Theme.reason else if (on) Theme.font else Theme.fontVeryQuiet
        // The open tab in full white, the other quiet; no line under it (tvOS `tabButton`).
        // tvOS `tabButton` = `SwiftlyMenuTVButton`: the menu row's measures (72 pt high = 36 dp, 24 pt padding = 12 dp, radius 16 pt = 8 dp), label 30 pt.
        Row(Modifier.heightIn(min = TvFolgenMetric.row).clip(smoothRoundedShape(TvFolgenMetric.rowRadius)).background(if (lit) TvTheme.focusWhite else Color.Transparent)
                .padding(horizontal = TvFolgenMetric.rowPad),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(text, style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold), color = ink, maxLines = 1)
            if (chevron) Symbol(Glyph.AngleDown, 12.dp, color = ink, strength = Strength.Semibold)
        }
    }
}

/** One chapter of the Folgen sheet (tvOS `ChapterRowContent`, `.tv`): tick, frame, name, start; focus white with dark text. */
@Composable
private fun FolgenChapterRow(modifier: Modifier, bitmap: android.graphics.Bitmap?, title: String, subline: String, now: Boolean, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth().semantics(mergeDescendants = true) { selected = now; contentDescription = title }, magnifier = 1f, perform = perform) { lit ->
        val ink = if (lit) Theme.reason else if (now) Theme.font else Theme.fontQuiet
        Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvFolgenMetric.rowRadius)).background(if (lit) TvTheme.focusWhite else Color.Transparent)
                .padding(horizontal = TvFolgenMetric.rowPad, vertical = TvFolgenMetric.rowVertical),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvFolgenMetric.rowGap)) {
            Box(Modifier.width(TvFolgenMetric.checkSlot), contentAlignment = Alignment.Center) {
                if (now) Symbol(Glyph.Checkmark, TvFolgenMetric.check, color = ink, strength = Strength.Semibold)
            }
            Box(Modifier.size(TvFolgenMetric.still.width, TvFolgenMetric.still.height).clip(smoothRoundedShape(TvFolgenMetric.stillRadius)).background(Theme.area)) {
                if (bitmap != null) Image(bitmap.asImageBitmap(), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(TvFolgenMetric.textGap)) {
                Text(title, style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = if (now) FontWeight.SemiBold else FontWeight.Normal), color = ink,
                     maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(subline, style = Theme.listTitle.copy(fontSize = 12.sp, fontWeight = FontWeight.Normal),
                     color = ink.copy(alpha = ink.alpha * 0.7f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** `scrim` on tvOS 1.1: one gradient, .65 > 0 at .32 > 0 at .62 > .8. */
internal val PlayerScrim = androidx.compose.ui.graphics.Brush.verticalGradient(
    0.00f to Color.Black.copy(alpha = 0.65f), 0.32f to Color.Transparent, 0.62f to Color.Transparent, 1.00f to Color.Black.copy(alpha = 0.8f))

/** The core's subtitle search in place of the layer (opened by the menu's "Untertitel suchen …"). */
@Composable
private fun TvSearchLayer(mediaWork: PlayItem, picture: androidx.compose.runtime.State<androidx.compose.ui.graphics.ImageBitmap?>, close: () -> Unit) {
    val vm = remember { mediaWork.subtitleSearchVm() } ?: return
    // The page of "Untertitel & Ton" on the same full-screen glass, its head where the sheet's head stands.
    de.paulherter.swiftly.design.parts.SwiftlyPlayerGlassBackdrop(picture, wide = true)
    TvSubtitleSearch(vm) { index -> mediaWork.subtitleAdded(index); close() }
}

/** Sizes of the subtitle search page (tvOS sheet: title-safe 60 pt, sides 80 pt, header 80 pt + 32 pt gap; halved). */
private object TvSearchMetric {
    val top = 30.dp
    val side = 40.dp
    val header = 40.dp
    val headerGap = 16.dp
    /** One list in the middle, wide enough for the file names of the results. */
    val list = 640.dp
}

/** The core's `SubtitleSearchPart` drawn as it is: the sheet's head top left, one list in the middle below it. */
@Composable
private fun TvSubtitleSearch(vm: SubtitleSearchVm, added: (Long?) -> Unit) {
    val part = rememberSubtitleSearch(vm, added)
    val first = remember { FocusRequester() }
    val list = rememberLazyListState()
    LaunchedEffect(Unit) { focusPut(first) }
    Column(Modifier.fillMaxSize().padding(top = TvSearchMetric.top, start = TvSearchMetric.side, end = TvSearchMetric.side)) {
        Box(Modifier.fillMaxWidth().height(TvSearchMetric.header), contentAlignment = Alignment.CenterStart) {
            Text(part.title, style = TvTheme.titleLarge,
                 color = Theme.font, maxLines = 1, modifier = Modifier.semantics { heading() })
        }
        Spacer(Modifier.height(TvSearchMetric.headerGap))
        Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.TopCenter) {
          CompositionLocalProvider(LocalColumnsWidth provides TvSearchMetric.list) {
            LazyColumn(Modifier.width(TvSearchMetric.list).fillMaxHeight().focusGroup(), state = list,
                       contentPadding = PaddingValues(bottom = TvSearchMetric.top)) {
            itemsIndexed(part.languages, key = { _, l -> "l${l.value}" }) { i, l ->
                LayersRow(l.label, l.selected, if (i == 0) Modifier.focusRequester(first) else Modifier) { vm.send(SubtitleSearchIntent.Search(l.value)) }
            }
            when (part.phase) {
                SubtitleSearchPhase.IDLE, SubtitleSearchPhase.LOADING -> {}
                SubtitleSearchPhase.RESULTS, SubtitleSearchPhase.DOWNLOADING ->
                    itemsIndexed(part.rows, key = { _, r -> "r${r.id}" }) { _, r ->
                        LayersRow(listOf(r.title, r.sourceLine).filter { it.isNotEmpty() }.joinToString(" · "), false) {
                            if (part.phase != SubtitleSearchPhase.DOWNLOADING) vm.send(SubtitleSearchIntent.Download(r.id))
                        }
                    }
                else -> item(key = "message") {
                    Text(part.message.orEmpty(), style = TvTheme.body, color = Theme.fontQuiet,
                         modifier = Modifier.padding(horizontal = TvPlayerMetric.inset, vertical = 12.dp))
                }
            }
            }
          }
        }
    }
}

/**
 * Where the tech badge starts while the controls are up: below the title row as on Apple TV (100 dp). A large system font makes title and
 * episode line taller than that ([titleHeight], both lines together); then it moves down with them, 8 dp below.
 */
internal fun tvTechTop(titleHeight: Dp): Dp =
    maxOf(TvTheme.edgeTop + TvPlayerMetric.button + TvTheme.tileSpacing, TvTheme.edgeTop + titleHeight + 8.dp)

/**
 * The 10-foot player header of a numbered episode: the core's season and episode line (catalog key `S%lld · F%lld`, "S1 · E4" in
 * English, "S1 · F4" in German) and the episode's own name. It was once built by hand with a literal German "F" and the core's
 * context line (which already says season and episode) behind it: "S1 · F4 · S1 • E4 • Name".
 */
internal fun tvEpisodeMeta(season: Int, episode: Int, name: String): String = tvEpisodeMetaLine(translated("S%lld · F%lld", season, episode), name)

/** The joining part of [tvEpisodeMeta], apart from the texts table (it needs an Android context, a plain unit test has none). */
internal fun tvEpisodeMetaLine(seasonEpisode: String, name: String): String =
    listOf(seasonEpisode, name).filter { it.isNotEmpty() }.joinToString(" · ")
