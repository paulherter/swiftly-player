package de.paulherter.swiftly.tv

import de.paulherter.swiftly.eachOnce
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.asJson
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import de.paulherter.swiftly.rustcore.PrimaryKind
import de.paulherter.swiftly.rustcore.SeerrRequestResult
import de.paulherter.swiftly.rustcore.SeerrSheetInfo
import de.paulherter.swiftly.rustcore.SeerrTitleInfo
import de.paulherter.swiftly.rustcore.SeerrTitleScreen
import de.paulherter.swiftly.rustcore.SetupEntry
import de.paulherter.swiftly.rustcore.SignInMethod
import de.paulherter.swiftly.rustcore.TitleLoad
import org.json.JSONObject
import java.util.Locale

private val TV = de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing

/**
 * Mirrors `SeerrConnectView` on tvOS: draws the core's `SeerrSetupScreen`, the same screen object and host (`SeerrSetupHost`) as
 * `SeerrSettingsPage` on the phone, so the address question, the ways in (Jellyfin, own Seerr account, Plex), the busy line and
 * every failure sentence are the core's. A page of its own rather than a row, because the fields need more room than a settings
 * row has (same reasoning as on tvOS).
 */
@Composable
fun TvSeerrPage(app: SwiftlyApplication, back: () -> Unit) {
    val host = rememberSeerrSetup(app)
    var address by remember { mutableStateOf("") }
    var user by remember { mutableStateOf(app.username().takeIf { it != "?" }.orEmpty()) }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    /** "Advanced": custom headers for a service in front of Seerr; they are stored with the access afterwards. */
    val headers = de.paulherter.swiftly.rememberHeaderRow()
    val info = host.info
    val connected = host.connected
    fun signIn() = host.signIn(address, headers.asJson(), user, email, password) { password = "" }
    BackHandler(onBack = back)
    // The first element of whatever the core shows (field, method, or "disconnect") takes focus once the page is there.
    val first = remember { FocusRequester() }
    LaunchedEffect(info != null, connected) { if (info != null) { delay(2 * TvTheme.focusDeadline); runCatching { first.requestFocus() } } }
    var taken = false
    fun firstOnce(): Modifier = if (taken) Modifier else { taken = true; Modifier.focusRequester(first) }
    // "Next" on the keyboard goes to the next FIELD, not to the method buttons that sit between the fields.
    val userFocus = remember { FocusRequester() }
    val passwordFocus = remember { FocusRequester() }
    fun toField(target: FocusRequester) { runCatching { target.requestFocus() } }

    // One left edge, 900 pt wide, in the middle of the screen (tvOS `SeerrConnectView`).
    Box(Modifier.fillMaxSize().background(Theme.reason).verticalScroll(rememberScrollState()), contentAlignment = Alignment.Center) {
        Column(Modifier.width(tvDp(900f)).padding(vertical = tvDp(TV.xl))) {
            Text("Seerr", style = TvTheme.titleLarge, color = Theme.fontText)
            Text(translated("Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen."),
                 style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = tvDp(TV.sm)))
            Column(Modifier.padding(top = tvDp(TV.xl)).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(tvDp(TV.sm))) {
                if (info == null) {
                    Text(translated(if (host.looking) "Sucht Seerr…" else "Verbinde…"), style = TvTheme.body, color = Theme.fontQuiet)
                } else if (connected) {
                    Text(app.seerrAddress().orEmpty(), style = TvTheme.body, color = Theme.fontText)
                    // The core only reports "connected" after it checked the session.
                    Text(translated("Sitzung aktiv"), style = TvTheme.small, color = Theme.fontQuiet)
                    TvButton(translated("Verbindung trennen"), modifier = firstOnce()) { host.disconnect { password = "" } }
                } else {
                    info.notSetUp?.let { Text(it, style = TvTheme.body, color = Theme.fontQuiet) }
                    when (info.entry) {
                        SetupEntry.ASK_ADDRESS -> {
                            TvField(address, { address = it }, "seerr.example.de", Modifier.fillMaxWidth().then(firstOnce()),
                                    keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri, next = { toField(userFocus) })
                            // The headers belong to the address, so they stand right under it.
                            TvAdvanced(headers, page = true)
                        }
                        SetupEntry.KNOWN_ADDRESS -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(TV.md))) {
                            Text(info.address.orEmpty(), style = TvTheme.body, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis,
                                 modifier = Modifier.weight(1f, fill = false))
                            if (info.canEditAddress) TvButton(translated("Adresse ändern"), modifier = firstOnce()) { host.editAddress() }
                        }
                        SetupEntry.NOT_SET_UP -> {}
                    }
                    val methods = if (info.entry == SetupEntry.NOT_SET_UP) emptyList() else host.methodsOf(info)
                    val chosen = methods.firstOrNull { it.method == host.method } ?: methods.firstOrNull()
                    if (methods.size > 1) Row(horizontalArrangement = Arrangement.spacedBy(tvDp(TV.sm))) {
                        methods.forEachIndexed { n, m ->
                            TvHubPill(m.title, if (n == 0) firstOnce() else Modifier, selected = m.method == chosen?.method, small = true) { host.method = m.method }
                        }
                    }
                    if (chosen != null) {
                        val toPassword: (() -> Unit)? = if (chosen.needsPassword) ({ toField(passwordFocus) }) else null
                        if (chosen.method == SignInMethod.LOCAL) TvField(email, { email = it }, chosen.userLabel ?: translated("E-Mail"),
                                                                      Modifier.fillMaxWidth().focusRequester(userFocus).then(firstOnce()),
                                                                      keyboardType = androidx.compose.ui.text.input.KeyboardType.Email, next = toPassword,
                                                                      content = FieldContent.Username)
                        else if (chosen.method == SignInMethod.JELLYFIN) TvField(user, { user = it }, chosen.userLabel ?: translated("Benutzername"),
                                                                      Modifier.fillMaxWidth().focusRequester(userFocus).then(firstOnce()), next = toPassword,
                                                                      content = FieldContent.Username)
                        if (chosen.needsPassword) TvField(password, { password = it }, translated("Passwort"),
                                                          Modifier.fillMaxWidth().focusRequester(passwordFocus).then(firstOnce()),
                                                          secret = true, content = FieldContent.Password, imeAction = ImeAction.Done, keyboardAction = { signIn() })
                    }
                    // Failed is not "waiting": the error colour.
                    info.error?.let { Text(it, style = TvTheme.small, color = Theme.error) }
                    val name = when (chosen?.method) { SignInMethod.LOCAL -> email; SignInMethod.JELLYFIN -> user; else -> null }
                    // No disabled button: it appears as soon as everything is there.
                    if (info.busy != null) Text(info.busy.orEmpty(), style = TvTheme.body, color = Theme.fontQuiet)
                    else if (chosen != null && seerrSignInReady(info.entry == SetupEntry.ASK_ADDRESS, address, name, chosen.passwordRequired, password))
                        TvButton(translated("Anmelden")) { signIn() }
                    Text(translated("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr."), style = TvTheme.small, color = Theme.fontVeryQuiet)
                }
            }
            TvButton(translated("Fertig"), modifier = Modifier.padding(top = tvDp(TV.xl)).then(if (info != null) firstOnce() else Modifier), perform = back)
        }
    }
}

