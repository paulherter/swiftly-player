package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.ServerCardInfo
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.InputField
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import androidx.compose.foundation.Image
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import coil3.compose.AsyncImage
import de.paulherter.swiftly.support.LookGlowLayer

/**
 * **The Jellyfin sign-in, drawn from the core's `LoginFlowState`** (twin of `LoginFlowView.swift` / `LoginPages.swift`).
 * One `when` over the core's step; title, line, note, account and error come from the core, the page only labels its
 * buttons. Built from the app's own parts: [InputField], [PrimaryButton], [AccountCharacter], [SubpageHeader].
 * `otherKind` is called when Plex or Emby is picked: they keep their own pages, as on Apple.
 */
@Composable
fun LoginFlowPage(app: SwiftlyApplication, entry: LoginFlowEntry, otherKind: (ServerKind) -> Unit,
                  back: () -> Unit, finished: () -> Unit) {
    val scope = rememberCoroutineScope()
    val run = remember { LoginFlowRun(app, entry, scope, finished) }
    androidx.compose.runtime.DisposableEffect(Unit) { onDispose { run.close() } }
    val s = run.state
    val send: (LoginFlowIntent) -> Unit = { run.send(it) }
    val firstWelcome = s.step == LoginFlowStep.WELCOME && entry == LoginFlowEntry.FirstRun
    val canGoBack = s.step != LoginFlowStep.WELCOME_IN && s.step != LoginFlowStep.DONE && s.step != LoginFlowStep.SAVE_FAILED
    fun leave() { if (s.step == LoginFlowStep.WELCOME) { if (!firstWelcome) back() } else if (canGoBack) send(LoginFlowIntent.Back) }
    BackHandler(enabled = !firstWelcome) { leave() }
    LaunchedEffect(s.step) {
        if (s.step == LoginFlowStep.FOUND) { delay(700); send(LoginFlowIntent.FoundShown) }
        if (s.step == LoginFlowStep.WELCOME_IN) { delay(1200); send(LoginFlowIntent.Shown) }
    }
    val kind = (s.wrongKind ?: s.kind ?: s.serverCard?.kind).toShell()
    val centered = (s.step == LoginFlowStep.WELCOME && s.found.isEmpty() && s.needsSignIn.isEmpty()) || s.step == LoginFlowStep.CODE ||
        s.step == LoginFlowStep.WELCOME_IN || s.step == LoginFlowStep.DONE || s.step == LoginFlowStep.SAVE_FAILED
    val showPill = s.step in setOf(LoginFlowStep.ADDRESS, LoginFlowStep.CHECKING, LoginFlowStep.FOUND, LoginFlowStep.INSECURE, LoginFlowStep.WRONG_KIND,
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE, LoginFlowStep.WHO, LoginFlowStep.PASSWORD, LoginFlowStep.CODE, LoginFlowStep.SIGN_IN_AGAIN)
    val problem = s.step == LoginFlowStep.UNREACHABLE || s.step == LoginFlowStep.CERTIFICATE
    val hello = s.step == LoginFlowStep.WELCOME_IN || s.step == LoginFlowStep.DONE
    val knownUser = s.step == LoginFlowStep.PASSWORD && !s.userEditable
    val palette = app.looks.palette.value
    val headers = rememberHeaderRow()
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        LookGlowLayer(palette.glowColor, palette.glowTint, app.looks.glowOpacity[if (firstWelcome) "bright" else "soft"] ?: palette.glowOpacity,
                      Modifier.align(Alignment.TopCenter))
        Column(Modifier.fillMaxSize()) {
            if (canGoBack && !(firstWelcome)) Row(Modifier.statusBarsPadding().padding(start = Theme.backInset)) {
                Box(Modifier.size(44.dp).tapOn { leave() }, contentAlignment = Alignment.Center) {
                    Symbol(Glyph.AngleLeft, 20.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Zurück"))
                }
            } else Spacer(Modifier.statusBarsPadding().size(44.dp))
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val minH = maxHeight
                Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
                    Column(Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().heightIn(min = minH).padding(horizontal = Theme.edgeSpacing)
                               .padding(top = 8.dp, bottom = 24.dp).imePadding(),
                           horizontalAlignment = Alignment.CenterHorizontally,
                           verticalArrangement = if (centered) Arrangement.Center else Arrangement.Top) {
                        if (firstWelcome) AppIconMark(if (s.found.isEmpty() && s.needsSignIn.isEmpty()) 72.dp else 56.dp,
                                                      Modifier.padding(top = if (s.found.isEmpty()) 0.dp else 20.dp))
                        if (hello) LoginAvatar(s.user, 128.dp)
                        if (knownUser) LoginAvatar(s.user, 112.dp, Modifier.padding(top = 24.dp))
                        else if (showPill) KindPill(kind)
                        val title = if (knownUser) s.user else s.title
                        val line = if (hello) (s.line?.takeIf { it.isNotEmpty() } ?: listOfNotNull(s.serverCard?.name, ServerKind.Jellyfin.displayName).joinToString(" \u00b7 ")) else s.line
                        Column(Modifier.fillMaxWidth().padding(top = if (knownUser) 16.dp else if (hello) 24.dp else 20.dp),
                               horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (title.isNotEmpty() && s.step != LoginFlowStep.INSECURE)
                                Text(title, style = Theme.titleLarge.copy(textAlign = TextAlign.Center), color = Theme.font)
                            if (!knownUser && !problem) line?.takeIf { it.isNotEmpty() && s.step != LoginFlowStep.INSECURE }?.let {
                                Text(it, style = Theme.body.copy(lineHeight = 21.sp, textAlign = TextAlign.Center), color = Theme.fontQuiet)
                            }
                            s.account?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Theme.small.copy(textAlign = TextAlign.Center), color = Theme.fontQuiet) }
                            s.note?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Theme.small.copy(textAlign = TextAlign.Center), color = Theme.fontQuiet) }
                        }
                        Column(Modifier.fillMaxWidth().padding(top = if (title.isEmpty()) 0.dp else if (s.step == LoginFlowStep.WELCOME) 40.dp else 32.dp),
                               verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Body(run, send, otherKind, headers)
                        }
                        if (s.step != LoginFlowStep.UNREACHABLE && s.step != LoginFlowStep.CERTIFICATE && s.step != LoginFlowStep.WRONG_KIND &&
                            s.step != LoginFlowStep.SAVE_FAILED && s.step != LoginFlowStep.PLEX_FAILED && s.step != LoginFlowStep.INSECURE)
                            s.error?.takeIf { it.isNotEmpty() }?.let {
                                Text(it, style = Theme.small.copy(textAlign = TextAlign.Center), color = Theme.error,
                                     modifier = Modifier.fillMaxWidth().padding(top = 12.dp))
                            }
                    }
                }
            }
            Column(Modifier.widthIn(max = Theme.formWidth).fillMaxWidth().align(Alignment.CenterHorizontally).padding(horizontal = Theme.edgeSpacing)
                       .padding(bottom = 12.dp).navigationBarsPadding().imePadding(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Dock(run, send, headers)
            }
        }
        if (s.step == LoginFlowStep.INSECURE) InsecureDialog(s, send)
    }
}

