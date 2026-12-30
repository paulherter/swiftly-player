package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.AccountSwitchTransition
import de.paulherter.swiftly.ProfilePickerRule
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.parts.SwiftlyTvLook as Look
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay

/** The picture (tvOS `SwiftlySwitcher.screenAvatar`, the wide screen's one TV step up). */
private val pickerPicture = Look.dp(Look.person)

/** The way back from "off": the same setting as the picker's switch, in Profile > Konto. */
@Composable
internal fun AskAtLaunchRow(app: SwiftlyApplication) {
    var asks by remember { mutableStateOf(ProfilePickerRule.asks(app)) }
    TvToggleRow(translated("Beim Start fragen, wer schaut"), asks, Glyph.Cluster) {
        asks = !asks; ProfilePickerRule.set(app, asks)
    }
}

/**
 * Asks for the focus until it is [inside], and again whenever it leaves. Not while something lies over the page ([covered]: the crash notice):
 * the page would take the focus from it, nothing would be lit and OK would press what is hidden.
 */
@Composable
internal fun AskUntilInside(inside: () -> Boolean, covered: Boolean, ask: (tries: Int) -> Unit) {
    val now = inside()
    LaunchedEffect(now, covered) {
        if (now || covered) return@LaunchedEffect
        delay(TvTheme.focusDeadline)
        var tries = 0
        while (!inside() && tries++ < 200) {
            ask(tries)
            withFrameNanos { }
            if (inside()) break
            delay(TvTheme.focusDeadline)
        }
    }
}

