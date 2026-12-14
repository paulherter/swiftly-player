package de.paulherter.swiftly

import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Bundle
import android.util.Rational
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import de.paulherter.swiftly.rustcore.LiveHandoffPart
import de.paulherter.swiftly.rustcore.LivePhase
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import androidx.compose.runtime.State
import de.paulherter.swiftly.rustcore.LiveTuneFailure
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.SecondaryButton
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

/**
 * **The live player (phone)**, twin of `Sources/iOS/LivePlayerView.swift`: the picture, a title block, a glass capsule, no
 * timeline. Swipe up = next channel, down = previous (the core zaps and debounces); the time left is text from the core.
 * Its own activity so the system can shrink it into the small window (picture-in-picture over the system gesture).
 */
class LivePlayerActivity : ComponentActivity() {
    private val smallWindow = mutableStateOf(false)
    private var store: LiveStore? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = androidx.activity.SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        val app = application as SwiftlyApplication
        val live = LiveStore.shared(app) ?: run { finish(); return }
        store = live
        WindowCompat.getInsetsController(window, window.decorView).apply {
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            hide(WindowInsetsCompat.Type.systemBars())
        }
        if (android.os.Build.VERSION.SDK_INT >= 31 && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            runCatching { setPictureInPictureParams(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setAutoEnterEnabled(true).build()) }
        }
        setInterContent { LivePlayerScreen(live, smallWindow.value) { live.stop(); finish() } }
    }

    override fun onStart() { super.onStart(); store?.visible(true); store?.background(false) }
    override fun onStop() {
        super.onStop()
        // Not for the small window: the picture keeps running there.
        if (!isInPictureInPictureMode) { store?.visible(false); store?.background(true) }
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        // Before Android 12 there is no automatic shrinking, so the hint stays on leaving.
        if (!isFinishing && android.os.Build.VERSION.SDK_INT < 31 && packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) {
            runCatching { enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).build()) }
        }
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        smallWindow.value = isInPictureInPictureMode
        (application as SwiftlyApplication).smallWindow.value = isInPictureInPictureMode
        // Out of the small window without the activity coming back to the front: swiped away.
        if (!isInPictureInPictureMode && !lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) { store?.stop(); finish() }
    }

    override fun onDestroy() {
        super.onDestroy()
        store?.detach()
        (application as SwiftlyApplication).smallWindow.value = false
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LivePlayerScreen(store: LiveStore, small: Boolean, close: () -> Unit) {
    var listOpen by remember { mutableStateOf(false) }
    var drag by remember { mutableStateOf(0f) }
    val menuSession = remember { PlayerMenuSession() }
    // The core says when the session is over (Stop from the X, a lost server): leave the screen then, too.
    val phase = store.phase
    val dimmed = phase is LivePhase.Selecting || phase is LivePhase.Opening || phase is LivePhase.Retuning || phase is LivePhase.Failed
    val current = store.tunedId?.let { store.row(it) }
    BackHandler { close() }
    Box(Modifier.fillMaxSize().background(Color.Black)
        .pointerInput(Unit) {
            detectVerticalDragGestures(onDragEnd = {
                // Swipe up = next channel, down = previous.
                if (drag < -60f) store.zap(false) else if (drag > 60f) store.zap(true)
                drag = 0f
            }, onDragCancel = { drag = 0f }) { _, amount -> drag += amount }
        }) {
        DisposableEffect(store) { onDispose { } }
        AndroidView(factory = { ctx -> FrameLayout(ctx).also { store.attach(it) } }, modifier = Modifier.fillMaxSize().alpha(if (dimmed) 0.35f else 1f))
        if (!small) Column(Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp)) {
            TopBar(store, current, menuSession, { listOpen = true }, close)
            Box(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
                when (val p = phase) {
                    is LivePhase.Failed -> FailureCard(store, p.failure)
                    is LivePhase.Opening, is LivePhase.Selecting, is LivePhase.Retuning -> CircularProgressIndicator(color = Color.White)
                    else -> if (store.waitingForPicture) CircularProgressIndicator(color = Color.White)
                }
            }
            // The hand-over answer: a failure shows the core's sentence (tap to dismiss); a sent channel just clears.
            when (val h = store.handoff) {
                is LiveHandoffPart.Failed -> Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    Text(h.reason, color = Color.White, textAlign = TextAlign.Center, style = Theme.listTitle.copy(fontSize = 14.sp),
                        modifier = Modifier.clip(CircleShape).background(Color.Black.copy(alpha = 0.6f)).clickable { store.dismissHandoff() }.padding(horizontal = 16.dp, vertical = 10.dp))
                }
                is LiveHandoffPart.Sent -> LaunchedEffect(h) { store.dismissHandoff() }
                else -> {}
            }
            val previous = store.previous()
            if (previous != null && store.tunedId != previous.id) {
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                    Text(translated("Zurück zu %@", previous.name), color = Color.White, style = Theme.listTitle.copy(fontSize = 14.sp),
                        modifier = Modifier.clip(CircleShape).background(Color.White.copy(alpha = 0.18f)).clickable { store.goPrevious() }.padding(horizontal = 14.dp, vertical = 8.dp))
                }
            }
        }
    }
    if (!small) LiveMenus(store, menuSession)
    if (listOpen && !small) ModalBottomSheet(onDismissRequest = { listOpen = false }, containerColor = Theme.reason) {
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = 520.dp).padding(horizontal = 20.dp)) {
            item { Text(translated("Sender"), color = Theme.font, style = Theme.titleLarge.copy(fontSize = 22.sp), modifier = Modifier.padding(vertical = 8.dp)) }
            items(store.menuChannels(), key = { it.id }) { c ->
                Row(Modifier.fillMaxWidth().clickable { store.select(c.id); listOpen = false }.padding(vertical = 12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(c.number, color = Theme.fontQuiet)
                    Text(c.name, color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}

@Composable
private fun TopBar(store: LiveStore, row: de.paulherter.swiftly.rustcore.LiveChannelRow?, session: PlayerMenuSession, openList: () -> Unit, close: () -> Unit) {
    val app = LocalContext.current.applicationContext as SwiftlyApplication
    val targets by app.playTargets
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Column(Modifier.weight(1f)) {
            if (row != null) {
                Text(row.now?.title ?: row.channel.name, color = Color.White, style = Theme.listTitle.copy(fontSize = 17.sp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(listOfNotNull(row.channel.number + " " + row.channel.name, row.remainingText).joinToString(" · "),
                    color = Color.White.copy(alpha = 0.7f), style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis)
                // "Danach 21:00 Tatort" / "Danach keine Daten", ready text from the core (design: the line under the title).
                row.afterText?.let { Text(it, color = Color.White.copy(alpha = 0.7f), style = Theme.listTitle.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal), maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
        }
        // The capsule of the VOD player ([Sender] Ton und Untertitel, Einstellungen, Übergeben) and the X; the core builds the levels.
        BarCapsule(showFolgen = false, folgenOpen = false, showHandoff = store.handoff !is LiveHandoffPart.Unavailable && targets.isNotEmpty(),
            session = session, active = true, folgen = {}, close = close,
            leading = { BarGlyph(Glyph.Rows, translated("Sender"), 44.dp, false, true, Modifier, openList) })
    }
}

/** What the menu layer needs from the live session: every level built by the core, every press given back to it. */
@Composable
private fun LiveMenus(store: LiveStore, session: PlayerMenuSession) {
    val app = LocalContext.current.applicationContext as SwiftlyApplication
    val targets by app.playTargets
    LaunchedEffect(Unit) { runCatching { app.playTargetsRefresh() } }
    LaunchedEffect(session.isOpen, session.kind) {
        if (session.isOpen && session.kind != null) {
            val t = store.tracks
            session.audioSelected = t?.audio?.firstOrNull { it.selected }?.index?.toInt() ?: -1
            session.subtitleSelected = if (t?.subtitlesOff == true) -1 else t?.subtitles?.firstOrNull { it.selected }?.index?.toInt() ?: -1
        }
    }
    PlayerMenuLayer(session, {
        val e = app.settings
        store.menus(de.paulherter.swiftly.rustcore.PlayerMenusInputs(
            language = de.paulherter.swiftly.shared.Texts.language, techBadge = e.techBadge, group = null, look = lookInfo(app),
            seasons = emptyList(), shownSeason = null,
            handoff = store.handoffInput(targets.map { de.paulherter.swiftly.rustcore.PlayerMenuHandoffDevice(it.deviceID, it.name, de.paulherter.swiftly.rustcore.TakeoverDevice.TV, null) }),
            airplay = false))
    }, canReport = false, canLock = false, press = { a ->
        when (val rest = store.pressMenu(a)) {
            null -> {}
            is PlayerMenuAction.TechBadge -> app.settings.techBadge = rest.on
            is PlayerMenuAction.Look -> app.settings.subtitleLook = String(de.paulherter.swiftly.rustcore.subtitleLookWrite(rest.look))
            is PlayerMenuAction.Handoff -> targets.firstOrNull { it.deviceID == rest.sessionId }?.let { t -> store.handOver(t.deviceID, t.name) }
            else -> {}
        }
    })
}

@Composable
private fun FailureCard(store: LiveStore, failure: LiveTuneFailure) {
    val text = store.failureText(failure)
    Column(Modifier.widthIn(max = 420.dp).clip(RoundedCornerShape(20.dp)).background(Color.Black.copy(alpha = 0.6f)).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(text.text, color = Color.White, textAlign = TextAlign.Center, style = Theme.listTitle.copy(fontSize = 17.sp))
        text.detail?.let { Text(it, color = Color.White.copy(alpha = 0.7f), textAlign = TextAlign.Center, style = Theme.listTitle.copy(fontSize = 14.sp, fontWeight = FontWeight.Normal)) }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            PrimaryButton(translated("Erneut versuchen"), stretches = false) { store.retry() }
            val other = store.busy?.candidates?.firstOrNull()
            if (failure is LiveTuneFailure.TunerBusy && failure.canEnd && other != null)
                SecondaryButton(translated("Anderen Stream beenden"), stretches = false) { store.endOtherSession(other.sessionId) }
        }
    }
}