private fun de.paulherter.swiftly.rustcore.ServerKind?.toShell(): ServerKind = when (this) {
    de.paulherter.swiftly.rustcore.ServerKind.PLEX -> ServerKind.Plex
    de.paulherter.swiftly.rustcore.ServerKind.EMBY -> ServerKind.Emby
    else -> ServerKind.Jellyfin
}

/** The buttons pinned at the bottom of the page (the iOS `dock`). */
@Composable
private fun Dock(run: LoginFlowRun, send: (LoginFlowIntent) -> Unit, headers: androidx.compose.runtime.snapshots.SnapshotStateList<HeaderRow>) {
    val s = run.state
    when (s.step) {
        // Design `dock`: Verbinden at the bottom of the page; it reads the header rows of the Erweitert fold above.
        LoginFlowStep.ADDRESS -> PrimaryButton(translated(if (s.working) "Verbinden…" else "Verbinden")) { run.syncHeaders(headers); send(LoginFlowIntent.Connect) }
        LoginFlowStep.CHECKING -> PrimaryButton(translated("Verbinden…")) {}
        LoginFlowStep.FOUND -> PrimaryButton(translated("Weiter")) { send(LoginFlowIntent.FoundContinue) }
        LoginFlowStep.WRONG_KIND -> {
            PrimaryButton(translated("Weiter")) { send(LoginFlowIntent.SwitchKind) }
            QuietButton(translated("Adresse ändern")) { send(LoginFlowIntent.OtherAddress) }
        }
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE -> {
            PrimaryButton(translated("Noch mal versuchen")) { send(LoginFlowIntent.Retry) }
            QuietButton(translated("Adresse ändern")) { send(LoginFlowIntent.OtherAddress) }
        }
        LoginFlowStep.SAVE_FAILED -> PrimaryButton(translated("Noch mal versuchen")) { send(LoginFlowIntent.Retry) }
        LoginFlowStep.PLEX_FAILED -> PrimaryButton(translated("Noch mal versuchen")) { send(LoginFlowIntent.PlexSearchAgain) }
        LoginFlowStep.WHO -> if (s.kind.toShell() == ServerKind.Jellyfin)
            QuietButton(translated("Mit Quick Connect anmelden"), accent = true) { send(LoginFlowIntent.UseQuickConnect) }
        LoginFlowStep.PASSWORD -> PrimaryButton(translated(if (s.working) "Anmelden…" else "Anmelden")) { send(LoginFlowIntent.SignIn) }
        LoginFlowStep.SIGN_IN_AGAIN -> PrimaryButton(translated("Anmelden")) { send(LoginFlowIntent.Continue) }
        else -> Unit
    }
}