/**
 * **"Wer schaut?"** at cold start. Mirrors `ProfilePicker` (tvOS). Sits above the blurred home page of
 * the last profile (opaque surface below API 31, which has no blur); a press starts the ordinary account switch. Focus from the switch upwards goes
 * back to the avatar that was focused last.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvProfilePicker(app: SwiftlyApplication, close: () -> Unit, notice: (String) -> Unit) {
    val accounts = remember { ProfilePickerRule.accounts(app) }
    val rows = remember { ProfilePickerRule.rows(accounts) }
    val twice = remember { ProfilePickerRule.sharedNames(accounts.map { it.name }) }
    var asks by remember { mutableStateOf(ProfilePickerRule.asks(app)) }
    var lastAvatar by remember { mutableStateOf(accounts.firstOrNull { it.active }?.id ?: accounts.firstOrNull()?.id ?: "") }
    val requesters = remember { accounts.associate { it.id to FocusRequester() } }
    val askSwitch = remember { FocusRequester() }
    val density = LocalDensity.current.density
    val calm = motionReduced()
    val waits = AccountSwitchTransition.waits
    val context = LocalContext.current
    var shown by remember { mutableStateOf(false) }
    // Staged in from the first frame on: nothing covers the page at launch any more.
    LaunchedEffect(Unit) { shown = true }
    // **Focus is asked for until it is inside the picker** (and again whenever it leaves): the old single request after 60 ms was
    // swallowed by `runCatching` when the avatar was not attached or the window had no focus yet (slow first frame, a page
    // below that grabbed focus after it), and nobody asked again: no avatar lit, keys did nothing. Same pattern as `TvStart`.
    var inside by remember { mutableStateOf(false) }
    val windowInfo = androidx.compose.ui.platform.LocalWindowInfo.current
    AskUntilInside({ inside }, covered = LocalFocusLocked.current) { tries ->
        // One line per request (result + window focus), so a picker without a lit avatar can be read from `adb logcat -s Swiftly`.
        val result = runCatching { requesters[lastAvatar]?.requestFocus() }
        android.util.Log.i("Swiftly", "[Profilwahl] Fokusanfrage $tries: ${result.fold({ "ergebnis=$it" }, { "fehler=$it" })} fenster=${windowInfo.isWindowFocused} drin=$inside")
    }
    // The press: the still image lies on top by now, the picker goes away underneath it.
    val backState = remember { AccountSwitchTransition.back }
    LaunchedEffect(AccountSwitchTransition.back) { if (AccountSwitchTransition.back != backState) close() }
    // Neither focus nor Back reach the page below: Back leaves to the Home Screen.
    BackHandler { (context as? android.app.Activity)?.finish() }

    @Composable fun entrance(index: Int): Modifier {
        // Each part 80 ms after the one before it (`AccountSwitchCurve.railsSeason`); all at once under "Reduce motion".
        var due by remember { mutableStateOf(false) }
        LaunchedEffect(shown) { if (shown) { if (!calm) delay(index * 80L); due = true } }
        val step by animateFloatAsState(if (due) 1f else 0f, if (calm) Motion.fadeReduced() else Motion.change(), label = "auftritt")
        return Modifier.alpha(step).scale(if (calm) 1f else 0.97f + 0.03f * step)
    }

    Box(Modifier.fillMaxSize().onFocusChanged { inside = it.hasFocus }.focusGroup()) {
        Column(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage).padding(top = TvTheme.pickerTop),
               horizontalAlignment = Alignment.CenterHorizontally) {
            Text(translated("Wer schaut?"), style = TvTheme.titleLarge.copy(letterSpacing = (-0.4).sp), color = Theme.fontText,
                 modifier = Modifier.height(TvTheme.pickerPictures).then(entrance(0)).semantics { heading() })
            // Full rows of five, a last row with fewer stands centred below them.
            Column(Modifier.fillMaxWidth().then(entrance(1)), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                rows.forEachIndexed { r, row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(Look.dp(Look.personGap)), verticalAlignment = Alignment.Top) {
                        row.forEachIndexed { i, a ->
                            val frameRect = remember { arrayOf(Rect.Zero) }
                            // Focus never leaves the picker: nothing above the first row, nothing beyond the ends.
                            Box(Modifier.width(Look.dp(Look.personField)).focusRequester(requesters.getValue(a.id)).focusProperties {
                                if (r == 0) up = FocusRequester.Cancel
                                // Down reaches "Immer fragen" in the bottom-left corner from every picture of the last row (it lies outside
                                // the picture's column, so the geometric search found nothing below).
                                if (r == rows.lastIndex) down = askSwitch
                                if (i == 0) left = FocusRequester.Cancel
                                if (i == row.lastIndex) right = FocusRequester.Cancel
                            }) {
                                // Picture and name are one tile and grow together; no veil at rest and no ring (nobody is "on" a profile yet).
                                FocusArea(Modifier.fillMaxWidth(), magnifier = Look.personFocus,
                                    focusChanged = { f -> if (f) lastAvatar = a.id }, press = true,
                                    perform = {
                                        if (waits) return@FocusArea
                                        val there = ProfilePickerRule.accounts(app)
                                        if (there.none { it.id == a.id }) {
                                            notice(translated("Das Profil gibts nicht mehr. Du bist bei %@.", app.username()))
                                            close(); return@FocusArea
                                        }
                                        TvSwitchMemory.fromPicker = true
                                        AccountSwitchTransition.start(app, a.id, a.name, a.image, frameRect[0], Theme.reason, density, calm)
                                    }) { focus ->
                                    val light by animateFloatAsState(if (focus) 1f else Look.personRest, if (calm) Motion.fadeReduced() else Motion.change(), label = "profilLicht")
                                    Column(Modifier.fillMaxWidth().graphicsLayer { alpha = light }.semantics(mergeDescendants = true) {
                                               contentDescription = "${a.name}, ${a.server}. " + translated("Mit diesem Profil weiter")
                                           }, horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                        Box(Modifier.size(pickerPicture).onGloballyPositioned { frameRect[0] = it.boundsInRoot() }.clip(CircleShape)) {
                                            AccountCircle(a.name, a.image, pickerPicture)
                                        }
                                        Text(a.name, color = Theme.fontText, fontSize = 15.sp, letterSpacing = 0.12.sp, maxLines = 2,
                                             overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                                        if (a.name in twice) Text(a.server, style = TvTheme.tileSubline, color = Theme.fontVeryQuiet, maxLines = 1,
                                             overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Row(Modifier.align(Alignment.BottomStart).padding(start = TvTheme.edgePage, bottom = TvTheme.edgeTop).then(entrance(accounts.size + 1)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            // Up from the switch: back to the avatar we left, not to whichever lies geometrically above.
            Box(Modifier.focusRequester(askSwitch).focusProperties {
                up = requesters[lastAvatar] ?: FocusRequester.Default
                down = FocusRequester.Cancel; left = FocusRequester.Cancel; right = FocusRequester.Cancel
            }) {
                FocusArea(magnifier = 1f, press = true, perform = { if (!waits) { asks = !asks; ProfilePickerRule.set(app, asks) } }) { focus ->
                    Row(Modifier.height(TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.cornerRow))
                            .background(tvRowSurface(focus)).padding(horizontal = 13.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(translated("Immer fragen"), style = TvTheme.body.copy(fontWeight = FontWeight.Medium), color = tvRowInk(focus, Theme.fontQuiet), maxLines = 1)
                        // The settings switch (white knob, a dark off track on the white row), as tvOS draws it here.
                        TvToggle(asks, focus = focus)
                    }
                }
            }
        }
    }
}
