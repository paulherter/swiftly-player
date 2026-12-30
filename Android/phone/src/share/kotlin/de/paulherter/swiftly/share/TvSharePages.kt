package de.paulherter.swiftly.share

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.Destination
import de.paulherter.swiftly.Spinner
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.ReceiveStep
import de.paulherter.swiftly.rustcore.ShareDevice
import de.paulherter.swiftly.rustcore.ShareStep
import de.paulherter.swiftly.rustcore.SharedDevices
import de.paulherter.swiftly.rustcore.ShareAgain
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.parts.SwiftlySupportTvLink
import de.paulherter.swiftly.tv.LocalBesideRestore
import de.paulherter.swiftly.tv.LocalSettingsLook
import de.paulherter.swiftly.tv.QrCode
import de.paulherter.swiftly.tv.TvAction
import de.paulherter.swiftly.tv.TvButton
import de.paulherter.swiftly.tv.TvCodeBoxes
import de.paulherter.swiftly.tv.TvEmpty
import de.paulherter.swiftly.tv.TvField
import de.paulherter.swiftly.tv.TvGroup
import de.paulherter.swiftly.tv.TvLinkButton
import de.paulherter.swiftly.tv.TvSupportColumn
import de.paulherter.swiftly.tv.TvStatusDisc
import de.paulherter.swiftly.tv.TvTheme
import de.paulherter.swiftly.tv.firstFocus
import de.paulherter.swiftly.tv.supportPress
import kotlinx.coroutines.delay

/** Eight boxes of a code stand in one line. */
private val PageWidth = 600.dp

/** A page of its own like "Protokoll teilen": the title, the content under it, back leads out. */
@Composable
private fun TvSharePage(title: String, back: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    BackHandler(onBack = back)
    Box(Modifier.fillMaxSize().background(Theme.reason), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = TvTheme.edgeTop).width(PageWidth),
               verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Text(title, style = TvTheme.titleLarge, color = Theme.font)
            content()
        }
    }
}

/** "Verbundene Geräte" (tvOS `TVConnectedDevicesView`). */
@Composable
internal fun TvDevicesPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val run = Share.giveRun(app)
    var problem by remember { mutableStateOf<String?>(null) }
    /** One target per row, for the focus of a removed one. */
    val rows = remember { mutableMapOf<String, FocusRequester>() }
    var at by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { run.load() }
    TvSharePage(translated("Verbundene Geräte"), back) {
        when (val found = run.devices) {
            SharedDevices.Loading -> Box(Modifier.fillMaxWidth().padding(top = 60.dp), contentAlignment = Alignment.Center) { Spinner(26.dp) }
            is SharedDevices.Failed -> TvEmpty(found.why.shown(), "", Glyph.CircleAlert, button = translated("Erneut versuchen") to { run.load() },
                                               buttonModifier = Modifier.focusRequester(firstFocus()), top = 20.dp)
            is SharedDevices.Found -> CompositionLocalProvider(LocalSettingsLook provides true) {
                val connect = firstFocus()
                if (found.devices.isEmpty()) TvEmpty(translated("Noch kein Gerät verbunden"),
                    translated("Hol dir deine Looks und Icons auch auf deinen anderen Geräten."), Glyph.Laptop, top = 20.dp)
                else TvGroup(null) {
                    found.devices.forEach { device ->
                        val leaving = found.leaving == device.id
                        TvAction(device.name, device.device.glyph, value = if (leaving) translated("Moment…") else translated("Verbunden am %@", day(device.since)),
                                 arrow = false, modifier = Modifier.focusRequester(rows.getOrPut(device.id) { FocusRequester() })
                                     .onFocusChanged { if (it.hasFocus) at = device.id else if (at == device.id) at = null }) {
                            // The row keeps the focus while it is leaving, so it stays a target and only does nothing.
                            if (found.leaving != null) return@TvAction
                            problem = null
                            askRemove(app, device) {
                                run.remove(device, { problem = it }) {
                                    val all = found.devices.map { it.id }
                                    val here = all.indexOf(device.id)
                                    val next = (all.getOrNull(here + 1) ?: all.getOrNull(here - 1))?.let(rows::get) ?: connect
                                    if (at == device.id) runCatching { next.requestFocus() }
                                    rows.remove(device.id)
                                }
                            }
                        }
                    }
                }
                problem?.let { Text(it, style = TvTheme.body, color = Theme.error) }
                TvGroup(null) {
                    TvAction(translated("Gerät verbinden"), Glyph.Plus, navigation = true, modifier = Modifier.focusRequester(connect)) { open(Share.connectPage()) }
                }
            }
        }
    }
}