/** Whether "Anmelden" shows (tvOS `ready`): the address where it is asked for, the name where there is one ([name] null: Plex), the password where Seerr wants it. */
internal fun seerrSignInReady(asksAddress: Boolean, address: String, name: String?, passwordRequired: Boolean, password: String): Boolean =
    !(asksAddress && address.isBlank()) && !(name != null && name.isBlank()) && !(passwordRequired && password.isBlank())

/**
 * Mirrors `SeerrDetailView` on tvOS: draws the core's `SeerrTitleScreen` in the layout of `TvDetail` (`TvPages.kt`). The state
 * line, the one primary button, the quota and every sentence come from the core, the same screen object the phone draws;
 * this only places them for the remote. The request goes through a panel under the button (`tvSeerrSheetShow`).
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TvSeerrDetailPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    val art = target.id.substringBefore(':')
    val tmdb = target.id.substringAfter(':').toLongOrNull()
    if (tmdb == null) { LaunchedEffect(Unit) { back() }; return }
    var screen by remember(target.id) { mutableStateOf<SeerrTitleScreen?>(null) }
    var info by remember(target.id) { mutableStateOf<SeerrTitleInfo?>(null) }
    var retry by remember { mutableIntStateOf(0) }
    /** The season the person picked for the episode list; which one shows is the core's rule (`seerrEpisodeSeasons`). */
    var picked by remember(target.id) { mutableStateOf<Long?>(null) }
    val run = rememberCoroutineScope()
    LaunchedEffect(target.id, retry) {
        val s = withContext(Dispatchers.IO) { app.seerr.ready().title(art, tmdb) }
        screen = s
        info = withContext(Dispatchers.IO) { try { s.load() } catch (e: CancellationException) { throw e } catch (_: Exception) { s.info() } }
    }
    val i = info
    val ready = i?.load == TitleLoad.CONTENT
    // Debug builds only (`testSheet`): the request panel opens by itself once the page stands.
    LaunchedEffect(i?.load) {
        if (!de.paulherter.swiftly.BuildConfig.DEBUG || !app.debugSheet || i?.load != TitleLoad.CONTENT || i.primary.kind != PrimaryKind.REQUEST) return@LaunchedEffect
        app.debugSheet = false
        kotlinx.coroutines.delay(1500)
        screen?.let { s -> tvSeerrSheetShow(app, s, null) { info = s.info() } }
    }
    val main = firstFocus(ready)
    val backdrop = tmdbImage(i?.backdrop ?: i?.poster, 1280)
    // The name and the kind stand from the first frame, out of the tile that was opened (tvOS `hit`).
    val title = i?.title?.takeIf { it.isNotEmpty() } ?: target.name
    val line = i?.secondaryLine?.takeIf { it.isNotEmpty() } ?: translated(if (art == "tv") "Serie" else "Film")
    // What is left of the limit stands under the button, read once per page.
    val asks = i?.primary?.kind == PrimaryKind.REQUEST || i?.primary?.kind == PrimaryKind.LOCKED
    val quota by produceState<String?>(null, target.id, asks, i) {
        value = if (asks) withContext(Dispatchers.IO) { try { app.seerr.hub().quotaLine(art) } catch (e: CancellationException) { throw e } catch (_: Exception) { null } } else null
    }
    BackHandler(onBack = back)
    // Season admin (`SeasonAdmin`, shared with the phone): who may decide and which request waits for a season come from the core.
    val waiting = remember(i) { i?.seasons.orEmpty().mapNotNull { row -> SeasonAdmin.waitingRequest(app, row.waitingRequest)?.let { row to it } } }
    var adminBusy by remember { mutableStateOf<Long?>(null) }
    val decide = { request: Long, approve: Boolean ->
        adminBusy = request
        run.launch {
            SeasonAdmin.decide(app, request, approve)
            screen?.let { s -> info = withContext(Dispatchers.IO) { try { s.load() } catch (e: CancellationException) { throw e } catch (_: Exception) { s.info() } } }
            adminBusy = null
        }
        Unit
    }

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        if (i != null && i.load != TitleLoad.LOADING && !ready) {
            // Seerr's own address, not the library server's: that one runs, or we would not be on this page (tvOS `DisturbState`).
            TvDisruption(app, cause = null, address = app.seerrAddress().orEmpty(), buttonModifier = Modifier.focusRequester(main), top = 0.dp) { retry++ }
        }
        if (i == null || i.load == TitleLoad.LOADING || ready) {
            TvImageReason(backdrop)
            // Without a request button the header is not focusable; then the first section keeps it in view as far as possible.
            val firstArt = if (asks) TvSectionKind.Flush else TvSectionKind.NearHeader
            TvSectionPage { a ->
                // The detail pages' own header, not a copy of it: the picture scrolls with it.
                TvDetailHeader(title, line, i?.rating?.takeIf { it > 0 }, null, i?.overview, directPlayFlag = false, hint = null,
                               mark = i?.badge?.let { b -> SeerrBadgeMark.glyph(b.kind) to b.line },
                               modifier = Modifier.tvSection(a, "kopf", TvSectionKind.Header), scrollingBackdrop = backdrop) {
                    // A status is not a button: what is waiting or loading cannot be requested again.
                    if (i != null) when (i.primary.kind) {
                        PrimaryKind.REQUEST, PrimaryKind.LOCKED -> Column(verticalArrangement = Arrangement.spacedBy(tvDp(TV.sm))) {
                            TvButton(i.primary.text, Glyph.Plus, Modifier.focusRequester(main), released = i.primary.enabled) {
                                screen?.let { s -> tvSeerrSheetShow(app, s, null) { info = s.info() } }
                            }
                            quota?.let { Text(it, style = TvTheme.small, color = if (i.primary.kind == PrimaryKind.LOCKED) Theme.warning else Theme.fontVeryQuiet) }
                        }
                        PrimaryKind.BUSY, PrimaryKind.REQUESTED -> Text(i.primary.text, style = TvTheme.body, color = Theme.fontQuiet,
                            modifier = Modifier.width(tvDp(900f)).clip(smoothRoundedShape(TvTheme.corner)).background(Theme.area)
                                .padding(horizontal = tvDp(TV.md), vertical = tvDp(TV.sm)))
                        PrimaryKind.HIDDEN -> {}
                    }
                }
                if (i == null || !ready) return@TvSectionPage
                // Seasons with a request waiting, for an account that may decide (tvOS `waitingSeasons`): the season and its state, two buttons.
                if (waiting.isNotEmpty()) Column(Modifier.tvSection(a, "staffeln", firstArt).padding(top = TvTheme.railsSpacing - TvTheme.railsPadding)) {
                    TvRailsTitle(translated("Staffeln"))
                    waiting.forEach { (row, request) ->
                        Row(Modifier.alpha(if (adminBusy == request) 0.5f else 1f).padding(start = TvTheme.edgePage, bottom = tvDp(TV.sm)), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tvDp(TV.md))) {
                            Column(Modifier.width(tvDp(420f)), verticalArrangement = Arrangement.spacedBy(tvDp(TV.xs))) {
                                Text(row.title, style = TvTheme.body, color = Theme.fontText)
                                Text(row.badge.line.ifEmpty { row.badge.word }, style = TvTheme.small, color = SeerrBadgeMark.color(row.badge.kind))
                            }
                            val free = adminBusy != request
                            TvButton(adminWords().decline, height = TvTheme.buttonHeightCompact, released = free) { decide(request, false) }
                            TvButton(adminWords().approve, height = TvTheme.buttonHeightCompact, released = free) { decide(request, true) }
                        }
                    }
                }
                // Order as on tvOS: header, waiting seasons, episodes, similar titles, then the cast.
                val episodes = seerrEpisodeSeasons(screen, i, picked)
                val episodesKind = if (waiting.isEmpty()) firstArt else TvSectionKind.Flush
                val similarKind = if (episodes == null && waiting.isEmpty()) firstArt else TvSectionKind.Flush
                val castKind = if (episodes == null && i.similar.isEmpty() && waiting.isEmpty()) firstArt else TvSectionKind.Flush
                if (episodes != null) {
                    TvSeerrEpisodesHeading(episodes, { n -> picked = n }, Modifier.padding(top = TvTheme.railsSpacing - TvTheme.railsPadding))
                    // One focus section per row, so the page scrolls row by row (it has no vertical bring-into-view).
                    episodes.current.episodeList.forEachIndexed { n, e ->
                        TvSeerrEpisodeRow(e, Modifier.tvSection(a, "folge-${episodes.current.number}-${e.number}", if (n == 0) episodesKind else TvSectionKind.NearHeader))
                    }
                }
                if (i.similar.isNotEmpty()) TvStrip(translated("Ähnliche Titel"), Modifier.tvSection(a, "aehnliche", similarKind)) {
                    items(i.similar.eachOnce(), key = { it.key }) { t ->
                        TvSeerrTile(t) { run.launch { openSeerrCard(app, t, open) } }
                    }
                }
                val castRoom = castCaptionRoom(remember(i.cast) { i.cast.take(12).map { WithAct(it.name, it.name, it.role, null) } })
                if (i.cast.isNotEmpty()) TvStrip(translated("Besetzung"), Modifier.tvSection(a, "besetzung", castKind)) {
                    items(i.cast.take(12), key = { it.name + it.role }) { p -> TvCast(WithAct(p.name, p.name, p.role, tmdbImage(p.image, 185)), captionRoom = castRoom) { open(seerrPersonTarget(p, i.title)) } }
                }
                Spacer(Modifier.height(40.dp))
            }
        }
    }
}

