package de.paulherter.swiftly

import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.flow.first
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.LocalReduceMotion
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Composable
import androidx.activity.addCallback
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPresentation
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import android.app.PictureInPictureParams
import de.paulherter.swiftly.tv.backKey
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.view.WindowManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import android.content.res.Configuration
import android.os.Bundle
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.lifecycle.Lifecycle

/**
 * The player in its own activity, in the app's task so it sits on top.
 *
 * On iOS the small window keeps running while you browse the app. On Android picture-in-picture
 * is a whole activity: with the player in the main activity, the whole app would shrink into the
 * window. With its own task the app stays usable next to it.
 *
 * Only this activity rotates to landscape, and it is not recreated for that (`configChanges`).
 * Before, rotation recreated the main activity and opened the title twice.
 *
 * Leaving puts it into the small window instead of only offering a button as iOS does: Android
 * does not reliably keep playing in the background without a foreground service. If the window is
 * swiped away, playback ends; the player reports "stopped".
 */
class PlayerActivity : ComponentActivity() {
    private val smallWindow = mutableStateOf(false)
    private val wish = mutableStateOf<PlayRequest?>(null)
    /** The request this player answers for: its end takes only this one away (`PlaySlot.closed`). */
    private var mine: PlayRequest? = null
    /** Set when the screen shows the live session (a channel tuned) instead of a title. */
    private val liveStore = mutableStateOf<LiveStore?>(null)
    /** The window turns as it opens: black lies over the player until it stands sideways (iOS `PlayerFrame.cover`). */
    private val cover = mutableStateOf(false)
    /** The system's opening transition is over. */
    private val entered = mutableStateOf(false)
    /** The close has begun: the window turns upright first, then it fades out. */
    private var leaving = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        )
        if (android.os.Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        val app = application as SwiftlyApplication
        // A sheet left open on the page would lie over the player, which hosts the sheets from here on (F-377).
        if (savedInstanceState == null) app.sheet.value = null
        // The player cross-fades instead of sliding (mirrors iOS `PlayerFrame`: `.crossDissolve`, 0.3 s).
        // Sliding came from the bottom in landscape and from the side in portrait; a fade has no
        // direction. The app below does not move. Same fade on TV. **With a turn coming there is no fade**: black is up at
        // once, the window turns behind it and the black leaves.
        val opening = PlayerOpening.now(app)
        if (opening == PlayerOpening.Turn && savedInstanceState == null) {
            cover.value = true
            turnsWithoutMotion(true)
        }
        if (android.os.Build.VERSION.SDK_INT >= 34) {
            overrideActivityTransition(OVERRIDE_TRANSITION_OPEN, opening.enter, opening.exit)
            overrideActivityTransition(OVERRIDE_TRANSITION_CLOSE, R.anim.hold, R.anim.player_exit)
        }
        if (!app.isTv) {
            // Landscape before the first frame, and only the player. The orientation is in the manifest
            // (`sensorLandscape`) so the system knows it at launch and the app behind stays portrait.
            // Setting it in `PlayerPage` on first composition made the player open in portrait and
            // rotate afterwards, and rotate again on close when restoring. Only users who turned the
            // rotation lock off may also use portrait. A tablet follows the device in every position, its
            // player too (iOS `Orientation.allowed`: roomy -> all); held landscape it would stand letterboxed in
            // a portrait window.
            val tablet = resources.configuration.smallestScreenWidthDp >= TABLET_WIDTH
            if (!app.settings.landscapeFixed || tablet) requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_FULL_USER
            // No system bars while this activity lives (the screen is kept on only while the core says "playing": `ScreenKeep`). Nothing is restored on close:
            // the window goes with it, and showing the bars again would only flash.
            WindowCompat.getInsetsController(window, window.decorView).apply {
                systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsetsCompat.Type.systemBars())
            }
        }
        if (intent.getBooleanExtra(EXTRA_LIVE, false)) {
            liveStore.value = LiveStore.shared(app) ?: run { finish(); return }
        } else {
            wish.value = app.play.value ?: againRecord(app, savedInstanceState) ?: run { finish(); return }
            mine = wish.value
        }
        // Enter the small window with the gesture, not after. Swiping up first sent the activity to the
        // background; Android then tore down the video surface and the small window stayed black,
        // even after bringing it back. From Android 12 the system shrinks it itself.
        // Never on TV: screensaver and Home send the activity to the background without anyone
        // leaving the player; with auto-enter the picture kept running as a window over the
        // screensaver, and closing it ended the player (see `onPictureInPictureModeChanged`).
        if (android.os.Build.VERSION.SDK_INT >= 31 && imageImageAllowed(app.isTv, packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE))) {
            runCatching { setPictureInPictureParams(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setAutoEnterEnabled(true).build()) }
        }
        setInterContent {
            // The tile menu needs its own actions here: the player runs in its own activity, so the ones of `MainScreen` do not reach over,
            // and a long press on an episode in the player's list would do nothing. Nothing opens a page from here: that list only shows
            // "watched"/"unwatched" (`TileMenuRequest.inPlayer`). TV: the menu hangs on `app.sheet` (`tileMenuPanel`), which `TvPanel` draws.
            val tileActions = remember { if (app.isTv) null else TileActions(app) {} }
            val tileMenuTv: ((TileMenuRequest) -> Unit)? = if (app.isTv) ({ w -> tileMenuPanel(app, w) {} }) else null
            val menuLook = if (app.isTv) LocalSwiftlyMenuLook.current else rememberPlayerMenuLook()
            // **A light first frame.** Composing the whole player (hundreds of nodes, its menus, the engine) takes the main thread for
            // a long stretch; the window stood black for all of it. So frame 1 is only the title's picture (what iOS `startScrim`
            // shows), and the player is composed from the next frame on, over that picture. TV keeps its single pass.
            var heavy by remember { mutableStateOf(app.isTv) }
            if (!heavy) androidx.compose.runtime.LaunchedEffect(Unit) { androidx.compose.runtime.withFrameNanos { }; heavy = true }
            // The small window shows the picture alone: an open menu goes.
            val menus = de.paulherter.swiftly.design.parts.LocalSwiftlyMenuHost.current
            androidx.compose.runtime.LaunchedEffect(smallWindow.value) { if (smallWindow.value) menus?.close() }
            CompositionLocalProvider(LocalTileMenu provides tileMenuTv, LocalTileActions provides tileActions, LocalSwiftlyMenuLook provides menuLook) {
            Box(Modifier.fillMaxSize().background(SwiftlyTokens.Colors.baseBlack.color)) {
                if (!heavy) wish.value?.let { PlayerBackdrop(it.id) }
                // All glass in every player is the plain one over a film, whatever part it stands on.
                if (heavy) CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyOverVideo provides true) { liveStore.value?.let { store ->
                    // Live mode of the same player: the live session's picture and menus, no title.
                    key(store) { PlayerPage(app, null, smallWindow.value, ::imageImage, store) { leave() } }
                } ?: wish.value?.let { w ->
                    // A new request (from the app while the small window runs) rebuilds the player.
                    // TV gets its own player (`tv/TvPlayer.kt`, mirrors tvOS `PlayerScreen.swift`) instead of
                    // the phone player: no picture-in-picture, remote instead of touch. Both share the
                    // mechanics in `PlayItem`.
                    key(w) {
                        if (app.isTv) de.paulherter.swiftly.tv.TvPlayer(app, w) { finish() }
                        else PlayerPage(app, w, smallWindow.value, ::imageImage) { leave() }
                    }
                } }
                if (!smallWindow.value) if (app.isTv) de.paulherter.swiftly.tv.TvPanel(app, scrim = 0.72f) else SheetStatus(app)
                // "Continue here": the card above everything, also above the player (`Handoff.kt`).
                if (!smallWindow.value) HandoffLayer(inPlayer = true)
                if (!app.isTv) TurnCover()
            }
            }
        }
    }

    /**
     * After the process was killed, Android rebuilds this activity from its saved state and
     * `app.play` is empty. It used to finish immediately, leaving the user on the home screen with
     * no explanation. Now it resumes the title at the last known position. The session is otherwise
     * set by the main activity, which is not underneath yet.
     */
    private fun againRecord(app: SwiftlyApplication, condition: Bundle?): PlayRequest? {
        val id = condition?.getString(PLAY_ID) ?: return null
        if (!app.sessionAgainFromSet() && app.downloads.file(id) == null) return null
        val w = restoredPlayRequest(id, condition.getDouble(PLAY_OFF, 0.0), condition.getString(PLAY_SOURCE).orEmpty())
        app.playSlot.handOver(w)
        app.play.value = w
        AppLog.writeOut("Player nach Prozessende wieder aufgenommen")
        return w
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        val app = application as SwiftlyApplication
        (app.playPoint?.takeIf { app.play.value != null } ?: app.play.value)?.let {
            outState.putString(PLAY_ID, it.id)
            it.since?.let { since -> outState.putDouble(PLAY_OFF, since) }
            if (it.sourceID.isNotEmpty()) outState.putString(PLAY_SOURCE, it.sourceID)
        }
    }

    /** Black over everything while the window turns; it leaves once the window stands sideways, at the latest after [COVER_CAP_MS]. */
    @Composable
    private fun TurnCover() {
        val frame = LocalWindowInfo.current
        LaunchedEffect(Unit) {
            if (!cover.value) return@LaunchedEffect
            withTimeoutOrNull(COVER_CAP_MS) { snapshotFlow { entered.value && frame.containerSize.width > frame.containerSize.height }.first { it } }
            turnsWithoutMotion(false)
            cover.value = false
        }
        val black by animateAlphaAsState(if (cover.value) 1f else 0f, playerEaseOut(SwiftlyTokens.Motion.quick.response), LocalReduceMotion.current, "turnCover")
        if (black > 0f) Box(Modifier.fillMaxSize().graphicsLayer { alpha = black }.background(SwiftlyTokens.Colors.baseBlack.color))
    }

    override fun onEnterAnimationComplete() {
        super.onEnterAnimationComplete()
        entered.value = true
    }

    /** The system applies a turn in one step (`rotationAnimation` in the manifest) only for a window that carries the full-screen flag. */
    private fun turnsWithoutMotion(on: Boolean) {
        @Suppress("DEPRECATION") val flag = WindowManager.LayoutParams.FLAG_FULLSCREEN
        if (on) window.addFlags(flag) else window.clearFlags(flag)
    }

    /**
     * **Turn back first, fade out afterwards** (iOS `PlayerFrame.close`): the app below is upright, so on a phone held sideways the window
     * turns while the player still covers the screen; the fade then has nothing left to turn. A turn that never comes ends with a cap.
     */
    private fun leave() {
        if (leaving || isFinishing) return
        val c = resources.configuration
        val turnsBack = !(application as SwiftlyApplication).isTv && !isInPictureInPictureMode &&
            c.smallestScreenWidthDp < TABLET_WIDTH && c.orientation == Configuration.ORIENTATION_LANDSCAPE
        if (!turnsBack) { finish(); return }
        leaving = true
        // The close runs once: a second Back during the turn changes nothing.
        onBackPressedDispatcher.addCallback(this) { }
        turnsWithoutMotion(true)
        requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        window.decorView.postDelayed({ if (!isFinishing) finish() }, TURN_BACK_CAP_MS)
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        if (leaving && newConfig.orientation == Configuration.ORIENTATION_PORTRAIT) window.decorView.post { if (!isFinishing) finish() }
    }

    override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean = leaving || super.dispatchTouchEvent(event)

    override fun finish() {
        // The page behind comes forward again while the player fades out.
        SwiftlyPlayerPresentation.playerLeaves()
        super.finish()
        if (android.os.Build.VERSION.SDK_INT < 34) {
            @Suppress("DEPRECATION")
            overridePendingTransition(R.anim.hold, R.anim.player_exit)
        }
    }

    // On TV, send Back past Compose to the callback chain (`tv/TvBack.kt`); otherwise an open
    // layer swallowed the key before Android 13.
    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean =
        if ((application as SwiftlyApplication).isTv)
            de.paulherter.swiftly.tv.KeysLock.check(event) || de.paulherter.swiftly.tv.TvPlayKeys.take(event) || (backKey(event) ?: super.dispatchKeyEvent(event))
        else super.dispatchKeyEvent(event)

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val app = application as SwiftlyApplication
        if (intent.getBooleanExtra(EXTRA_LIVE, false)) {
            liveStore.value = LiveStore.shared(app)
        } else {
            liveStore.value = null
            app.play.value?.let { wish.value = it; mine = it }
        }
    }

    /** `false` if the device has no picture-in-picture. */
    fun imageImage(): Boolean {
        if (!imageImageAllowed((application as SwiftlyApplication).isTv, packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE))) return false
        return runCatching { enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).build()) }
            .getOrDefault(false)
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        // Before Android 12 there is no automatic shrinking, so the hint stays on leaving. Never on TV
        // (`imageImage` checks): the screensaver may only pause the player.
        if (!isFinishing && android.os.Build.VERSION.SDK_INT < 31) imageImage()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        smallWindow.value = isInPictureInPictureMode
        if (isInPictureInPictureMode) SwiftlyPlayerPresentation.playerLeaves()
        else if (lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) SwiftlyPlayerPresentation.playerOpens()
        (application as SwiftlyApplication).smallWindow.value = isInPictureInPictureMode
        // Out of the small window without the activity coming back to the front: swiped away.
        if (!isInPictureInPictureMode && !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) { liveStore.value?.stop(); finish() }
    }

    /**
     * The player left the screen (home, screen off, another app; not the small window): the core's chain holds, so no
     * episode starts by itself until someone touches the player again (tvOS `coreScreenLost`).
     */
    override fun onStop() {
        super.onStop()
        if (!isInPictureInPictureMode && liveStore.value == null) (application as SwiftlyApplication).rk.playbackScreenLost()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing) (application as SwiftlyApplication).playSlot.closed(mine)
        (application as SwiftlyApplication).smallWindow.value = false
    }
}

