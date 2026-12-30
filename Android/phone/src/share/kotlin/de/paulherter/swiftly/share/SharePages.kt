package de.paulherter.swiftly.share

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.AppLogin
import de.paulherter.swiftly.AppRow
import de.paulherter.swiftly.Choice
import de.paulherter.swiftly.Destination
import de.paulherter.swiftly.HintStrip
import de.paulherter.swiftly.LoginDock
import de.paulherter.swiftly.ProfileRow
import de.paulherter.swiftly.SettingGroup
import de.paulherter.swiftly.SettingPage
import de.paulherter.swiftly.SheetRequest
import de.paulherter.swiftly.Subpage
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyCode
import de.paulherter.swiftly.design.parts.SwiftlyLoginText
import de.paulherter.swiftly.design.parts.SwiftlyLoginTextRole
import de.paulherter.swiftly.design.parts.SwiftlyLoginTitle
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySettingGroup
import de.paulherter.swiftly.design.parts.SwiftlySpinner
import de.paulherter.swiftly.design.parts.SwiftlyStatusAction
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import de.paulherter.swiftly.pressText
import de.paulherter.swiftly.rustcore.ReceiveStep
import de.paulherter.swiftly.rustcore.ShareDevice
import de.paulherter.swiftly.rustcore.ShareStep
import de.paulherter.swiftly.rustcore.SharedDevice
import de.paulherter.swiftly.rustcore.SharedDevices
import de.paulherter.swiftly.rustcore.ShareAgain
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tv.QrCode
import de.paulherter.swiftly.tv.TvPanelPlace
import kotlinx.coroutines.delay

/** "Verbundene Geräte" (iOS `ConnectedDevicesView`): the list, a sheet to remove one, the way to connect another. */
@Composable
internal fun DevicesPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val run = Share.giveRun(app)
    var problem by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { run.load() }
    Box(Modifier.fillMaxSize()) {
        SettingPage(translated("Verbundene Geräte"), back, trimFirstGroup = true, readAt = Alignment.Start) {
            when (val found = run.devices) {
                SharedDevices.Loading -> Box(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.cardGap.dp), contentAlignment = Alignment.Center) { SwiftlySpinner() }
                is SharedDevices.Failed -> SwiftlyStatusPage(SwiftlyStatusMode.Error, placement = SwiftlyStatusPlacement.Inline,
                    symbol = AppLogin.glyph(Glyph.CircleAlert), title = found.why.shown(),
                    primary = SwiftlyStatusAction(translated("Erneut versuchen")) { run.load() }, look = AppLogin.status)
                is SharedDevices.Found -> {
                    if (found.devices.isEmpty()) SwiftlyStatusPage(SwiftlyStatusMode.Empty, placement = SwiftlyStatusPlacement.Inline,
                        symbol = AppLogin.glyph(Glyph.Laptop), title = translated("Noch kein Gerät verbunden"),
                        text = translated("Hol dir deine Looks und Icons auch auf deinen anderen Geräten."), look = AppLogin.status)
                    else SettingGroup("") {
                        found.devices.forEach { device ->
                            val leaving = found.leaving == device.id
                            SwiftlyRow(SwiftlyRowMode.Action, device.name, icon = AppRow.icon(device.device.glyph),
                                       under = translated("Verbunden am %@", day(device.since)), value = if (leaving) translated("Moment…") else null,
                                       trailingIcon = if (leaving) null else AppLogin.glyph(Glyph.More), look = AppRow.look, enabled = !leaving,
                                       action = { askRemove(app, device) { run.remove(device, { problem = it }) } })
                        }
                    }
                    SettingGroup("") { ProfileRow(Glyph.Plus, translated("Gerät verbinden")) { open(Share.connectPage()) } }
                }
            }
        }
        HintStrip(problem, Modifier.align(Alignment.TopCenter)) { problem = null }
    }
}

/** What a removed device loses, and the one action; on TV with "Abbrechen", as the question stands in the middle there. */
internal fun askRemove(app: SwiftlyApplication, device: SharedDevice, remove: () -> Unit) {
    val stay = if (app.isTv) listOf(Choice("bleibt", translated("Abbrechen"))) else emptyList()
    app.sheet.value = SheetRequest(device.name, stay + Choice("weg", translated("Entfernen")), null,
        mapOf("weg" to Glyph.Papierkorb), cautionary = setOf("weg"), tvPlace = TvPanelPlace.Center,
        note = translated("Das Gerät verliert dann seine Looks und Icons. Das kann bis zu 30 Tage dauern. Du kannst es jederzeit neu verbinden.")) { if (it == "weg") remove() }
}

