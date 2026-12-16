package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.animateFloat
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import de.paulherter.swiftly.LoadField
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.PlexProfile
import de.paulherter.swiftly.PlexServer
import de.paulherter.swiftly.PlexSignInModel
import de.paulherter.swiftly.PlexStep
import de.paulherter.swiftly.ServerKind
import de.paulherter.swiftly.ServerKindMark
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

/** Where the code is typed (the page the QR code opens on tvOS). */
private const val linkAddress = "plex.tv/link"

/**
 * Mirrors `TVPlexSignInView`: **sign in with Plex on the TV, a code instead of a browser.** The
 * phone opens Plex's page in a window; the TV has no browser, so the page holds the code in large
 * fields and says where to type it (plex.tv/link), with the time left. The app polls plex.tv until the
 * code is confirmed, then goes on as the phone does: who is watching (Plex Home, with a PIN on the
 * remote's keyboard where protected), then which server.
 *
 * Draws `PlexSignInModel` (`SignInModels.kt`) and nothing else. The Back key is one step back
 * (`model.goBack()`).
 *
 * While it waits, the QR code of the same page stands left of the code (ZXing's encoder, error correction M like tvOS).
 */
@Composable
fun TvPlexSignInPage(app: SwiftlyApplication, finished: () -> Unit, back: () -> Unit) {
    val scope = rememberCoroutineScope()
    val model = remember { PlexSignInModel(app, scope, tv = true, finished = finished, leave = back) }
    val step = model.step
    val waiting = step is PlexStep.Waiting
    LaunchedEffect(waiting) { if (waiting) model.poll() }
    DisposableEffect(Unit) { onDispose { model.dispose() } }
    BackHandler { model.goBack() }

    // Design: no intro page, the code is fetched at once; glow and kind pill like the Jellyfin pages.
    LaunchedEffect(step) { if (step == PlexStep.Start) model.start() }
    val palette = app.looks.palette.value
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        TvLoginGlow(palette.glowColor, ServerKind.Plex.tint, if (waiting || step == PlexStep.Start || step == PlexStep.Opening) 0.32f else 0.20f, Modifier.align(Alignment.TopCenter))
        Column(Modifier.fillMaxSize().padding(horizontal = 40.dp, vertical = 30.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            // One step is one picture: the countdown inside "waiting" changes without fading.
            AnimatedContent(step, contentKey = { it::class },
                transitionSpec = { fadeIn(tween(TvSpec.revealMs)) togetherWith fadeOut(tween(TvSpec.revealMs)) },
                label = "plex") { s ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    when (s) {
                        PlexStep.Start, PlexStep.Opening -> Waiting(model, null)
                        is PlexStep.Waiting -> Waiting(model, s)
                        PlexStep.LoadingServers -> Placeholder(model)
                        is PlexStep.Profiles -> Profiles(model, s.list)
                        is PlexStep.Pin -> PinEntry(model, s.profile)
                        is PlexStep.Servers -> if (s.list.isEmpty()) NoServer(model) else ServerList(model, s.list)
                        PlexStep.PlexUnreachable -> Notice(Glyph.WlanDisruption, translated("Plex ist nicht erreichbar"),
                            translated("Die Anmeldung läuft über plex.tv, und die Seite antwortet gerade nicht. Prüf deine Verbindung und versuch es noch mal."),
                            translated("Noch mal versuchen") to { model.start() }, null)
                        PlexStep.Expired -> Notice(Glyph.History, translated("Code abgelaufen"),
                            translated("Der Code gilt nur ein paar Minuten. Hol dir einen neuen, dann gehts weiter."),
                            translated("Neuen Code holen") to { model.start() }, null)
                        is PlexStep.Failed -> Notice(Glyph.Warning, translated("Anmeldung hat nicht geklappt"), s.message,
                            translated("Noch mal versuchen") to { model.start() }, null)
                    }
                }
            }
        }
    }
}