/** "Gerät verbinden": the code is typed; a TV has no camera. */
@Composable
internal fun TvConnectPage(app: SwiftlyApplication, back: () -> Unit) {
    val run = Share.giveRun(app)
    var code by remember { mutableStateOf("") }
    DisposableEffect(Unit) { onDispose { run.close() } }
    LaunchedEffect(run.step) { if (run.step.wantsNewCode) code = "" }
    TvSharePage(translated("Gerät verbinden"), back) {
        when (val step = run.step) {
            is ShareStep.Confirm -> {
                TvQuestion(step.device, step.name, step.replaces.isNotEmpty())
                // The id of the device that leaves for the new one. Nobody is chosen beforehand.
                var leaves by remember(step) { mutableStateOf<String?>(null) }
                val first = firstFocus()
                val yes = remember { FocusRequester() }
                if (step.replaces.isNotEmpty()) CompositionLocalProvider(LocalSettingsLook provides true) {
                    TvGroup(null) {
                        step.replaces.forEachIndexed { i, device ->
                            TvAction(device.name, if (leaves == device.id) Glyph.Checkmark else device.device.glyph, value = translated("Verbunden am %@", day(device.since)),
                                     arrow = false, modifier = if (i == 0) Modifier.focusRequester(first) else Modifier) { leaves = device.id }
                        }
                    }
                    // The button takes the focus once there is a choice to confirm.
                    LaunchedEffect(leaves) { if (leaves != null) runCatching { yes.requestFocus() } }
                }
                Row(Modifier.align(Alignment.CenterHorizontally), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvButton(translated("Verbinden"), modifier = Modifier.focusRequester(if (step.replaces.isEmpty()) first else yes),
                             released = step.replaces.isEmpty() || leaves != null) { run.confirm(leaves) }
                    TvButton(translated("Abbrechen"), perform = back)
                }
            }
            is ShareStep.Connecting -> {
                TvQuestion(step.device, step.name, false)
                Box(Modifier.align(Alignment.CenterHorizontally)) { Spinner(26.dp) }
            }
            is ShareStep.Done -> TvEmpty(translated("Verbunden"), translated("%@ hat jetzt deine Looks und Icons.", step.name),
                                         step.device.glyph, button = translated("Fertig") to back, buttonModifier = Modifier.focusRequester(firstFocus()), top = 20.dp)
            ShareStep.Idle, ShareStep.Looking, is ShareStep.Failed -> {
                val busy = step is ShareStep.Looking
                val field = firstFocus()
                // The field is off while the code is looked at, which takes its focus (`TvPinEntry`); for the next try it comes back.
                LaunchedEffect(step) { if (step is ShareStep.Failed) { delay(TvTheme.focusDeadline); runCatching { field.requestFocus() } } }
                val again = step is ShareStep.Failed && step.again == ShareAgain.SAME_CODE && code.length == CODE_LENGTH
                Text(translated("Tipp den Code ein, den dein anderes Gerät zeigt."), style = TvTheme.body, color = Theme.fontQuiet)
                TvCodeBoxes(code.padEnd(CODE_LENGTH), split = CODE_LENGTH / 2)
                TvField(code, { new ->
                    val typed = typedCode(new)
                    if (typed != code) {
                        code = typed
                        if (step is ShareStep.Failed) run.close()
                        if (typed.length == CODE_LENGTH) run.look(typed)
                    }
                }, translated("Code"), Modifier.fillMaxWidth().focusRequester(field), imeAction = ImeAction.Done, keyboardType = KeyboardType.Ascii,
                    keyboardAction = { if (again) run.look(code) }, enabled = !busy)
                if (step is ShareStep.Failed) Text(step.why.shown(), style = TvTheme.body, color = Theme.error)
                if (again) TvButton(translated("Erneut versuchen")) { run.look(code) }
            }
        }
    }
}

