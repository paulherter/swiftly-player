package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.animation.core.animateFloatAsState
import de.paulherter.swiftly.ServerKind
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.knownServerEntry
import de.paulherter.swiftly.rememberUnreadableRead
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.toCore
import de.paulherter.swiftly.shared.Theme

/**
 * The first page of the app, before any server is known (`TVFirstStartView`): the core's sign-in flow for every kind.
 * `finished`: signed in and connected, the session is stored already.
 */
@Composable
fun TvFirstStartFlow(app: SwiftlyApplication, finished: () -> Unit) {
    /** The server of a "Neu anmelden nötig" row that was pressed: its sign-in stands instead (phone `FirstStartFlow`). */
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    var user by rememberSaveable { mutableStateOf<String?>(null) }
    val refused by rememberUnreadableRead(app)
    val kind = chosen?.let { ServerKind.from(it) }
    if (kind != null) {
        val known = knownServerEntry(kind, address, user, firstStart = true)
        TvLoginFlowPage(app, known ?: LoginFlowEntry.FirstRun, back = { chosen = null }, finished = finished, startKind = if (known == null) kind.toCore() else null)
    } else refused?.let { rows ->  // The page waits for the answer, so its focus is right from the first frame.
        TvLoginFlowPage(app, LoginFlowEntry.FirstRun, back = {}, finished = finished, refused = rows.takeIf { it.rows.isNotEmpty() },
                        signInAgain = { picked, at, who -> address = at; user = who; chosen = picked.raw })
    }
}

/**
 * "Server hinzufügen" from the profile and the plus on an account of a known server (`TVAddServerFlow`). Without `kind` the kinds come
 * first; with it (a second account on a known server) the page goes straight to that kind's sign-in. `close` leaves the whole flow.
 */
@Composable
fun TvAddServerFlow(app: SwiftlyApplication, kind: ServerKind?, preset: String?, close: () -> Unit, presetUser: String? = null,
                     /** A sign-in went through; defaults to leaving the flow (`close`). */ finished: () -> Unit = close) {
    val known = kind?.let { knownServerEntry(it, preset, presetUser) }
    TvLoginFlowPage(app, known ?: LoginFlowEntry.AddServer, back = close, finished = finished, startKind = if (known == null) kind?.toCore() else null)
}

/**
 * Mirrors `ProfileCharacter` under `ProfilePickerStyle`: **a profile picture to choose, round.** At
 * rest the picture is dimmed; focus is the white ring with a gap and the magnification of the cold-start
 * picker (`TvProfilePicker`), never the accent. `overlay` sits on the upper right edge (the PIN mark).
 */
@Composable
internal fun TvPickCircle(name: String, image: String?, size: Dp, modifier: Modifier = Modifier,
                          description: String = name, overlay: @Composable () -> Unit = {}, custom: (@Composable () -> Unit)? = null, perform: () -> Unit) {
    FocusArea(modifier, magnifier = TvTheme.focusPillMagnifier, perform = perform) { focus ->
        val dim by animateFloatAsState(if (focus) 0f else TvSpec.pickerDimIdleOpacity, tvTween(TvSpec.focusMs), label = "dim")
        val ring by animateFloatAsState(if (focus) 1f else 0f, tvTween(TvSpec.focusMs), label = "ring")
        Box(Modifier.size(size).semantics { contentDescription = description }
                .drawWithContent {
                    drawContent()
                    if (ring > 0f) drawCircle(Color.White, alpha = ring,
                        radius = this.size.minDimension / 2 + (TvSpec.pickerRingGap + TvSpec.pickerRingWidth / 2).toPx(),
                        style = Stroke(TvSpec.pickerRingWidth.toPx()))
                }) {
            Box(Modifier.size(size).clip(CircleShape)) {
                if (custom != null) custom() else AccountCircle(name, image, size)
                Box(Modifier.size(size).background(Theme.reason.copy(alpha = dim)))
            }
            Box(Modifier.align(androidx.compose.ui.Alignment.TopEnd)) { overlay() }
        }
    }
}