private const val EXTRA_LIVE = "live"

/** Opens the player in live mode on the tuned channel (the same screen as a film, landscape like it). */
internal fun openPlayerInLiveMode(context: android.content.Context) {
    SwiftlyPlayerPresentation.playerOpens()
    context.startActivity(Intent(context, PlayerActivity::class.java).putExtra(EXTRA_LIVE, true), playerStartOptions(context))
}

/** How the player comes in (iOS `PlayerFrame.showItem`), with the system's animation for it and for the app below. */
private enum class PlayerOpening(val enter: Int, val exit: Int) {
    /** From a handover: the card lies above and has its own motion. */
    Handover(R.anim.hold, R.anim.hold),
    /** The phone is upright and the player landscape only: black at once, the turn behind it. */
    Turn(0, 0),
    Fade(R.anim.player_enter, R.anim.hold);

    companion object {
        fun now(app: SwiftlyApplication): PlayerOpening {
            // The app's own configuration: the player's may already be the one it is turning to.
            val c = app.resources.configuration
            return when {
                Handoff.arrival != null -> Handover
                !app.isTv && app.settings.landscapeFixed && c.smallestScreenWidthDp < TABLET_WIDTH &&
                    c.orientation == Configuration.ORIENTATION_PORTRAIT -> Turn
                else -> Fade
            }
        }
    }
}