@Composable
private fun QuietButton(text: String, accent: Boolean = true, perform: () -> Unit) {
    Box(Modifier.fillMaxWidth().heightIn(min = 44.dp).tapOn(perform), contentAlignment = Alignment.Center) {
        Text(text, style = Theme.buttonText, color = if (accent) Theme.accent else Theme.fontQuiet)
    }
}

@Composable
private fun Body(run: LoginFlowRun, send: (LoginFlowIntent) -> Unit, otherKind: (ServerKind) -> Unit,
                 headers: androidx.compose.runtime.snapshots.SnapshotStateList<HeaderRow>) {
    val s = run.state
    when (s.step) {
        LoginFlowStep.WELCOME -> {
            if (s.found.isNotEmpty()) LoginLabel(translated("Im WLAN gefunden"))
            s.found.forEach { card -> ServerRow(card.name, listOfNotNull(ServerKind.Jellyfin.displayName.takeIf { card.kind.toShell() == ServerKind.Jellyfin } ?: card.kind.toShell().displayName, card.version).joinToString(" "), Glyph.Server) { send(LoginFlowIntent.PickFound(card)) } }
            if (s.needsSignIn.isNotEmpty()) LoginLabel(translated("Neu anmelden"))
            s.needsSignIn.forEach { n -> ServerRow(n.user, n.address, Glyph.Person) { send(LoginFlowIntent.PickNeedsSignIn(n.user, n.address, n.kind)) } }
            if (s.found.isNotEmpty() || s.needsSignIn.isNotEmpty()) LoginLabel(translated("Oder selbst wählen"))
            KindTiles { kind -> if (kind == ServerKind.Jellyfin) send(LoginFlowIntent.PickKind(de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN)) else otherKind(kind) }
        }
        LoginFlowStep.ADDRESS -> {
            var address by remember { mutableStateOf(s.address) }
            InputField(address, { address = it; send(LoginFlowIntent.EditAddress(it)) }, Glyph.Globe, translated("Adresse"), address = true) {
                run.syncHeaders(headers); send(LoginFlowIntent.Connect)
            }
            s.error?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Theme.small, color = Theme.error) }
            AdvancedSection(headers, intro = s.headersIntro, designRows = true)
        }
        LoginFlowStep.CHECKING, LoginFlowStep.FOUND -> ServerCardView(s.serverCard.takeIf { s.step == LoginFlowStep.FOUND }, s.insecureHost ?: s.address)
        LoginFlowStep.INSECURE -> ServerCardView(null, s.insecureHost ?: s.address)
        LoginFlowStep.WRONG_KIND -> ServerCardView(s.serverCard, s.address)
        LoginFlowStep.UNREACHABLE, LoginFlowStep.CERTIFICATE, LoginFlowStep.SAVE_FAILED, LoginFlowStep.PLEX_FAILED ->
            ProblemCard(if (s.step == LoginFlowStep.CERTIFICATE) Glyph.Warning else Glyph.WlanDisruption,
                        s.serverCard?.name ?: if (s.address.isEmpty()) s.user else s.address,
                        s.error?.takeIf { it.isNotEmpty() } ?: s.line)
        LoginFlowStep.WHO -> {
            @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
            androidx.compose.foundation.layout.FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(24.dp)) {
                s.publicUsers.forEach { u ->
                    Column(Modifier.width(100.dp).tapOn { send(LoginFlowIntent.PickUser(u.id)) }, horizontalAlignment = Alignment.CenterHorizontally,
                           verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        LoginAvatar(u.name, 88.dp, image = u.image)
                        Text(u.name, style = Theme.tile.copy(fontSize = 14.sp, textAlign = TextAlign.Center), color = Theme.font, maxLines = 2)
                    }
                }
                Column(Modifier.width(100.dp).tapOn { send(LoginFlowIntent.OtherUser) }, horizontalAlignment = Alignment.CenterHorizontally,
                       verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Box(Modifier.size(88.dp).background(Theme.raised, CircleShape), contentAlignment = Alignment.Center) {
                        Symbol(Glyph.Plus, 26.dp, color = Theme.fontQuiet)
                    }
                    Text(translated("Andere Person"), style = Theme.tile.copy(fontSize = 14.sp, textAlign = TextAlign.Center), color = Theme.fontQuiet)
                }
            }
        }
        LoginFlowStep.PASSWORD -> {
            var user by remember { mutableStateOf(s.user) }
            var password by remember { mutableStateOf("") }
            if (s.userEditable) InputField(user, { user = it; send(LoginFlowIntent.EditUser(it)) }, Glyph.Person, translated("Benutzername"), content = FieldContent.Username)
            InputField(password, { password = it; send(LoginFlowIntent.EditPassword(it)) }, Glyph.Padlock, translated("Passwort"), secret = true, content = FieldContent.Password) {
                send(LoginFlowIntent.SignIn)
            }
            QuietButton(translated("Mit Quick Connect anmelden")) { send(LoginFlowIntent.UseQuickConnect) }
        }
        LoginFlowStep.CODE -> {
            val c = s.code
            val clip = LocalClipboardManager.current
            if (c != null && !c.gaveUp) {
                val digits = c.code.orEmpty()
                Row(Modifier.fillMaxWidth().tapOn { clip.setText(AnnotatedString(digits)) }, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
                    digits.forEachIndexed { i, ch ->
                        if (i == 3) Spacer(Modifier.width(6.dp))
                        Box(Modifier.size(44.dp, 56.dp).clip(smoothRoundedShape(Theme.cornerField)).background(Theme.area), contentAlignment = Alignment.Center) {
                            Text(ch.toString(), style = Theme.titleLarge, color = Theme.font)
                        }
                    }
                }
                Text(c.remaining, style = Theme.small.copy(fontFeatureSettings = "tnum"), color = Theme.fontQuiet,
                     textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 8.dp))
            } else if (c != null) {
                PrimaryButton(translated("Neuen Code holen")) { send(LoginFlowIntent.UseQuickConnect) }
            }
        }
        LoginFlowStep.SIGN_IN_AGAIN -> ProblemCard(Glyph.Person, s.user, s.address)
        else -> Unit  // Plex pages and Hello: not reached on this page (Plex has its own)
    }
}