@Composable
private fun Waiting(model: PlexSignInModel, step: PlexStep.Waiting?) {
    val focus = firstFocus()
    val accent = Theme.accent
    val line = translated("Scanne den QR-Code mit dem Handy. Oder gib den Code am Laptop auf %@ ein.", linkAddress)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(60.dp)) {
        if (step != null) QrCode(step.url) else LoadField(Modifier.size(216.dp), TvTheme.corner)
        Column(Modifier.width(380.dp)) {
            TvKindPill(ServerKind.Plex)
            Text(translated("Bei Plex anmelden"), style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp), color = Theme.font,
                 modifier = Modifier.padding(top = 14.dp))
            Text(androidx.compose.ui.text.buildAnnotatedString {
                val i = line.indexOf(linkAddress); append(line)
                if (i >= 0) addStyle(androidx.compose.ui.text.SpanStyle(color = accent, fontWeight = FontWeight.SemiBold), i, i + linkAddress.length)
            }, style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = 8.dp))
            Box(Modifier.padding(top = 20.dp)) { CodeFields(step?.code ?: "    ") }
            val left = step?.secondsLeft
            Row(Modifier.padding(top = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                // The accent dot before the wait line (design `.wait .dot.breathe`); it breathes while we wait, never on the "getting code" line.
                if (step != null) {
                    val breath by androidx.compose.animation.core.rememberInfiniteTransition(label = "wait").animateFloat(1f, 0.45f,
                        androidx.compose.animation.core.infiniteRepeatable(androidx.compose.animation.core.tween(900, easing = androidx.compose.animation.core.FastOutSlowInEasing), androidx.compose.animation.core.RepeatMode.Reverse), label = "dot")
                    Box(Modifier.size(7.dp).then(Modifier.graphicsLayer { alpha = breath }).background(accent, androidx.compose.foundation.shape.CircleShape))
                }
                Text(if (step == null) translated("Code wird geholt")
                     else if (left != null) translated("Warte auf Plex · noch %lld:%@", left / 60, "%02d".format(left % 60)) else translated("Warte auf Plex"),
                     style = TvTheme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet)
            }
            Text(translated("Dein Passwort sieht Swiftly nie."), style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(top = 8.dp))
            TvButton(translated("Neuen Code holen"), modifier = Modifier.padding(top = 20.dp).focusRequester(focus)) { model.start() }
        }
    }
}

/** Mirrors the QR image of `TVPlexSignInView.waiting`: dark modules on a white card with the code's own quiet border, drawn without smoothing. */
@Composable
internal fun QrCode(address: String, size: androidx.compose.ui.unit.Dp = 176.dp, description: String = translated("QR-Code")) {
    val matrix = remember(address) {
        runCatching {
            QRCodeWriter().encode(address, BarcodeFormat.QR_CODE, 0, 0,
                mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M, EncodeHintType.MARGIN to 0))
        }.getOrNull()
    } ?: return
    // The description is generic on purpose: a log link holds a secret, so the address is never read out.
    Box(Modifier.size(size + 40.dp).clip(smoothRoundedShape(TvTheme.corner)).background(Color.White)
            .semantics { contentDescription = description; role = androidx.compose.ui.semantics.Role.Image },
        contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(size)) {
            val cell = this.size.width / matrix.width
            for (y in 0 until matrix.height) for (x in 0 until matrix.width) {
                if (matrix[x, y]) drawRect(Color.Black, Offset(x * cell, y * cell), Size(cell + 0.5f, cell + 0.5f))
            }
        }
    }
}

/** Mirrors `CodeFields`: one field per character, set apart so you do not miscount while copying it to the phone. */
@Composable
private fun CodeFields(code: String) {
    val size = with(LocalDensity.current) { TvSpec.plexCodeFont.toSp() }
    Row(Modifier.clearAndSetSemantics { contentDescription = translated("Code") + " " + code.toList().joinToString(" ") },
        horizontalArrangement = Arrangement.spacedBy(TvSpec.plexCodeSpacing)) {
        code.forEach { c ->
            Box(Modifier.size(TvSpec.plexCodeWidth, TvSpec.plexCodeHeight).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.raised),
                contentAlignment = Alignment.Center) {
                Text(c.toString(), style = TvTheme.titleLarge.copy(fontSize = size, fontWeight = FontWeight.Bold, fontFeatureSettings = "tnum"),
                     color = Theme.font)
            }
        }
    }
}

/** The page title block of the steps after the code: the pill with the account, then the large title (design `pill` + `.t-large`). */
@Composable
private fun StepHead(model: PlexSignInModel, title: String) {
    TvKindPill(ServerKind.Plex, model.title.takeIf { it.isNotEmpty() && it != "Plex (Beta)" })
    Text(title, style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp), color = Theme.font, textAlign = TextAlign.Center,
         modifier = Modifier.padding(top = 14.dp))
}

/** Placeholders in the shape of what comes next: the servers (the profiles arrive inside the poll's answer). */
@Composable
private fun Placeholder(model: PlexSignInModel) {
    StepHead(model, translated("Welcher Server?"))
    Column(Modifier.padding(top = 22.dp).width(TvSpec.formWidth), verticalArrangement = Arrangement.spacedBy(TvSpec.plexServerSpacing)) {
        repeat(2) { LoadField(Modifier.fillMaxWidth().height(72.dp), TvTheme.corner) }
    }
}