/** "Gerät verbinden" (iOS `ConnectDeviceView`): the code of the other device, the question, done. */
@Composable
internal fun ConnectPage(app: SwiftlyApplication, back: () -> Unit) {
    val run = Share.giveRun(app)
    var code by remember { mutableStateOf("") }
    val step = run.step
    // The id of the device that leaves for the new one. Nobody is chosen beforehand.
    var leaves by remember(step) { mutableStateOf<String?>(null) }
    DisposableEffect(Unit) { onDispose { run.close() } }
    Share.LinkTaker { link -> if (run.step !is ShareStep.Connecting) { code = typedCode(link); run.look(link) } }
    LaunchedEffect(step) { if (step.wantsNewCode) code = "" }
    Subpage(app, form = translated("Gerät verbinden"), back = back, dock = {
        when (step) {
            is ShareStep.Confirm -> {
                LoginDock.Primary(translated("Verbinden"), enabled = step.replaces.isEmpty() || leaves != null) { run.confirm(leaves) }
                LoginDock.Quiet(translated("Abbrechen")) { code = ""; run.close() }
            }
            is ShareStep.Connecting -> LoginDock.Primary(translated("Verbinden"), busy = true) {}
            is ShareStep.Done -> LoginDock.Primary(translated("Fertig"), onClick = back)
            is ShareStep.Failed -> if (step.again == ShareAgain.SAME_CODE && code.length == CODE_LENGTH)
                LoginDock.Primary(translated("Erneut versuchen")) { run.look(code) }
            ShareStep.Idle, ShareStep.Looking -> Unit
        }
    }) {
        Column(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.cardGap.dp), horizontalAlignment = Alignment.CenterHorizontally,
               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.blockGap.dp)) {
            when (step) {
                is ShareStep.Confirm -> {
                    Question(step.device, step.name, step.replaces.isNotEmpty())
                    // The page already stands on its margin; `SettingGroup` would add it a second time.
                    if (step.replaces.isNotEmpty()) SwiftlySettingGroup(margin = 0.dp, look = AppRow.look) {
                        step.replaces.forEach { device ->
                            SwiftlyRow(SwiftlyRowMode.Action, device.name, icon = AppRow.icon(device.device.glyph), under = translated("Verbunden am %@", day(device.since)),
                                       trailingIcon = if (leaves == device.id) AppLogin.glyph(Glyph.Checkmark) else null, look = AppRow.look,
                                       selected = leaves == device.id, action = { leaves = device.id })
                        }
                    }
                }
                is ShareStep.Connecting -> Question(step.device, step.name, false)
                is ShareStep.Done -> SwiftlyStatusPage(SwiftlyStatusMode.Empty, placement = SwiftlyStatusPlacement.Inline,
                    symbol = AppLogin.glyph(step.device.glyph), title = translated("Verbunden"),
                    text = translated("%@ hat jetzt deine Looks und Icons.", step.name), look = AppLogin.status)
                ShareStep.Idle, ShareStep.Looking, is ShareStep.Failed -> {
                    SwiftlyLoginTitle(null, line = translated("Tipp den Code ein, den dein anderes Gerät zeigt."), look = AppLogin.look)
                    CodeEntry(code, busy = step is ShareStep.Looking) { typed ->
                        code = typed
                        if (step is ShareStep.Failed) run.close()
                        if (typed.length == CODE_LENGTH) run.look(typed)
                    }
                    SwiftlyLoginText((step as? ShareStep.Failed)?.why?.shown(), SwiftlyLoginTextRole.Error, look = AppLogin.look)
                }
            }
        }
    }
}

@Composable
private fun Question(device: ShareDevice, name: String, replaces: Boolean) =
    SwiftlyStatusPage(SwiftlyStatusMode.Empty, placement = SwiftlyStatusPlacement.Inline, symbol = AppLogin.glyph(device.glyph),
                      title = translated("Dieses Gerät verbinden?"), text = question(name, replaces), look = AppLogin.status)

/** The code in the field is worth nothing any more: the field is empty for the next one, the message stays until it is typed. */
internal val ShareStep.wantsNewCode: Boolean get() = (this as? ShareStep.Failed)?.again == ShareAgain.NEW_CODE

