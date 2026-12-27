package de.paulherter.swiftly

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.SystemClock
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyCloseButton
import de.paulherter.swiftly.design.parts.SwiftlyPlayerSkipPill
import de.paulherter.swiftly.rustcore.IntroPatience
import de.paulherter.swiftly.rustcore.asksForIntros
import de.paulherter.swiftly.rustcore.introWaitSeconds
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tv.TvOfferingPill
import de.paulherter.swiftly.tv.TvTheme
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull

private sealed interface IntroPhase {
    data object Asking : IntroPhase
    data class Playing(val addresses: List<String>, val index: Int) : IntroPhase
    data object Film : IntroPhase
}

/**
 * **What the server wants shown before the film** (Jellyfin's `Intros`: prerolls and cinema mode plugins), then the film
 * itself (iOS `IntroStage`). In front of the player instead of inside it: an intro has no timeline, no tracks and no resume
 * position. Whatever goes wrong here leads to the film.
 */
@Composable
internal fun IntroStage(app: SwiftlyApplication, wish: PlayRequest, smallWindow: Boolean, close: () -> Unit, film: @Composable () -> Unit) {
    var phase by remember { mutableStateOf(if (asks(app, wish)) IntroPhase.Asking else IntroPhase.Film) }
    val now = phase
    if (now == IntroPhase.Film) { film(); return }

    LaunchedEffect(Unit) {
        val found = withTimeoutOrNull((introWaitSeconds() * 1000).toLong()) {
            try { app.rk.introAddresses(wish.id, app.maxBitrateNow()) }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { AppLog.writeOut("[Intro] ${e.message}"); emptyList() }
        }
        if (phase == IntroPhase.Asking) phase = if (found.isNullOrEmpty()) IntroPhase.Film else IntroPhase.Playing(found, 0)
    }
    BackHandler { close() }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        if (now is IntroPhase.Playing) key(now.index) {
            IntroClip(app, now.addresses[now.index], smallWindow, close) {
                phase = if (now.index + 1 < now.addresses.size) now.copy(index = now.index + 1) else IntroPhase.Film
            }
        }
    }
}

private fun asks(app: SwiftlyApplication, wish: PlayRequest): Boolean {
    val group = app.gemeinsam.value
    val shared = (group.group != null && group.queueTitle == wish.id) || Handoff.receives(wish.id)
    return !wish.restored && asksForIntros(wish.since ?: 0.0, app.downloads.file(wish.id) != null, shared)
}

@Composable
private fun IntroClip(app: SwiftlyApplication, address: String, smallWindow: Boolean, close: () -> Unit, done: () -> Unit) {
    val context = LocalContext.current
    val engine = remember { PlayerEngine(context, app.isTv) }
    val finish by rememberUpdatedState(done)
    var over by remember { mutableStateOf(false) }

    IntroSound(engine)
    IntroScreenOn()
    val life = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(Unit) {
        engine.onEvents { e ->
            if (e == PlayerEngine.Event.Ended || e == PlayerEngine.Event.Error) { AppLog.writeOut("[Intro] $e"); over = true }
        }
        engine.media3Configure(app.settings.passthrough, false, app.settings.bufferLevel, app.settings.multiChannelAudio)
        engine.openMedia3(StreamForwarder.gemeinsam.address(address), null, emptyList())
        engine.play()
        onDispose { engine.onEvents(null); engine.detach(); engine.media3Down() }
    }
    DisposableEffect(life) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_STOP) engine.pause()
            if (event == Lifecycle.Event.ON_START) engine.play()
        }
        life.addObserver(observer)
        onDispose { life.removeObserver(observer) }
    }
    LaunchedEffect(over) { if (over) finish() }
    LaunchedEffect(Unit) {
        fun seconds() = SystemClock.elapsedRealtime() / 1000.0
        IntroPatience(seconds()).use { patience ->
            while (!over) {
                delay(250)
                if (patience.isOver(engine.time / 1000.0, seconds(), !engine.wantsPlay)) { AppLog.writeOut("[Intro] stands still"); over = true }
            }
        }
    }

    Box(Modifier.fillMaxSize()) {
        AndroidView(factory = { FrameLayout(it).also(engine::attach) }, modifier = Modifier.fillMaxSize())
        if (smallWindow) return@Box
        if (app.isTv) {
            val focus = remember { FocusRequester() }
            LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
            TvOfferingPill(translated("Intro überspringen"), share = null, seconds = null, running = true, length = SKIP_BUTTON_SECONDS,
                modifier = Modifier.align(Alignment.BottomEnd).padding(TvTheme.edgeTop).focusRequester(focus)) { over = true }
        } else {
            Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(SwiftlyTokens.Spacing.lg.dp)) {
                Box(Modifier.align(Alignment.TopEnd)) { SwiftlyCloseButton(translated("Player schließen"), AppIcons, close) }
                SwiftlyPlayerSkipPill(translated("Intro überspringen"), AppIcons, onClick = { over = true }, modifier = Modifier.align(Alignment.BottomEnd))
            }
        }
    }
}

/** Takes the sound from other apps while the intro plays, and stands still while a call or an alarm has it. */
@Composable
private fun IntroSound(engine: PlayerEngine) {
    val context = LocalContext.current
    DisposableEffect(Unit) {
        val manager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> engine.pause()
                    AudioManager.AUDIOFOCUS_GAIN -> engine.play()
                }
            }.build()
        manager.requestAudioFocus(request)
        onDispose { manager.abandonAudioFocusRequest(request) }
    }
}

@Composable
private fun IntroScreenOn() {
    val window = LocalContext.current.activity()?.window ?: return
    DisposableEffect(window) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
}