@Composable
private fun LoginLabel(text: String) {
    Text(text.uppercase(), style = Theme.small.copy(fontWeight = FontWeight.SemiBold), color = Theme.fontQuiet, modifier = Modifier.fillMaxWidth().padding(top = 14.dp))
}

/** The round person: the profile colour and the first letter, the picture on top when there is one. */
@Composable
private fun LoginAvatar(name: String, size: Dp, modifier: Modifier = Modifier, image: String? = null) {
    Box(modifier.size(size).clip(CircleShape).background(Theme.profileBrush(name)), contentAlignment = Alignment.Center) {
        Text(name.trim().take(1).uppercase(), style = TextStyle(fontSize = (size.value * 0.42f).sp, fontWeight = FontWeight.SemiBold), color = Theme.font)
        if (image != null) AsyncImage(model = image, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize().clip(CircleShape))
    }
}

/** The small capsule with the brand's own wordmark that tells which server the page is about. */
@Composable
internal fun KindPill(kind: ServerKind, name: String? = null) {
    Row(Modifier.height(36.dp).clip(CircleShape).background(Theme.groupsArea).padding(horizontal = 14.dp)
            .semantics { contentDescription = kind.displayName }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        when (kind) {
            ServerKind.Jellyfin -> Image(painterResource(R.drawable.brand_jellyfin), null, Modifier.height(26.dp))
            ServerKind.Plex -> { Image(painterResource(R.drawable.brand_plex), null, Modifier.height(20.dp))
                if (name != null) Text(name, style = Theme.buttonText.copy(fontSize = 14.sp), color = Theme.fontQuiet, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis) }
            ServerKind.Emby -> { Image(painterResource(R.drawable.brand_emby), null, Modifier.height(18.dp)); Text("Emby", style = Theme.buttonText.copy(fontSize = 14.sp), color = Theme.font) }
        }
    }
}