@Composable
private fun Profiles(model: PlexSignInModel, profiles: List<PlexProfile>) {
    val focus = firstFocus()
    LaunchedEffect(profiles) { model.lastProfiles = profiles }
    StepHead(model, translated("Wer schaut?"))
    Row(Modifier.padding(top = 28.dp).horizontalScroll(rememberScrollState()).padding(TvSpec.pickerRingGap + TvSpec.pickerRingWidth),
        horizontalArrangement = Arrangement.spacedBy(28.dp), verticalAlignment = Alignment.Top) {
        profiles.forEachIndexed { index, profile ->
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                TvPickCircle(profile.name, profile.image, 60.dp,
                             modifier = if (index == 0) Modifier.focusRequester(focus) else Modifier,
                             description = if (profile.protected) profile.name + ", " + translated("Mit PIN") else profile.name,
                             overlay = { if (profile.protected) LockMark() }) { model.pickProfile(profile) }
                Text(profile.name, style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.width(100.dp))
            }
        }
    }
}

/** On the portrait's upper right edge, as a mark on a picture: a small field, not a circle (round is only what is a picture). */
@Composable
private fun LockMark() {
    Box(Modifier.size(TvSpec.plexLockBadge).background(Theme.raised, smoothRoundedShape(TvTheme.cornerSmall)), contentAlignment = Alignment.Center) {
        Symbol(Glyph.Padlock, TvSpec.plexLockIcon, color = Theme.fontQuiet, strength = Strength.Semibold)
    }
}

@Composable
private fun PinEntry(model: PlexSignInModel, profile: PlexProfile) {
    var pin by remember { mutableStateOf("") }
    var focused by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { kotlinx.coroutines.delay(2 * TvTheme.focusDeadline); runCatching { focus.requestFocus() }; keyboard?.show() }
    // A wrong PIN is wiped so the next try starts empty.
    LaunchedEffect(model.pinWrong) { if (model.pinWrong) pin = "" }
    // The shake (tvOS: 450 ms), then the core empties its boxes; the red line stays until then.
    val shakeX = remember { androidx.compose.animation.core.Animatable(0f) }
    // Reduce Motion: no shake, the red line alone says it (tvOS the same).
    val stillPin = de.paulherter.swiftly.shared.motionReduced()
    LaunchedEffect(model.pinShake) {
        if (model.pinShake == 0) return@LaunchedEffect
        if (!stillPin) for (target in floatArrayOf(-10f, 10f, -8f, 8f, -4f, 0f)) shakeX.animateTo(target, androidx.compose.animation.core.tween(70, easing = androidx.compose.animation.core.FastOutSlowInEasing))
        model.pinSettled(profile)
    }
    // The field is disabled while the PIN is checked, which takes its focus (and the keyboard) with it;
    // after a wrong PIN nothing gave it back, so the next try needed a click first.
    LaunchedEffect(model.pinWrong, model.pinChecking) {
        if (model.pinWrong && !model.pinChecking) {
            kotlinx.coroutines.delay(TvTheme.focusDeadline)
            runCatching { focus.requestFocus() }
            keyboard?.show()
        }
    }
    Box { AccountCircle(profile.name, profile.image, 80.dp); Box(Modifier.align(Alignment.TopEnd)) { LockMark() } }
    Text(profile.name, style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp), color = Theme.font, maxLines = 1,
         overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 12.dp))
    Text(translated("PIN eingeben"), style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = 4.dp))
    // Four boxes; the field behind them takes the digits from the remote's keyboard. Shown as dots:
    // someone on the sofa next to you need not read the PIN. The active box gets an edge while the field has focus.
    Box(Modifier.padding(top = 22.dp).graphicsLayer { translationX = shakeX.value * density }) {
        // Design (tv-login plexPin): dark boxes always; the box that takes the next digit carries an inset edge
        // (bright while the field has focus, quiet otherwise); no edge during the check or after a wrong PIN.
        val active = if (model.pinWrong || model.pinChecking) -1 else minOf(pin.length, 3)
        val edge = if (focused) Theme.font else Theme.fontQuiet // focus rule 1: no colour fade
        Row(horizontalArrangement = Arrangement.spacedBy(TvSpec.plexPinSpacing)) {
            repeat(4) { index ->
                val shape = smoothRoundedShape(TvTheme.corner)
                Box(Modifier.size(TvSpec.plexPinWidth, TvSpec.plexPinHeight).clip(shape).background(Theme.raised)
                        .then(if (index == active) Modifier.border(2.dp, edge, shape) else Modifier),
                    contentAlignment = Alignment.Center) {
                    Text(if (index < pin.length) "•" else "", style = TvTheme.titleLarge, color = Theme.font)
                }
            }
        }
        BasicTextField(pin, { new ->
            val digits = new.filter { it.isDigit() }.take(4)
            pin = digits
            model.pinTyped(profile, digits)
        }, enabled = !model.pinChecking, singleLine = true,
            textStyle = TvTheme.body.copy(color = Color.Transparent), cursorBrush = SolidColor(Color.Transparent),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { keyboard?.hide() }),
            modifier = Modifier.matchParentSize().alpha(TvSpec.hiddenFieldOpacity).focusRequester(focus)
                .onFocusChanged { focused = it.isFocused }.remoteBarField())
    }
    Box(Modifier.padding(top = 12.dp).height(20.dp), contentAlignment = Alignment.Center) {
        // The line comes ready from the core (wrong PIN, "Wird geprüft…" or the remote hint).
        Text(model.pinHint, style = TvTheme.small,
             color = if (model.pinWrong) Theme.error else if (model.pinChecking) Theme.fontQuiet else Theme.fontVeryQuiet)
    }
}