/** Eight cells under an unseen field, like the PIN of a Plex profile (`PinEntry`). Which characters a code can have is the core's to judge. */
@Composable
private fun CodeEntry(code: String, busy: Boolean, change: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val name = translated("Code")
    LaunchedEffect(Unit) { focus.requestFocus(); keyboard?.show() }
    Box {
        SwiftlyCode(code.toList(), slots = CODE_LENGTH, split = CODE_LENGTH / 2, active = if (busy) null else code.length.coerceAtMost(CODE_LENGTH - 1),
                    dimmed = busy, look = AppLogin.look)
        BasicTextField(code, { new -> typedCode(new).let { if (it != code) change(it) } }, readOnly = busy, singleLine = true,
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Characters, autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii),
            cursorBrush = SolidColor(Color.Transparent),
            modifier = Modifier.matchParentSize().alpha(0.011f).focusRequester(focus).semantics { contentDescription = name })
    }
}

/** "Ich bin schon Unterstützer" (desktop `connect_body`): the QR code, the short code, the time left. Connected, the thanks sheet comes and the page goes. */
@Composable
internal fun ReceivePage(app: SwiftlyApplication, back: () -> Unit) {
    val run = Share.receiveRun(app)
    val step = run.step
    LaunchedEffect(Unit) { run.open() }
    LaunchedEffect(step) { if (step is ReceiveStep.Done) back() }
    DisposableEffect(Unit) { onDispose { run.close() } }
    Subpage(app, form = translated("Ich bin schon Unterstützer"), back = back, dock = {
        if (step is ReceiveStep.Failed) LoginDock.Primary(translated("Neuen Code holen")) { run.open() }
    }) {
        Column(Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.cardGap.dp), horizontalAlignment = Alignment.CenterHorizontally,
               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.cardGap.dp)) {
            CodeShown(run, translated("Scann den Code mit dem Handy, auf dem du Unterstützer bist. Oder tipp ihn dort im Profil unter „Verbundene Geräte“ ein."))
        }
    }
}

/** What the step has to show: the line over the code, the code in both ways, the time left, or what went wrong. */
@Composable
private fun CodeShown(run: ReceiveRun, line: String) = when (val step = run.step) {
    ReceiveStep.Idle, ReceiveStep.Opening, ReceiveStep.Done ->
        SwiftlyLoginText(translated("Code wird geholt"), SwiftlyLoginTextRole.Hint, look = AppLogin.look)
    is ReceiveStep.Showing -> {
        SwiftlyLoginTitle(null, line = line, look = AppLogin.look)
        QrCode(step.link, description = translated("Code"))
        SwiftlyCode(step.code.filter { it != '-' }.toList(), slots = CODE_LENGTH, split = CODE_LENGTH / 2, look = AppLogin.look)
        SwiftlyLoginText(waitLine(secondsLeft(run)), SwiftlyLoginTextRole.Hint, look = AppLogin.look)
    }
    is ReceiveStep.Failed -> SwiftlyLoginText(step.why.shown(), SwiftlyLoginTextRole.Error, look = AppLogin.look)
}

/** "Swiftly unterstützen" where nothing is sold. Connected, the sheet goes and the thanks come. */
@Composable
internal fun CodeSheetBody(app: SwiftlyApplication, close: () -> Unit, key: @Composable () -> Unit) {
    var typing by remember { mutableStateOf(false) }
    if (typing) return key()
    val run = Share.receiveRun(app)
    val step = run.step
    LaunchedEffect(Unit) { run.open() }
    LaunchedEffect(step) { if (step is ReceiveStep.Done) close() }
    DisposableEffect(Unit) { onDispose { run.close() } }
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.md.dp), horizontalAlignment = Alignment.CenterHorizontally,
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.cardGap.dp)) {
        CodeShown(run, translated(CODE_LINE))
        if (step is ReceiveStep.Failed) PrimaryButton(translated("Neuen Code holen")) { run.open() }
        app.support.keyWord?.let { word ->
            Box(Modifier.heightIn(min = SwiftlyTokens.Size.controlHeight.dp).pressText { typing = true }, contentAlignment = Alignment.Center) {
                Text(word, style = Theme.small, color = Theme.fontQuiet)
            }
        }
    }
}

/** The time left for the code, read from the core while the line is on screen. */
@Composable
internal fun secondsLeft(run: ReceiveRun): Int {
    var left by remember { mutableIntStateOf(run.left()) }
    LaunchedEffect(run) { while (true) { left = run.left(); delay(500) } }
    return left
}