@Composable
private fun Plate(glyph: Glyph, size: Dp = 56.dp) {
    Box(Modifier.size(size).clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.raised), contentAlignment = Alignment.Center) {
        Symbol(glyph, size * 0.42f, color = Theme.fontQuiet, filled = false)
    }
}

@Composable
private fun Chip(glyph: Glyph, text: String, warn: Boolean = false) {
    Row(Modifier.height(26.dp).clip(CircleShape).background(Theme.area).padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        val c = if (warn) Theme.warning else Theme.fontQuiet
        Symbol(glyph, 13.dp, color = c)
        Text(text, style = Theme.small.copy(fontWeight = FontWeight.Medium), color = c)
    }
}

/** The server card: placeholders while the server is checked, name, version and chips when the answer is there. */
@Composable
private fun ServerCardView(info: ServerCardInfo?, typed: String) {
    Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea).padding(16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Plate(Glyph.Server)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                if (info != null) {
                    Text(info.name, style = Theme.categoryLarge, color = Theme.font)
                    Text(listOfNotNull(info.kind.toShell().displayName, info.version).joinToString(" "), style = Theme.small.copy(fontSize = 13.sp), color = Theme.fontQuiet)
                } else {
                    Box(Modifier.size(140.dp, 16.dp).clip(smoothRoundedShape(4.dp)).background(Theme.raised).breathing(true))
                    Text(typed, style = Theme.small.copy(fontSize = 13.sp), color = Theme.fontQuiet, maxLines = 1)
                }
            }
        }
        if (info != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (info.https) Chip(Glyph.Padlock, translated("Verschlüsselt"))
            if (info.insecureBadge) Chip(Glyph.Warning, translated("Nicht verschlüsselt"), warn = true)
            Chip(if (info.reachedLocal) Glyph.Wlan else Glyph.Globe, translated(if (info.reachedLocal) "im WLAN" else "über das Internet"))
        }
    }
}