@Composable
private fun ServerList(model: PlexSignInModel, servers: List<PlexServer>) {
    val focus = firstFocus()
    StepHead(model, translated("Welcher Server?"))
    Column(Modifier.padding(top = 22.dp).width(TvSpec.formWidth).heightIn(max = TvSpec.plexServerListHeight).verticalScroll(rememberScrollState()),
           verticalArrangement = Arrangement.spacedBy(TvSpec.plexServerSpacing)) {
        servers.forEachIndexed { index, server ->
            ServerRow(model, server, if (index == 0) Modifier.focusRequester(focus) else Modifier)
        }
    }
    TvButton(translated("Anderes Plex-Konto"), modifier = Modifier.padding(top = 16.dp),
             released = model.connecting == null) { model.otherAccount() }
}

@Composable
private fun ServerRow(model: PlexSignInModel, server: PlexServer, modifier: Modifier) {
    val busy = model.connecting == server.id
    val failed = server.id in model.unreachable
    val other = model.connecting != null && !busy
    FocusArea(modifier.fillMaxWidth().alpha(if (other) TvSpec.pickerDimWaitingOpacity else 1f), magnifier = 1f,
              perform = { if (!other) model.pickServer(server) }) { focus ->
        Row(Modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.corner))
                .background(tvFocusSurface(focus)).padding(horizontal = TvSpec.pickerCardInsetHorizontal),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvSpec.plexServerGap)) {
            Box(Modifier.width(TvSpec.plexServerIconBox), contentAlignment = Alignment.Center) {
                Symbol(Glyph.Drive, TvSpec.valueIcon, color = Theme.fontQuiet)
            }
            Column(Modifier.weight(1f)) {
                Text(server.name, style = if (focus) TvTheme.button else TvTheme.body.copy(fontWeight = FontWeight.Medium),
                     color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (busy) Text(translated("Verbinden…"), style = TvTheme.small, color = Theme.font, maxLines = 1)
                else if (failed) Text(translated("Antwortet gerade nicht. Tipp für einen neuen Versuch."), style = TvTheme.small, color = Theme.error, maxLines = 1)
                else {
                    val owner = server.sharedBy?.let { translated("Von %@ freigegeben", it) } ?: translated("Dein Server")
                    val place = if (!server.online) translated("laut Plex offline")
                                else if (server.local) translated("im WLAN") else translated("über das Internet")
                    Text("$owner · $place", style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            // Running now: a spinner where the arrow stands, so the press visibly did something.
            if (busy) de.paulherter.swiftly.Spinner(TvSpec.valueIcon)
            else Symbol(Glyph.AngleRight, TvSpec.valueIcon, color = Theme.fontVeryQuiet, strength = Strength.Semibold)
        }
    }
}

@Composable
private fun NoServer(model: PlexSignInModel) {
    Notice(Glyph.Server, translated("Kein Server gefunden"),
           translated("Auf diesem Plex-Konto ist noch kein Server. Richte Plex Media Server ein oder lass dir einen freigeben."),
           translated("Noch mal suchen") to { model.loadServers() }, translated("Anderes Plex-Konto") to { model.otherAccount() })
}

/** The empty state of the other pages: pill, icon, title, sentence, one or two ways on (design `empty`). */
@Composable
private fun Notice(symbol: Glyph, title: String, text: String, primary: Pair<String, () -> Unit>, secondary: Pair<String, () -> Unit>?) {
    val focus = firstFocus()
    TvKindPill(ServerKind.Plex)
    Column(Modifier.padding(top = 28.dp).width(TvSpec.messageWidth), horizontalAlignment = Alignment.CenterHorizontally) {
        Symbol(symbol, TvSpec.plexNoticeIcon, color = Theme.fontVeryQuiet)
        Text(title, style = TvTheme.titleLarge.copy(fontSize = 24.sp, letterSpacing = (-0.53).sp, lineHeight = 27.sp), color = Theme.font, textAlign = TextAlign.Center,
             modifier = Modifier.padding(top = 14.dp))
        Text(text, style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center, modifier = Modifier.padding(top = 8.dp))
        Row(Modifier.padding(top = 22.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            TvButton(primary.first, modifier = Modifier.focusRequester(focus), perform = primary.second)
            secondary?.let { TvButton(it.first, perform = it.second) }
        }
    }
}