@Composable
private fun TvQuestion(device: ShareDevice, name: String, replaces: Boolean) =
    TvEmpty(translated("Dieses Gerät verbinden?"), question(name, replaces), device.glyph, top = 20.dp)

/** The support page [ask], or the code that takes its place. */
@Composable
internal fun TvAskOrReceive(app: SwiftlyApplication, first: FocusRequester, ask: @Composable (extra: @Composable () -> Unit) -> Unit) {
    // Nothing is sold here: the page is the code, and back leads out of it.
    val alone = remember { !app.support.sells }
    var receiving by remember { mutableStateOf(alone) }
    var returned by remember { mutableStateOf(false) }
    if (app.support.byCode) {
        if (receiving) { TvSupportColumn { TvReceiveBody(app, { receiving = false }) { app.support.tvPanel.value = null } }; return }
        // From the field back to the code.
        BackHandler { receiving = true }
        LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } }
        return ask {}
    }
    if (receiving) { TvSupportColumn { TvReceiveBody(app) { if (alone) app.support.tvPanel.value = null else { returned = true; receiving = false } } }; return }
    // Back from the code: its button is gone, so the page takes the focus again.
    LaunchedEffect(Unit) { if (returned) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } } }
    ask {
        if (LocalBesideRestore.current) SwiftlySupportTvLink(translated("Ich bin schon Unterstützer"), supportPress, Share.receiveRun(app).ended) { receiving = true }
        else Column(Modifier.padding(top = 10.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TvLinkButton(translated("Ich bin schon Unterstützer")) { receiving = true }
            Share.receiveRun(app).ended?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, textAlign = TextAlign.Center) }
        }
    }
}

/** "Ich bin schon Unterstützer", or "Swiftly unterstützen" where nothing is sold ([key] leads to that build's own field): the QR code and the short code. Connected, the support page changes to its thanks by itself. */
@Composable
private fun TvReceiveBody(app: SwiftlyApplication, key: (() -> Unit)? = null, back: () -> Unit) {
    val run = Share.receiveRun(app)
    LaunchedEffect(Unit) { run.open() }
    DisposableEffect(Unit) { onDispose { run.close() } }
    BackHandler(onBack = back)
    val focus = firstFocus()
    Column(Modifier.width(PageWidth).padding(top = 12.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Text(translated(if (key != null) "Swiftly unterstützen" else "Ich bin schon Unterstützer"), style = TvTheme.titleLarge, color = Theme.font)
        when (val step = run.step) {
            ReceiveStep.Idle, ReceiveStep.Opening, ReceiveStep.Done -> Text(translated("Code wird geholt"), style = TvTheme.body, color = Theme.fontQuiet)
            is ReceiveStep.Showing -> {
                Text(translated(if (key != null) "Scann den Code mit dem Handy." else "Scann den Code mit dem Handy, auf dem du Unterstützer bist. Oder tipp ihn dort im Profil unter „Verbundene Geräte“ ein."),
                     style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center)
                QrCode(step.link, 130.dp, translated("Code"))
                TvCodeBoxes(step.code.filter { it != '-' }, split = CODE_LENGTH / 2)
                Text(waitLine(secondsLeft(run)), style = TvTheme.small, color = Theme.fontQuiet)
            }
            is ReceiveStep.Failed -> {
                TvStatusDisc(Glyph.CircleAlert)
                Text(step.why.shown(), style = TvTheme.body, color = Theme.error, textAlign = TextAlign.Center)
                // The button goes with the message; the focus moves on before it does.
                TvButton(translated("Neuen Code holen")) { runCatching { focus.requestFocus() }; run.open() }
            }
        }
        TvButton(translated("Abbrechen"), modifier = Modifier.focusRequester(focus), perform = back)
        if (key != null) app.support.keyWord?.let { TvLinkButton(it, perform = key) }
    }
}