/** A card with a cause: icon, what it is about, and the core's sentence. */
@Composable
private fun ProblemCard(glyph: Glyph, head: String, text: String?) {
    Column(Modifier.fillMaxWidth().clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea).padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Plate(glyph)
            Text(head, style = Theme.categoryLarge, color = Theme.font)
        }
        if (!text.isNullOrEmpty()) Text(text, style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet)
    }
}

@Composable
private fun ServerRow(title: String, under: String, glyph: Glyph, perform: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 72.dp).clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea).pressRow(perform).padding(14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Plate(glyph, 48.dp)
        Column(Modifier.weight(1f)) {
            Text(title, style = Theme.categoryLarge, color = Theme.font, maxLines = 1)
            if (under.isNotEmpty()) Text(under, style = Theme.small.copy(fontSize = 13.sp), color = Theme.fontQuiet, maxLines = 1)
        }
        Symbol(Glyph.AngleRight, 13.dp, color = Theme.fontQuiet, strength = Strength.Semibold)
    }
}

/** The http question: dimmed page, one dialog, two equal buttons (`InsecureDialog` on iOS). */
@Composable
private fun InsecureDialog(s: de.paulherter.swiftly.rustcore.LoginFlowState, send: (LoginFlowIntent) -> Unit) {
    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.5f)).tapOn {}, contentAlignment = Alignment.Center) {
        Column(Modifier.padding(horizontal = 24.dp).widthIn(max = 320.dp).clip(smoothRoundedShape(26.dp)).background(Theme.groupsArea).padding(22.dp),
               horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(s.title, style = Theme.categoryLarge.copy(textAlign = TextAlign.Center), color = Theme.font)
            s.error?.takeIf { it.isNotEmpty() }?.let { Text(it, style = Theme.body.copy(textAlign = TextAlign.Center), color = Theme.fontQuiet) }
            Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(Modifier.weight(1f)) { de.paulherter.swiftly.shared.SecondaryButton(translated("Abbrechen")) { send(LoginFlowIntent.Answer(false)) } }
                Box(Modifier.weight(1f)) { PrimaryButton(translated("Verbinden")) { send(LoginFlowIntent.Answer(true)) } }
            }
        }
    }
}

/** Which server (LG-01): Jellyfin wide, Plex and Emby (Beta) below, with the brands' own marks. */
@Composable
private fun KindTiles(pick: (ServerKind) -> Unit) {
    @Composable fun Tile(kind: ServerKind, h: Dp, modifier: Modifier, mark: @Composable () -> Unit) {
        Box(modifier.height(h).clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.groupsArea).pressRow { pick(kind) }
                .semantics { contentDescription = kind.displayName }, contentAlignment = Alignment.Center) {
            mark()
            if (kind != ServerKind.Jellyfin) Text("Beta", style = Theme.small.copy(fontSize = 11.sp, fontWeight = FontWeight.SemiBold), color = Theme.fontQuiet,
                modifier = Modifier.align(Alignment.TopEnd).padding(10.dp).height(22.dp).clip(CircleShape).background(Theme.raised).padding(horizontal = 8.dp).wrapContentHeight())
        }
    }
    Tile(ServerKind.Jellyfin, 120.dp, Modifier.fillMaxWidth()) { Image(painterResource(R.drawable.brand_jellyfin), null, Modifier.height(46.dp)) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Tile(ServerKind.Plex, 112.dp, Modifier.weight(1f)) { Image(painterResource(R.drawable.brand_plex), null, Modifier.height(35.dp)) }
        Tile(ServerKind.Emby, 112.dp, Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Image(painterResource(R.drawable.brand_emby), null, Modifier.height(38.dp)); Text("Emby", style = Theme.categoryLarge.copy(fontSize = 22.sp), color = Theme.font)
            }
        }
    }
}