/** What `startActivity` takes along so the player opens as it should. */
internal fun playerStartOptions(context: android.content.Context): Bundle? {
    val opening = PlayerOpening.now(context.applicationContext as SwiftlyApplication)
    return android.app.ActivityOptions.makeCustomAnimation(context, opening.enter, opening.exit).toBundle()
}

private const val TABLET_WIDTH = 600
/** PlayerFrame.swift: the hold's cap (1200 ms) and the turn's own (250 ms). */
private const val COVER_CAP_MS = 1450L
private const val TURN_BACK_CAP_MS = 250L

/** May the player enter the small window? Only on phones, and only if the device supports it. */
internal fun imageImageAllowed(isTv: Boolean, canImageInImage: Boolean): Boolean = !isTv && canImageInImage

private const val PLAY_ID = "spiel.id"
private const val PLAY_OFF = "spiel.ab"
private const val PLAY_SOURCE = "spiel.fassung"

/**
 * As on iOS: while the film runs in the small window, the app below shows where it is, not itself.
 * Before, the whole app stood there to use and the film seemed to have disappeared. A tap brings
 * it back to full size.
 */
@androidx.compose.runtime.Composable
fun ImageImageHint(retrieve: () -> Unit) {
    Box(Modifier.fillMaxSize().background(de.paulherter.swiftly.shared.Theme.reason).onTap(retrieve),
        contentAlignment = androidx.compose.ui.Alignment.Center) {
        androidx.compose.foundation.layout.Column(horizontalAlignment = androidx.compose.ui.Alignment.CenterHorizontally,
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(14.dp)) {
            Symbol(Glyph.ImageInImage, 30.dp, color = de.paulherter.swiftly.shared.Theme.fontVeryQuiet, strength = Strength.Medium)
            androidx.compose.material3.Text(de.paulherter.swiftly.shared.translated("Dieses Video wird im Bild-im-Bild wiedergegeben."),
                style = de.paulherter.swiftly.shared.Theme.body, color = de.paulherter.swiftly.shared.Theme.fontQuiet,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.padding(horizontal = 40.dp))
        }
    }
}