/** Opens the request panel under its button: the core's rows and button, drawn as remote rows. */
fun tvSeerrSheetShow(app: SwiftlyApplication, screen: SeerrTitleScreen, season: Long?, afterwards: () -> Unit) {
    val first = screen.openSheet(season)
    // No title row: tvOS `requestPanel` is the rows and the request row only.
    app.sheet.value = SheetRequest("", emptyList(), null, tvPlace = TvPanelPlace.Under, content = { close -> TvSeerrSheetContent(screen, first, close, afterwards) }) {}
}

/** What stands at the right of a season row: its episode count, else the state of a season that cannot be asked for. */
internal fun seerrSeasonRight(episodes: String?, selectable: Boolean, word: String, line: String): String? =
    episodes ?: if (selectable) null else word.ifEmpty { line }

@Composable
private fun ColumnScope.TvSeerrSheetContent(screen: SeerrTitleScreen, first: SeerrSheetInfo, close: () -> Unit, afterwards: () -> Unit) {
    var sheet by remember { mutableStateOf(first) }
    var sending by remember { mutableStateOf(false) }
    val run = rememberCoroutineScope()
    val start = remember { FocusRequester() }
    LaunchedEffect(Unit) { sheet = withContext(Dispatchers.IO) { try { screen.loadSheet() } catch (e: CancellationException) { throw e } catch (_: Exception) { screen.info().sheet } } }
    LaunchedEffect(Unit) { kotlinx.coroutines.delay(TvTheme.focusDeadline); runCatching { start.requestFocus() } }
    val firstOpen = sheet.rows.indexOfFirst { it.selectable }
    val list = rememberScrollState()
    if (sheet.rows.isNotEmpty()) {
        // Four rows high, the rest scrolls; the request row stays in view.
        Column(Modifier.heightIn(max = TvTheme.rowsHeight * 4).verticalScroll(list)) {
            sheet.rows.forEachIndexed { n, r ->
                TvRow(r.title, if (!r.selectable) Glyph.CheckmarkCircle else if (r.selected) Glyph.CheckboxFilled else Glyph.Checkbox,
                      right = seerrSeasonRight(r.episodes, r.selectable, r.badge.word, r.badge.line),
                      symbolColor = if (r.selected) Theme.accent else Theme.fontQuiet,
                      textColor = if (r.selected) Theme.accent else if (r.selectable) Theme.fontText else Theme.fontQuiet,
                      modifier = if (n == firstOpen) Modifier.focusRequester(start) else Modifier) { if (r.selectable) sheet = screen.toggle(r.number) }
            }
            // 4K, quality and folder are the administrator's choices: they stay out on the TV (tvOS `requestPanel`).
        }
        Box(Modifier.fillMaxWidth().height(0.5.dp).background(Theme.margin))
    }
    sheet.error?.let { Text(it, style = TvTheme.small, color = Theme.error, modifier = Modifier.padding(horizontal = tvDp(TV.md), vertical = tvDp(TV.xs))) }
    val ink = if (sheet.primary.enabled && !sending) Theme.font else Theme.fontVeryQuiet
    TvRow(if (sending) translated("Wird angefragt…") else sheet.primary.text, Glyph.Plus, symbolColor = ink, textColor = ink,
          modifier = if (firstOpen < 0) Modifier.focusRequester(start) else Modifier) {
        if (!sheet.primary.enabled || sending) return@TvRow
        sending = true
        run.launch {
            val result = withContext(Dispatchers.IO) { try { screen.confirm() } catch (e: CancellationException) { throw e } catch (_: Exception) { SeerrRequestResult.NotSent } }
            sending = false
            when (result) {
                is SeerrRequestResult.Requested, is SeerrRequestResult.Exists -> { close(); afterwards() }
                else -> sheet = screen.info().sheet
            }
        }
    }
}
