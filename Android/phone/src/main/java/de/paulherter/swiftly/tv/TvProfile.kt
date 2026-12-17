package de.paulherter.swiftly.tv

import de.paulherter.swiftly.KernRules

import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.support.SupporterAvatarHeart
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.layout.layout
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Mirrors `SectionSelection` (tvOS): the name only, no icon. The headings on the right
 *  ("PLAYBACK" etc.) are the same wording, not a second label. */
private enum class Compartment(val title: String, val glyph: Glyph) {
    Home("Startseite", Glyph.House), Playback("Wiedergabe", Glyph.Play), Tiles("Aussehen", Glyph.Grid),
    ServerSync("Server und Abgleich", Glyph.Server), Account("Konto", Glyph.Person), Swiftly("Hilfe", Glyph.LifeBuoy),
}

/** Mirrors `SettingsLook` (tvOS 1.1, the settings page as the approved design draws it), tvOS pt / 2. */
internal object SettingsLook {
    /** Gap between symbol column, title and value in a row (28 pt). */
    val rowGap = 14.dp  // tv-spec: unrelated
    /** Gap between a value and its arrow (12 pt). */
    val valueGap = 6.dp
    /** Inside a group, left and right; the focus surface reaches over it by the same amount (26 pt). */
    val groupInset = 13.dp  // tv-spec: unrelated
    /** Between a group title and its box (20 pt). */
    val groupTitleGap = 10.dp
    val hairlineMargin = 14.dp  // tv-spec: unrelated
    val leftHeadingBottom = 8.dp
    val sectionGap = 2.dp
    val accountStripTop = 11.dp
    val accountStripSpacing = 8.dp
    val toggleKnob = 21.dp
    val toggleInset = 2.dp
    /** Row text: 30 pt / 500. */
    val rowText = TvTheme.body.copy(fontSize = 15.sp, fontWeight = FontWeight.Medium)
}

/** The rows are drawn in the settings design (white focus surface over the group, hairline in the row). Only `TvProfile`
 *  switches it on; the same rows on other pages (subtitle look) keep the old look, as `settingsLook` on tvOS. */
internal val LocalSettingsLook = compositionLocalOf { false }

/** Set when the subtitle appearance page is opened from here: Back lands on that row again, not on the section list. */
private var lookPageOpened = false

/** A group title of the settings: 44 pt bold, no inset (`SettingsHeading`). */
@Composable
private fun SettingsHeading(text: String, modifier: Modifier = Modifier) {
    Text(text, style = TvTheme.rail, color = Theme.font, modifier = modifier)
}

/** One box with its title above on the bare background (`TVGroup`): title on the background, group `groupsArea`, r24,
 *  26 pt inside on both sides and none above or below (the rows are 84 pt high). */
@Composable
private fun TvGroup(title: String?, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(SettingsLook.groupTitleGap)) {
        if (title != null) SettingsHeading(title)
        Column(Modifier.clip(smoothRoundedShape(TvTheme.cornerArea)).background(TvTheme.groupsArea)
                   .padding(horizontal = SettingsLook.groupInset), content = content)
    }
}

/** The symbol column of a settings row: symbol 20 in a 26 column, white like the title (it names the row). */
@Composable
private fun RowSymbol(glyph: Glyph?, focus: Boolean) {
    if (glyph == null) return
    Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
        Symbol(glyph, TvSpec.rowSymbol, color = if (focus) Theme.reason else Theme.font, strength = Strength.Medium)
    }
}

/**
 * Mirrors `ProfileView` on tvOS: **two columns like Apple's own settings**: the sections on the left,
 * their rows on the right, dimmed until one moves over. Look first, then jump; and since there is
 * width, every jump that goes away is a saving. Reordering uses arrows, as a remote has nothing to
 * grab. No offline group, no landscape, no Quick Connect authorization: none of that makes sense
 * on a TV.
 *
 * Layout: the account card top left (image, name, server, divider, account strip with the plus as
 * a field), below it the sections as text only, the selected one in an accent surface and accent
 * text, like `SectionStyle`. On the right a grouped card with hairlines instead of a flat list, rows
 * without icons, drawn switches instead of text, and an arrow on each selection row.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvProfile(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val e = app.settings
    // tvOS opens on the account ("Konto"), the first entry of the list.
    var compartment by rememberSaveable { mutableStateOf(Compartment.Account) }
    // Bumped after a switch in "Funktionen": the core's profile page is read again.
    var profileTick by remember { mutableIntStateOf(0) }
    var requestsArea by remember { mutableStateOf(app.store.rememberValue("anfragenAn") != "0") }
    // Focus is somewhere in the right column, read from the focus system so every way in (Right, OK) and out (Left, Back)
    // agrees (tvOS: `@FocusState inside`). The side without focus rests dimmed.
    var inside by remember { mutableStateOf(false) }
    val leftAlpha by animateFloatAsState(if (inside) TvSpec.settingsColumnRestingOpacity else 1f,
                                         tvTween(TvSpec.valueDimMs, TvSpec.easeInOutCurve), label = "leftAlpha")
    val rightAlpha by animateFloatAsState(if (inside) 1f else TvSpec.settingsColumnRestingOpacity,
                                          tvTween(TvSpec.valueDimMs, TvSpec.easeInOutCurve), label = "rightAlpha")
    val left = firstFocus()
    val right = remember { FocusRequester() }
    val lookRow = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        if (!lookPageOpened) return@LaunchedEffect
        lookPageOpened = false
        // After the page and the first focus have settled (`firstFocus` waits twice the deadline).
        kotlinx.coroutines.delay(3 * TvTheme.focusDeadline)
        runCatching { lookRow.requestFocus() }
    }
    // The value row that is open (its title is the key), at most one; closed when the section changes (tvOS: `opened`).
    var opened by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(compartment) { opened = null }
    val rightScroll = rememberScrollState()
    var viewportTop by remember { mutableFloatStateOf(0f) }
    val rowTops = remember { mutableMapOf<String, Float>() }
    val edgeTopPx = with(androidx.compose.ui.platform.LocalDensity.current) { TvTheme.edgeTop.toPx() }
    // **The expanded row scrolls to the top with the same curve and time as the expansion** (tvOS: `reader.scrollTo(new,
    // anchor: .top)` inside the same `withAnimation`). The target is read again each frame, because the list grows while it
    // moves and its end moves with it.
    val calmScroll = de.paulherter.swiftly.shared.motionReduced()
    LaunchedEffect(opened) {
        val key = opened ?: return@LaunchedEffect
        val rowTop = rowTops[key] ?: return@LaunchedEffect
        val start = rightScroll.value.toFloat()
        val contentY = rowTop - viewportTop + start - edgeTopPx
        androidx.compose.animation.core.Animatable(0f).animateTo(1f,
            if (calmScroll) tween(TvSpec.reducedMs) else tween(TvSpec.valueExpandMs, easing = TvSpec.easeInOutCurve)) {
            val goal = start + (contentY.coerceIn(0f, rightScroll.maxValue.toFloat()) - start) * value
            rightScroll.dispatchRawDelta(goal - rightScroll.value)
        }
    }
    val run = rememberCoroutineScope()
    val context = androidx.compose.ui.platform.LocalContext.current
    // Not while a value row is open: its own Back handler (`TvValueRow`) closes the choices first and keeps focus on the row.
    BackHandler(enabled = inside && opened == null) { runCatching { left.requestFocus() } }

    var frameRateAdapt by remember { mutableStateOf(app.store.rememberValue("bildrateAnpassen") != "0") }
    val bitrates = remember { selectionRead(KernRules.bitrateLevels()) }
    val passthrough = remember { listOf(
        Choice("auto", translated("Automatisch")),
        Choice("off", translated("Aus (nur PCM)")),
        Choice("ac3", translated("Nur Dolby Digital")),
        Choice("all", translated("Alle erzwingen (auch DTS, TrueHD)"))) }
    val dv7 = remember { listOf(Choice("auto", translated("Automatisch")), Choice("off", translated("Aus (spielt als HDR10)"))) }
    val buffer = remember { JSONArray(KernRules.bufferLevels()).let { a -> (0 until a.length()).map { a.getJSONObject(it).let { o -> Choice(o.getString("wert"), o.getString("text")) } } } }
    val seconds = remember { JSONArray(KernRules.span()).let { a -> (0 until a.length()).map { a.getInt(it) } } }
    val audioChoice = remember { selectionRead(KernRules.audioLanguages()) }
    val subtitleSelection = remember { selectionRead(KernRules.languages(translated("Aus"))) }
    fun secondsSelection() = seconds.map { Choice(it.toString(), translated("%lld s", it)) }

    var server by remember { mutableStateOf<Pair<String, String>?>(null) }
    LaunchedEffect(Unit) {
        try {
            val o = JSONObject(withContext(Dispatchers.IO) { app.rk.serverInfo().await() })
            server = o.optString("name") to o.optString("version")
        } catch (x: CancellationException) { throw x } catch (_: Exception) {}
    }
    // For "Genre hinzufuegen" at the bottom: the same list as `GenreSelectionPage` on the phone.
    var allGenres by remember { mutableStateOf<List<String>>(emptyList()) }
    var genresDisturbed by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        allGenres = try {
            JSONArray(withContext(Dispatchers.IO) { app.rk.genres().await() }).let { a -> (0 until a.length()).map { a.getString(it) } }
        } catch (x: CancellationException) { throw x } catch (_: Exception) { genresDisturbed = true; emptyList() }
    }
    // For "Bibliothek hinzufuegen": libraries and collections not yet chosen (`LibrarySelectionPage`).
    var freeLibraries by remember { mutableStateOf<List<de.paulherter.swiftly.StartLibraryItem>>(emptyList()) }
    val selectedIds = app.settings.startLibraries.map { it.id }
    LaunchedEffect(selectedIds) { freeLibraries = de.paulherter.swiftly.startSelectionLoad(app) }
    var verification by remember { mutableStateOf<String?>(null) }
    val serverRow = listOfNotNull(server?.first?.ifEmpty { null } ?: app.serverName.value,
                                     server?.second?.let { "${ServerKind.from(app.kind()).shownName} $it" }).joinToString(" · ")

    // The look's glow stands still here (`lookGlow(fixed:)` on tvOS): the two columns scroll on their own.
    CompositionLocalProvider(LocalSettingsLook provides true) {
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
    TvGlow(app)
    Column(Modifier.fillMaxSize()
            // Side margin only: the top and bottom margin sits inside the two scrolling columns, so the lists scroll
            // out to the window edge (tvOS: `scrollClipDisabled()`). Measured before: the viewports ended 30 dp
            // inside the screen, and rows were cut mid-picture.
            .padding(horizontal = TvTheme.edgePage)) {
        Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(TvSpec.columnGap)) {
            // **Back to the left means onto the selected section** (tvOS: `.focusSection()` with
            // `.defaultFocus($left, section)`, Back sets `left = section`). Before, the geometric search from
            // the right found the account strip at the top, and Back always jumped to the first row, so
            // `left` now attaches to the selected row.
            //
            // **Scrollable**, like the right column: the account card and seven sections are taller than a
            // 1080 frame. Without scrolling, "Swiftly" got height 0 and focus landed on an invisible row below
            // the screen edge.
            Column(Modifier.width(TvSpec.sectionColumnWidth).alpha(leftAlpha).focusProperties { enter = { left } }
                    .verticalScroll(rememberScrollState()).padding(vertical = TvTheme.edgeTop).focusGroup()) {
                // **The iPad's profile list, in its order** (tvOS `ProfileView`): the title, the account card that opens
                // "Konto", the support card, "Funktionen", "Einstellungen", "Hilfe". Which rows exist, their titles and values
                // come from the core's profile page (`PageId.PROFILE`); the open area carries the selected surface.
                Text(translated("Profil"), style = TvTheme.subpageTitle, color = Theme.font,
                     modifier = Modifier.padding(bottom = SettingsLook.hairlineMargin))
                val profileVm = rememberTvSettingsVm(app, server?.second)
                val liveOffered = TvLiveHolder.model?.available == true
                val profile = remember(profileVm, profileTick, liveOffered) { profileVm?.let { tvSettingsPage(app, it, de.paulherter.swiftly.rustcore.PageId.PROFILE) } }
                Column(verticalArrangement = Arrangement.spacedBy(TvSpec.groupGap)) {
                    TvGroup(null) {
                        TvAccountCard(app, serverRow, selected = compartment == Compartment.Account,
                                      modifier = if (compartment == Compartment.Account) Modifier.focusRequester(left) else Modifier,
                                      focusChanged = { if (it) compartment = Compartment.Account }) { runCatching { right.requestFocus() } }
                    }
                    if (app.support.available || app.support.isSupporter) TvGroup(null) { TvSupportCard(app) }
                    val rows = profile?.sections.orEmpty().flatMap { it.rows }.filter { it.showsOn.tv }
                    // "Funktionen": the switches that turn an area on. No dead switch: a server without Live TV has no row.
                    val liveRow = rows.firstOrNull { it.key == "liveAktiv" }?.takeIf { it.enabled }
                    val requestsOffered = rows.any { (it.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.page == de.paulherter.swiftly.rustcore.PageId.SEERR }
                    if (liveRow != null || requestsOffered) {
                        TvGroup(profile?.sections?.firstOrNull { s -> s.rows.any { it.key == "liveAktiv" } }?.title ?: translated("Funktionen")) {
                            liveRow?.let { row ->
                                val on = (row.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Switch)?.on == true
                                TvToggleRow(row.title, on, Glyph.Tv) {
                                    // The page is read again; the row keeps its identity, so focus stays on it.
                                    profileVm?.let { vm -> runCatching { vm.send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch(row.key, !on)) } }
                                    TvLiveHolder.model?.setEnabled(!on)
                                    app.settings.reloadAll(); app.settings.coreSwitchesChanged?.invoke()
                                    profileTick++
                                }
                            }
                            if (requestsOffered) {
                                if (liveRow != null) SeparatorLine()
                                TvToggleRow(translated("Anfragen (Bereich)"), requestsArea, Glyph.SparkleSearch) {
                                    requestsArea = !requestsArea; app.store.remember("anfragenAn", if (requestsArea) "1" else "0")
                                }
                            }
                        }
                    }
                    // "Einstellungen": the core's page links, with the value the core gives each.
                    val links = profile?.sections?.firstOrNull { s -> s.rows.any { (it.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.page == de.paulherter.swiftly.rustcore.PageId.PLAYBACK } }
                    TvGroup(links?.title ?: translated("Einstellungen")) {
                        var firstRow = true
                        links?.rows.orEmpty().filter { it.showsOn.tv }.forEach { row ->
                            val link = row.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link ?: return@forEach
                            val area = when (link.page) {
                                de.paulherter.swiftly.rustcore.PageId.HOME -> Compartment.Home
                                de.paulherter.swiftly.rustcore.PageId.PLAYBACK -> Compartment.Playback
                                de.paulherter.swiftly.rustcore.PageId.TILES -> Compartment.Tiles
                                de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC -> Compartment.ServerSync
                                else -> null
                            } ?: return@forEach
                            if (!firstRow) SeparatorLine()
                            firstRow = false
                            // The server area shows the server's name as its value (the core puts it on the line below).
                            val value = if (area == Compartment.ServerSync) row.under ?: link.value else link.value
                            TvAreaRow(row.title, area.glyph, value, selected = area == compartment,
                                      modifier = if (area == compartment) Modifier.focusRequester(left) else Modifier,
                                      focusChanged = { if (it) compartment = area }) { runCatching { right.requestFocus() } }
                        }
                        // **One entry for requests, reports and the server** (core `profileEntry`): opens its page.
                        val management by produceState(ManagementEntry.last(app), app.accountSwitch.intValue, app.seerrConnected.value) {
                            value = ManagementEntry.load(app)
                        }
                        management?.let { entry ->
                            SeparatorLine()
                            TvAreaRow(entry.title, if (entry.kind == de.paulherter.swiftly.rustcore.ProfileEntryKind.ADMIN) Glyph.Gauge else Glyph.ArrowDown,
                                      ManagementEntry.mark(entry).takeIf { it > 0 }?.toString(), selected = false) { open(ManagementEntry.destination) }
                        }
                        SeparatorLine()
                        TvPicturesRow()
                    }
                    TvGroup(null) {
                        TvAreaRow(translated(Compartment.Swiftly.title), Compartment.Swiftly.glyph, null, selected = compartment == Compartment.Swiftly,
                                  modifier = if (compartment == Compartment.Swiftly) Modifier.focusRequester(left) else Modifier,
                                  focusChanged = { if (it) compartment = Compartment.Swiftly }) { runCatching { right.requestFocus() } }
                    }
                }
            }
            // **Right goes in, like OK** (tvOS: default focus on the top row): a step in lands on the top row, whichever row
            // stands level with the section you left.
            Column(Modifier.weight(1f).alpha(rightAlpha)
                    .focusProperties { enter = { right } }
                    .onFocusChanged { inside = it.hasFocus }
                    .onGloballyPositioned { viewportTop = it.positionInRoot().y }
                    .verticalScroll(rightScroll).padding(vertical = TvTheme.edgeTop).focusGroup()) {
                val first = Modifier.focusRequester(right)
                // Playback and Presentation compose their own boxes (`hasGroups` on tvOS); the others get one box titled
                // with the area name.
                val grouped = compartment != Compartment.Account && compartment != Compartment.Swiftly
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(TvSpec.groupGap)) {
                    // One reporter for the value rows below: where each one stands, for the scroll above.
                    val reportRow: (String, Float) -> Unit = { k, y -> rowTops[k] = y }
                    val setOpened: (String?) -> Unit = { opened = it }
                    when (compartment) {
                        Compartment.Home -> TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.HOME, open, first, opened, setOpened, reportRow, enter = { runCatching { right.requestFocus() } })
                        Compartment.Playback -> {
                            TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.PLAYBACK, open, first, opened, setOpened, reportRow, enter = { runCatching { right.requestFocus() } })
                            // Android TV only: surround and Dolby Vision (the core page has no such rows).
                            TvGroup(translated("Erweitert")) {
                                TvToggleRow(translated("Mehrkanal-Ton (5.1)"), e.multiChannelAudio, Glyph.Speaker) { e.multiChannelAudio = !e.multiChannelAudio }
                                SeparatorLine()
                                TvValueRow(translated("Surround-Ton durchreichen"), Glyph.PlayRectangle, passthrough.firstOrNull { it.value == e.passthrough }?.text,
                                           opened, setOpened, reportRow, passthrough, e.passthrough) { e.passthrough = it }
                                SeparatorLine()
                                TvValueRow(translated("Dolby Vision Profil 7"), Glyph.PlayRectangle, dv7.firstOrNull { it.value == e.dolbyVision7 }?.text,
                                           opened, setOpened, reportRow, dv7, e.dolbyVision7) { e.dolbyVision7 = it }
                                SeparatorLine()
                                TvToggleRow(translated("Dolby Vision mit HDR10+ als HDR10+ spielen"), e.dolbyAsHdr10Plus, Glyph.Film) { e.dolbyAsHdr10Plus = !e.dolbyAsHdr10Plus }
                            }
                        }
                        Compartment.Tiles -> TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.TILES, open, first, opened, setOpened, reportRow, enter = { runCatching { right.requestFocus() } })
                        Compartment.ServerSync -> TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC, open, first, opened, setOpened, reportRow, server?.second, enter = { runCatching { right.requestFocus() } })
                        Compartment.Account -> {
                            // The iPad's and Mac's "Konto" page (tvOS `.account`): the accounts as rows (a press switches),
                            // then what can be added, the cold-start question and sign-out. The settings sync stands on
                            // "Server und Abgleich", where the core puts it.
                            val accounts = remember(app.accountSwitch.intValue) { ProfilePickerRule.accounts(app) }
                            val anchor = accounts.firstOrNull { it.active } ?: accounts.firstOrNull()
                            TvGroup(translated("Konten")) {
                                accounts.forEachIndexed { i, a ->
                                    if (i > 0) SeparatorLine()
                                    TvAccountRow(a, if (a === anchor) first else Modifier) { if (!a.active) app.switchAccount(a.id) }
                                }
                                // u7-1b: accounts the core could not read: focusable rows, a press signs in again.
                                TvUnreadableAccountRows(app, open)
                            }
                            TvGroup(translated("Hinzufügen")) {
                                TvAction(translated("Konto hinzufügen"), Glyph.Plus, modifier = if (anchor == null) first else Modifier) {
                                    open(Destination("weiteresKonto", translated("Konto hinzufügen"), "WeiteresKonto"))
                                }
                                SeparatorLine()
                                TvAction(translated("Server hinzufügen"), Glyph.Server) {
                                    open(Destination("serveraufnahme", translated("Server hinzufügen"), "ServerAufnahme"))
                                }
                            }
                            // The way back from "off" in the cold-start picker.
                            TvGroup(null) { AskAtLaunchRow(app) }
                            TvGroup(null) { TvAction(translated("Abmelden"), Glyph.SignOut) { app.signOff() } }
                        }
                        Compartment.Swiftly -> {
                            // Mirrors the "Swiftly" section on tvOS. There QR codes; here the addresses to type in, since a QR
                            // image would need a library of its own. Rating opens the Play Store, which Android TV has; the rest
                            // needs a browser, which is usually missing.
                            // "Support Swiftly" first: the one row of this section that is always worth a look.
                            val supportShown = app.support.available || app.support.isSupporter
                            TvGroup(translated(compartment.title)) {
                            if (supportShown) {
                                TvSupportEntryRow(app, first)
                                SeparatorLine()
                            }
                            TvAction(translated("Swiftly bewerten"), Glyph.Star, modifier = if (supportShown) Modifier else first) {
                                app.addressOpen(context, app.communityAddress("play"))
                            }
                            SeparatorLine()
                            TvDisplay(translated("Discord beitreten"), app.communityAddress("discordKurz"), Glyph.Conversation)
                            SeparatorLine()
                            TvDisplay(translated("Fehler melden"), app.communityAddress("fehlerKurz"), Glyph.Beetle)
                            SeparatorLine()
                            // The TV has no share sheet: the log goes out as a QR code (SP-044), like "Share log" on tvOS.
                            TvAction(translated("Protokoll teilen"), Glyph.Document) {
                                open(Destination("protokolllink", translated("Protokoll teilen"), "ProtokollLink"))
                            }
                            SeparatorLine()
                            TvAction(translated("Open-Source-Lizenzen"), Glyph.Book) {
                                open(Destination("lizenzen", translated("Open-Source-Lizenzen"), "Lizenzen"))
                            }
                            // Last, as tvOS `TVVersionEntry`: the version, with the heart for supporters.
                            SeparatorLine()
                            TvVersionDisplay(app, de.paulherter.swiftly.BuildConfig.VERSION_NAME)
                            }
                        }
                    }
                }
            }
        }
    }
    }
    }
}

// MARK: - Rows

/** The version row; supporters see the heart and "Supporter" next to the number. */
@Composable
private fun TvVersionDisplay(app: SwiftlyApplication, version: String) {
    Row(Modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight),
        verticalAlignment = Alignment.CenterVertically) {
        Text("Swiftly", style = SettingsLook.rowText, color = Theme.font, maxLines = 1, modifier = Modifier.weight(1f))
        if (app.support.isSupporter) {
            Symbol(Glyph.HeartFilled, 11.dp, color = Theme.accent)
            Text(translated("Unterstützer"), style = TvTheme.tile, color = Theme.accent, maxLines = 1,
                 modifier = Modifier.padding(start = TvSpec.supporterGapStart, end = TvSpec.supporterGapEnd))
        }
        Text(version, style = SettingsLook.rowText, color = Theme.fontVeryQuiet, maxLines = 1)
    }
}

/** Row without action, a status only. Mirrors `DisplayRow`. Unlike every row beside it not a
 *  button: a status without effect that still accepts focus is a trap on a TV. */
@Composable
private fun TvDisplay(title: String, value: String, glyph: Glyph? = null, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.rowGap)) {
        RowSymbol(glyph, false)
        Text(title, style = SettingsLook.rowText, color = Theme.font,
             maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(TvSpec.rowSpacerMin))
        Text(value, style = SettingsLook.rowText, color = Theme.fontVeryQuiet, maxLines = 1)
    }
}

/** Value and arrow at the right end of a row (`SettingsValue`); on the white focus surface both turn dark. */
@Composable
private fun SettingsValue(value: String, arrow: Boolean, expanded: Boolean, enabled: Boolean, focus: Boolean) {
    val ink = if (focus) Theme.reason else Theme.fontVeryQuiet
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.valueGap)) {
        Text(value, style = SettingsLook.rowText, color = ink, maxLines = 1)
        if (arrow) Symbol(if (expanded) Glyph.AngleUp else Glyph.AngleDown, TvSpec.valueIcon, color = ink, strength = Strength.Semibold)
    }
}

/** Row that triggers something, with or without value and trailing arrow. Mirrors `ActionRow` with
 *  `SettingsRowsStyle` (the old `RowsStyle` anywhere the settings look is off). `name` is the server's wording (genre)
 *  and does not go through the catalog. `expanded` (a value row) turns the arrow up. `enabled = false` is dimmed
 *  and takes no focus. */
@Composable
internal fun TvAction(title: String = "", glyph: Glyph? = null, name: String? = null, value: String? = null,
                        arrow: Boolean = value != null, expanded: Boolean = false, enabled: Boolean = true,
                        modifier: Modifier = Modifier, perform: () -> Unit) {
    if (LocalSettingsLook.current) {
        TvSettingsRow(modifier, enabled = enabled, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            RowSymbol(glyph, focus)
            Text(name ?: title, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.font,
                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (value != null) SettingsValue(value, arrow, expanded, enabled, focus)
        }
        return
    }
    FocusArea(modifier.fillMaxWidth().focusProperties { canFocus = enabled }, magnifier = 1f, perform = { if (enabled) perform() }) { focus ->
        Row(Modifier.fillMaxWidth().height(TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.corner))
                .background(tvFocusSurface(focus)).padding(horizontal = TvSpec.rowInset),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvSpec.rowSpacing)) {
            Text(name ?: title, style = TvTheme.body.copy(fontWeight = if (focus) FontWeight.SemiBold else FontWeight.Medium),
                 color = if (enabled) Theme.font else Theme.fontVeryQuiet,
                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (value != null) {
                Text(value, style = TvTheme.tile, color = if (enabled) Theme.fontQuiet else Theme.fontVeryQuiet, maxLines = 1)
                if (arrow) Symbol(if (expanded) Glyph.AngleUp else Glyph.AngleDown, TvSpec.valueIcon,
                                  color = Theme.fontVeryQuiet.copy(alpha = if (enabled) 1f else 0.5f), strength = Strength.Semibold)
            }
        }
    }
}

/** A row with a value that opens its choice **below it** instead of a sheet (tvOS: `valueRow`). One open at a
 *  time; the choice is the same row shape, indented, with a check on the current one. A choice closes the row and
 *  hands focus back to it. */
@Composable
private fun TvValueRow(title: String, glyph: Glyph?, value: String?, opened: String?, setOpened: (String?) -> Unit,
                          report: (String, Float) -> Unit, entries: List<Choice>, selected: String,
                          enabled: Boolean = true, modifier: Modifier = Modifier, select: (String) -> Unit) {
    val open = opened == title
    val header = remember { FocusRequester() }
    // Back with the choices open closes them and puts focus on the row that opened them (focus rule 4); before, Back jumped to the
    // left column and left the choices open ("ist nach links gegangen").
    BackHandler(enabled = open) { setOpened(null); runCatching { header.requestFocus() } }
    Column(Modifier.fillMaxWidth().onGloballyPositioned { report(title, it.positionInRoot().y) }) {
        TvAction(title, glyph, value = value ?: "", expanded = open, enabled = enabled,
                 modifier = modifier.focusRequester(header)) { setOpened(if (open) null else title) }
        androidx.compose.animation.AnimatedVisibility(open,
            enter = androidx.compose.animation.expandVertically(tvTween(TvSpec.valueExpandMs, TvSpec.easeInOutCurve)) +
                    androidx.compose.animation.fadeIn(tvTween(TvSpec.valueExpandMs, TvSpec.easeInOutCurve)),
            exit = androidx.compose.animation.shrinkVertically(tvTween(TvSpec.valueExpandMs, TvSpec.easeInOutCurve)) +
                    androidx.compose.animation.fadeOut(tvTween(TvSpec.valueExpandMs, TvSpec.easeInOutCurve))) {
            // Settings look: the choices start under the title (symbol column + gap), not under the symbol.
            val look = LocalSettingsLook.current
            Column(Modifier.fillMaxWidth()
                       .padding(start = if (look) TvSpec.rowSymbolColumn + SettingsLook.rowGap else TvSpec.rowInset).focusGroup()) {
                entries.forEach { c ->
                    val isSelected = c.value == selected
                    val choiceMod = Modifier.semantics { this.selected = isSelected }
                    val pick = { select(c.value); setOpened(null); runCatching { header.requestFocus() }; Unit }
                    if (look) {
                        TvSettingsRow(choiceMod, spacing = TvSpec.rowSpacing, perform = pick) { focus ->
                            Box(Modifier.width(TvSpec.choiceCheckWidth), contentAlignment = Alignment.Center) {
                                if (isSelected) Symbol(Glyph.Checkmark, TvSpec.valueIcon, color = if (focus) Theme.reason else Theme.accent, strength = Strength.Semibold)
                            }
                            Text(c.text, style = SettingsLook.rowText.copy(fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium),
                                 color = if (focus) Theme.reason else Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        }
                    } else FocusArea(choiceMod.fillMaxWidth(), magnifier = 1f, perform = pick) { focus ->
                        Row(Modifier.fillMaxWidth().height(TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.corner))
                                .background(tvFocusSurface(focus)).padding(horizontal = TvSpec.rowInset),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvSpec.rowSpacing)) {
                            Box(Modifier.width(TvSpec.choiceCheckWidth), contentAlignment = Alignment.Center) {
                                if (isSelected) Symbol(Glyph.Checkmark, TvSpec.valueIcon, color = Theme.accent, strength = Strength.Semibold)
                            }
                            Text(c.text, style = TvTheme.body.copy(fontWeight = if (focus) FontWeight.SemiBold else FontWeight.Medium),
                                 color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

/** The drawn switch. Mirrors `Schalter` (tvOS). Not a Material `Switch`: own size, own radius, own
 *  motion. Focus sits on the row, not on the switch. Disabled keeps its position, dimmed. In the settings look
 *  (design): the knob is white in both states, off is white 18 %, on a focused row dark 18 %, on is the accent. */
@Composable
internal fun TvToggle(an: Boolean, enabled: Boolean = true, focus: Boolean = false) {
    val look = LocalSettingsLook.current
    val width = TvSpec.toggleWidth; val height = TvSpec.toggleHeight
    val circle = if (look) SettingsLook.toggleKnob else TvSpec.toggleKnob
    val inset = if (look) SettingsLook.toggleInset else TvSpec.toggleInset
    val animation = if (enabled) tvTween<Dp>(TvSpec.toggleMs, TvSpec.easeInOutCurve) else snap<Dp>()
    val offset by animateDpAsState(if (an) width - circle - inset else inset, animation, label = "schalterVersatz")
    // Only switching on/off glides; the focus changes the off track at once (focus never cross-fades a fill).
    val onTrack = if (!enabled) Theme.accent.copy(alpha = TvSpec.toggleTrackOnDisabledOpacity) else Theme.accent
    val offTrack = when {
        !enabled -> Color.White.copy(alpha = TvSpec.toggleTrackOffDisabledOpacity)
        look && focus -> Theme.reason.copy(alpha = 0.18f)
        look -> Color.White.copy(alpha = 0.18f)
        else -> Color.White.copy(alpha = TvSpec.toggleTrackOffOpacity)
    }
    val onKnob = when { !enabled -> Color.White.copy(alpha = TvSpec.toggleKnobDisabledOpacity); look -> Color.White; else -> Theme.reason }
    val offKnob = if (!enabled) Color.White.copy(alpha = TvSpec.toggleKnobDisabledOpacity) else Color.White
    val share by animateFloatAsState(if (an) 1f else 0f, if (enabled) tvTween(TvSpec.toggleMs, TvSpec.easeInOutCurve) else snap(), label = "schalterAn")
    val capsule = androidx.compose.ui.graphics.lerp(offTrack, onTrack, share)
    val button = androidx.compose.ui.graphics.lerp(offKnob, onKnob, share)
    Box(Modifier.width(width).height(height).clip(CircleShape).background(capsule)) {
        Box(Modifier.offset(x = offset, y = inset).size(circle).clip(CircleShape).background(button))
    }
}

/** Row with a switch on the right. Mirrors `ToggleRow`. The whole row is pressed. */
@Composable
internal fun TvToggleRow(title: String, an: Boolean, glyph: Glyph? = null, enabled: Boolean = true, modifier: Modifier = Modifier, perform: () -> Unit) {
    // The switch is drawn, not a widget: without this the row tells neither a screen reader nor a test whether it is on.
    val state = modifier.semantics { toggleableState = ToggleableState(an); role = Role.Switch }
    if (LocalSettingsLook.current) {
        TvSettingsRow(state, enabled = enabled, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            RowSymbol(glyph, focus)
            Text(title, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.font, maxLines = 1,
                 overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(TvSpec.rowSpacerMin))
            TvToggle(an, enabled, focus)
        }
        return
    }
    FocusArea(state.fillMaxWidth().focusProperties { canFocus = enabled }, magnifier = 1f, perform = { if (enabled) perform() }) { focus ->
        Row(Modifier.fillMaxWidth().height(TvTheme.rowsHeight).clip(smoothRoundedShape(TvTheme.corner))
                .background(tvFocusSurface(focus)).padding(horizontal = TvSpec.rowInset),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvSpec.rowSpacing)) {
            Text(title, style = TvTheme.body.copy(fontWeight = if (focus) FontWeight.SemiBold else FontWeight.Medium),
                 color = if (enabled) Theme.font else Theme.fontVeryQuiet, maxLines = 1,
                 overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            TvToggle(an, enabled)
        }
    }
}

/** The move control of a Home row (tvOS `homeRow`): one ⇅ button. A press picks the row up (the symbol turns into a tick),
 *  Up/Down move it among the rows, a second press keeps the place, Back puts it back. While a row moves, the other rows and
 *  their buttons rest. */
@Composable
private fun TvMoveButton(moving: Boolean, released: Boolean, press: () -> Unit, step: (Int) -> Unit, cancel: () -> Unit) {
    TvButton(null, if (moving) Glyph.Checkmark else Glyph.Sort, height = TvSpec.iconButtonHeight, released = released,
             description = translated(if (moving) "Fertig" else "Verschieben"),
             modifier = Modifier.onPreviewKeyEvent { e ->
                 if (!moving) return@onPreviewKeyEvent false
                 val down = e.type == androidx.compose.ui.input.key.KeyEventType.KeyDown
                 when (e.key) {
                     androidx.compose.ui.input.key.Key.DirectionUp -> { if (down) step(-1); true }
                     androidx.compose.ui.input.key.Key.DirectionDown -> { if (down) step(1); true }
                     androidx.compose.ui.input.key.Key.DirectionLeft, androidx.compose.ui.input.key.Key.DirectionRight -> true
                     androidx.compose.ui.input.key.Key.Back -> { if (!down) cancel(); true }
                     else -> false
                 }
             }) { press() }
}

/** A Home row: on or off, and its move control. Mirrors `homeRow` for a rail. */
@Composable
private fun TvRailsRow(name: String, an: Boolean, mover: @Composable () -> Unit, resting: Boolean, toggle: () -> Unit, first: Modifier = Modifier) {
    // The row keeps the settings row inset on its right (tvOS `.padding(.horizontal, rowInsetTV)`): its lifted white face stops
    // short of the ⇅ button, and the button keeps a margin to the group's edge.
    Row(Modifier.fillMaxWidth().padding(end = TvSpec.rowSpacing), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(TvSpec.rowSpacing)) {
        TvToggleRow(name, an, enabled = !resting, modifier = Modifier.weight(1f).padding(end = tvDp(26f)).then(first), perform = toggle)
        mover()
    }
}

/** A chosen library or genre: OK removes it, the ⇅ control moves it. The name comes from the server. */
@Composable
private fun TvLibraryRow(name: String, mover: @Composable () -> Unit, resting: Boolean, remove: () -> Unit, first: Modifier = Modifier) {
    Row(Modifier.fillMaxWidth().padding(end = TvSpec.rowSpacing), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(TvSpec.rowSpacing)) {
        TvAction(name = name, value = translated("Entfernen"), arrow = false, enabled = !resting, modifier = Modifier.weight(1f).padding(end = tvDp(26f)).then(first), perform = remove)
        mover()
    }
}

/** Hairline between rows. Mirrors `SeparatorLine` in the settings look: the line is the last pixel inside the 84 pt
 *  high row, so it takes no height of its own. */
@Composable
private fun SeparatorLine() {
    Box(Modifier.fillMaxWidth().height(0.dp).drawBehind {
        drawRect(Theme.line, topLeft = androidx.compose.ui.geometry.Offset(0f, -1.dp.toPx()),
                 size = androidx.compose.ui.geometry.Size(size.width, 1.dp.toPx()))
    })
}

// MARK: - Account

/** The image of another account, otherwise its initial: the same pattern as `ProfileImage`, only for
 *  an account that is not the current one (own address instead of `app.rk`). */
@Composable
internal fun AccountCircle(name: String, image: String?, size: Dp) {
    SubcomposeAsyncImage(model = image, contentDescription = name, contentScale = ContentScale.Crop,
        modifier = Modifier.size(size).clip(CircleShape),
        error = {
            Box(Modifier.fillMaxSize().background(Theme.profileBrush(name)), contentAlignment = Alignment.Center) {
                Text(name.take(1).uppercase(), color = Theme.font,
                     style = TextStyle(fontSize = (size.value * 0.38f).sp, fontWeight = FontWeight.SemiBold))
            }
        })
}

/** u7-1b: the notice once, then one focusable row per server the core could not read ("Emby · Neu anmelden nötig"). */
@androidx.compose.runtime.Composable
internal fun TvUnreadableAccountRows(app: de.paulherter.swiftly.SwiftlyApplication, open: (de.paulherter.swiftly.Destination) -> Unit) {
    val found = de.paulherter.swiftly.rememberUnreadableAccounts(app) ?: return
    found.kinds.forEach { raw ->
        val kind = de.paulherter.swiftly.ServerKind.from(raw)
        TvAction(name = kind.displayName, glyph = Glyph.Server, value = found.label) {
            open(de.paulherter.swiftly.signInAgainDestination(kind, found.addressFor(raw), found.userNameFor(raw)))
        }
        SeparatorLine()
    }
}

/**
 * **One settings page, wording, rows, values and questions from the core's settings tree** (`SettingsVm.page`), laid out with
 * the TV settings rows (groups, switch rows, rows that open their choice below). Writes go to the core as intents; the page
 * is read again after each one. The core decides which rows exist on TV (`showsOn.tv`) and which are greyed (`enabled`,
 * with its reason in `under`, e.g. "Dieser Server hat kein Live TV."). Live TV on/off (`liveAktiv`) also reaches the tab
 * list through the Live model.
 */
@Composable
private fun TvCorePage(app: SwiftlyApplication, rootId: de.paulherter.swiftly.rustcore.PageId, open: (Destination) -> Unit, first: Modifier,
                       opened: String?, setOpened: (String?) -> Unit, report: (String, Float) -> Unit, serverVersion: String? = null, enter: () -> Unit = {}) {
    var tick by remember { mutableIntStateOf(0) }
    // The Home row being moved and how far it went (tvOS `HomeRowMoveMode`: idle / moving, Back restores).
    var movingRow by remember { mutableStateOf<String?>(null) }
    var movedBy by remember { mutableIntStateOf(0) }
    // A link row (Seerr, Erweitert on Server und Abgleich) opens its page in place; Back returns to the area.
    var sub by remember(rootId) { mutableStateOf<de.paulherter.swiftly.rustcore.PageId?>(null) }
    val id = sub ?: rootId
    // Back from a sub page returns to the link row that opened it, not to the area list.
    var lastLink by remember(rootId) { mutableStateOf<String?>(null) }
    val linkFocus = remember { FocusRequester() }
    val backScope = rememberCoroutineScope()
    androidx.activity.compose.BackHandler(enabled = sub != null) {
        sub = null; setOpened(null)
        backScope.launch {
            // The row is attached again a few frames after the page closes; ask until it takes, then once more after the focus search settled.
            // Losing the focused row of the closed page sends focus to the area list (`inside` = false), so `enter()` first puts it back
            // into the right column.
            withFrameNanos { }; enter()
            var tries = 0
            while (tries++ < 30 && runCatching { linkFocus.requestFocus() }.isFailure) withFrameNanos { }
            kotlinx.coroutines.delay(120); enter(); runCatching { linkFocus.requestFocus() }
        }
    }
    val cancelFocus = remember { FocusRequester() }
    var ask by remember { mutableStateOf<Pair<String, de.paulherter.swiftly.rustcore.ConfirmKind>?>(null) }
    var verification by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val vm = rememberTvSettingsVm(app, serverVersion) ?: return
    val live = TvLiveHolder.model?.available == true
    val page = remember(tick, id, live) { tvSettingsPage(app, vm, id) } ?: return
    fun send(i: de.paulherter.swiftly.rustcore.SettingsIntent) {
        runCatching { vm.send(i) }
        // The core wrote the value into the preference file: the cached settings read it again and the rules in the core
        // (missing episodes, episode image, one Home row) get the stored values, as the phone does after every change.
        app.settings.reloadAll(); app.settings.coreSwitchesChanged?.invoke()
        tick++
    }
    // Back while a Home row moves puts it back where it was (the system's back reaches no key handler on newer Android TV).
    androidx.activity.compose.BackHandler(enabled = movingRow != null) {
        val row = movingRow
        if (row != null && movedBy != 0) {
            send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.Shift(row, -movedBy)))
            de.paulherter.swiftly.StartOrderStore.version.intValue++
        }
        movingRow = null; movedBy = 0
    }
    var firstUsed = false
    fun firstMod(): Modifier = if (firstUsed) Modifier else { firstUsed = true; first }
    // The question opens with focus on "Abbrechen" (the safe answer).
    LaunchedEffect(ask) { if (ask != null) { withFrameNanos { }; withFrameNanos { }; runCatching { cancelFocus.requestFocus() } } }
    ask?.let { (title, kind) ->
        TvGroup(title + "?") {
            TvAction(translated("Abbrechen"), modifier = Modifier.focusRequester(cancelFocus)) { ask = null }
            SeparatorLine()
            TvAction(title) { send(de.paulherter.swiftly.rustcore.SettingsIntent.Confirm(kind, true)); ask = null }
        }
    }
    page.sections.forEach { section ->
        val requestsOff = app.store.rememberValue("anfragenAn") == "0"
        val rows = section.rows.filter { it.showsOn.tv && !(requestsOff && it.key == "seerr") && (it.control !is de.paulherter.swiftly.rustcore.SettingsRowControl.Link || it.key in setOf("utAussehen", "eigeneHeader", "seerr", "erweitert")) }
        if (rows.isEmpty()) return@forEach
        TvGroup(section.title.ifEmpty { page.title }) {
            rows.forEachIndexed { i, row ->
                if (i > 0) SeparatorLine()
                val c = row.control
                // The entry focus (`first`) goes to the first FOCUSABLE row: a display row (Info/Status/Meter) must not use it up,
                // or OK on an area whose first row is a display (Server und Abgleich) found no row to enter.
                val focusable = c !is de.paulherter.swiftly.rustcore.SettingsRowControl.Info && c !is de.paulherter.swiftly.rustcore.SettingsRowControl.Status &&
                    c !is de.paulherter.swiftly.rustcore.SettingsRowControl.Meter
                val m = if (ask == null && focusable) firstMod() else Modifier
                when (c) {
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Switch -> {
                        TvToggleRow(row.title, c.on, null, enabled = row.enabled, modifier = m) {
                            send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch(row.key, !c.on))
                            if (row.key == "liveAktiv") TvLiveHolder.model?.setEnabled(!c.on)
                        }
                        if (!row.enabled) row.under?.let { Text(it, style = TvTheme.small, color = Theme.fontVeryQuiet, modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)) }
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Choice -> TvValueRow(row.title, null, c.shown, opened, setOpened, report,
                        c.options.map { Choice(it.value, it.label) }, c.selected, enabled = row.enabled, modifier = m) { send(de.paulherter.swiftly.rustcore.SettingsIntent.SetChoice(row.key, it)) }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Info -> TvDisplay(row.title, c.value)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Status -> TvDisplay(row.title, c.text)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Meter -> TvDisplay(row.title, c.text)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Link -> TvAction(row.title, value = c.value, arrow = false,
                        modifier = if (row.key == lastLink) m.focusRequester(linkFocus) else m) {
                        if (row.key == "utAussehen") open(Destination("untertitelaussehen", row.title, "Untertitelaussehen"))
                        else if (row.key == "seerr" || row.key == "erweitert") { setOpened(null); lastLink = row.key; sub = c.page; scope.launch { withFrameNanos { }; withFrameNanos { }; enter() } }
                        else open(Destination("eigenkoepfe", row.title, "EigeneKoepfe"))
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Reorder -> Column {
                        // One ⇅ control per row, as tvOS: the order lives in the same store the phone reads. Each step is
                        // written at once (the core's `Shift`); Back undoes the steps of this move.
                        val e = app.settings
                        c.items.forEachIndexed { j, item ->
                            androidx.compose.runtime.key(item.id) {
                            if (j > 0) SeparatorLine()
                            val shove: (Int) -> Unit = { step -> send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.Shift(item.id, step))); de.paulherter.swiftly.StartOrderStore.version.intValue++ }
                            val isMoving = movingRow == item.id
                            val resting = movingRow != null && !isMoving
                            val mover: @Composable () -> Unit = {
                                TvMoveButton(isMoving, released = !resting,
                                    press = { if (isMoving) { movingRow = null; movedBy = 0 } else { movingRow = item.id; movedBy = 0 } },
                                    step = { d -> val at = c.items.indexOfFirst { it.id == item.id }
                                             if (at + d in c.items.indices) { shove(d); movedBy += d } },
                                    cancel = { if (movedBy != 0) shove(-movedBy); movingRow = null; movedBy = 0 })
                            }
                            when {
                                item.id.startsWith("library:") -> TvLibraryRow(item.title, mover, resting,
                                    remove = { e.startLibraries = e.startLibraries.filter { "library:" + it.id != item.id }; tick++ }, first = if (j == 0) m else Modifier)
                                item.id.startsWith("genre:") -> TvLibraryRow(item.title, mover, resting,
                                    remove = { e.startGenres = e.startGenres - item.id.removePrefix("genre:"); tick++ }, first = if (j == 0) m else Modifier)
                                else -> TvRailsRow(item.title, item.on, mover, resting,
                                    toggle = { e.startOut = if (item.id in e.startOut) e.startOut - item.id else e.startOut + item.id; tick++ }, first = if (j == 0) m else Modifier)
                            }
                            }
                        }
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Action -> {
                        val kindAsk = c.confirm
                        val shown = if (row.key == "verbindungPruefen") verification else c.value
                        TvAction(row.title, value = shown, arrow = false, enabled = row.enabled, modifier = m) {
                            when {
                                row.key == "verbindungPruefen" -> {
                                    verification = translated("Moment…")
                                    scope.launch {
                                        verification = try {
                                            val o = JSONObject(withContext(Dispatchers.IO) { app.rk.serverInfo().await() })
                                            translated("Erreichbar — Jellyfin %@", o.optString("version"))
                                        } catch (x: CancellationException) { throw x } catch (x: Exception) { errorString(app, x) }
                                    }
                                }
                                kindAsk != null -> ask = row.title to kindAsk
                                else -> send(de.paulherter.swiftly.rustcore.SettingsIntent.Action(row.key))
                            }
                        }
                    }
                    else -> Unit
                }
            }
        }
    }
}

// MARK: - The core's settings pages

/** The settings view model of the TV (`SettingsVm` over the shared preference file), one per profile page visit. */
@Composable
private fun rememberTvSettingsVm(app: SwiftlyApplication, serverVersion: String?): de.paulherter.swiftly.rustcore.SettingsVm? {
    val seerrOn = app.seerrConnected.value
    return remember(serverVersion, seerrOn) {
        runCatching {
            val prefs = de.paulherter.swiftly.rustcore.host.SharedStringPrefs(app.getSharedPreferences("swiftly", android.content.Context.MODE_PRIVATE))
            val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
                platform = de.paulherter.swiftly.rustcore.SettingsPlatform.TV, seerr = true, settingsSync = true, downloads = false, server = app.activeServer().orEmpty().lowercase().trimEnd('/'),
                serverName = app.serverName.value, serverVersion = serverVersion, canConvert = false, watchersPlugin = false, landscapeLockPossible = false,
                seerrConnected = seerrOn, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
                accountNextAuto = null, libraries = emptyList())
            app.rk.core().settingsVmNative(de.paulherter.swiftly.rustcore.host.AndroidSettingsStore(prefs), de.paulherter.swiftly.shared.Texts.language, facts)
        }.getOrNull()
    }
}

/** One page of the core's settings tree for the TV, with the profile in the iPad's grouping (`newLayout`). */
private fun tvSettingsPage(app: SwiftlyApplication, vm: de.paulherter.swiftly.rustcore.SettingsVm,
                           id: de.paulherter.swiftly.rustcore.PageId): de.paulherter.swiftly.rustcore.SettingsPage? = runCatching {
    val kind = when (app.kind()) { "plex" -> de.paulherter.swiftly.rustcore.ServerKind.PLEX; "emby" -> de.paulherter.swiftly.rustcore.ServerKind.EMBY; else -> de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN }
    val input = app.rk.core().settingsTreeInputNow(de.paulherter.swiftly.rustcore.SettingsAppFactsNow(
        kind = kind, liveTv = TvLiveHolder.model?.available == true, look = de.paulherter.swiftly.rustcore.LookCardPart.NoLook, accountName = app.username(),
        isAdministrator = false, hub = null, downloadsRunning = 0u, version = de.paulherter.swiftly.BuildConfig.VERSION_NAME, supporter = false,
        cloudAvailable = kind == de.paulherter.swiftly.rustcore.ServerKind.PLEX,
        addable = de.paulherter.swiftly.rustcore.SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null, diskTotalBytes = 0L,
        newLayout = true, severalServers = false),
        de.paulherter.swiftly.shared.Texts.language)
    vm.page(id, input)
}.getOrNull()

// MARK: - Left column rows

/** An entry of the left column in the settings look (tvOS `areaRow`: `SwiftlyRow(.navigation)`): symbol, name, the value the
 *  core gives, a chevron. The open area carries the selected surface (`surfaceSelected`); focus is the white surface. */
@Composable
private fun TvAreaRow(title: String, glyph: Glyph, value: String?, selected: Boolean, modifier: Modifier = Modifier,
                      focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    Box(modifier.semantics { this.selected = selected }) {
        if (selected) Box(Modifier.matchParentSize()
            .layout { m, c -> val p = m.measure(c.copy(minWidth = c.maxWidth + 26.dp.roundToPx(), maxWidth = c.maxWidth + 26.dp.roundToPx())); layout(c.maxWidth, p.height) { p.place(-13.dp.roundToPx(), 0) } }
            .clip(smoothRoundedShape(TvTheme.corner)).background(de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfaceSelected.color))
        TvSettingsRow(Modifier, focusChanged = focusChanged, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            RowSymbol(glyph, focus)
            // The name is measured first; the value takes what is left and gives way.
            Text(title, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val ink = if (focus) Theme.reason else Theme.fontVeryQuiet
            Text(value.orEmpty(), style = SettingsLook.rowText, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 textAlign = androidx.compose.ui.text.style.TextAlign.End, modifier = Modifier.weight(1f))
            Symbol(Glyph.AngleRight, TvSpec.valueIcon, color = ink, strength = Strength.Semibold)
        }
    }
}

/** The account as the iPad's card (tvOS `accountCard`): picture, name, server; a press opens "Konto" on the right. */
@Composable
private fun TvAccountCard(app: SwiftlyApplication, serverRow: String, selected: Boolean, modifier: Modifier = Modifier,
                          focusChanged: (Boolean) -> Unit, perform: () -> Unit) {
    Box(modifier.semantics { this.selected = selected }) {
        if (selected) Box(Modifier.matchParentSize()
            .layout { m, c -> val p = m.measure(c.copy(minWidth = c.maxWidth + 26.dp.roundToPx(), maxWidth = c.maxWidth + 26.dp.roundToPx())); layout(c.maxWidth, p.height) { p.place(-13.dp.roundToPx(), 0) } }
            .clip(smoothRoundedShape(TvTheme.corner)).background(de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfaceSelected.color))
        TvSettingsRow(Modifier, focusChanged = focusChanged, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            Box(Modifier.padding(vertical = 8.dp)) {
                ProfileImage(app, TvSpec.accountStripCircle)
                SupporterAvatarHeart(app, TvSpec.accountStripCircle)
            }
            Column(Modifier.weight(1f)) {
                Text(app.username(), style = SettingsLook.rowText.copy(fontWeight = FontWeight.SemiBold), color = if (focus) Theme.reason else Theme.font,
                     maxLines = 1, overflow = TextOverflow.Ellipsis)
                // Server data, not catalog text.
                Text(serverRow, style = TvTheme.small, color = if (focus) Theme.reason else Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Symbol(Glyph.AngleRight, TvSpec.valueIcon, color = if (focus) Theme.reason else Theme.fontVeryQuiet, strength = Strength.Semibold)
        }
    }
}

/** The iPad's card under the account (tvOS `supportCard`): "Swiftly unterstützen · Looks als Dankeschön", for a supporter
 *  "Dein Look" with the look's name. Opens the TV's support page. */
@Composable
private fun TvSupportCard(app: SwiftlyApplication) {
    val supporter = app.support.isSupporter
    TvSettingsRow(Modifier.semantics(mergeDescendants = true) { role = Role.Button }, spacing = SettingsLook.rowGap,
                  perform = { tvSupportOpen(app) }) { focus ->
        RowSymbol(Glyph.HeartFilled, focus)
        Column(Modifier.weight(1f).padding(vertical = 5.dp)) {
            Text(translated(if (supporter) "Dein Look" else "Swiftly unterstützen"), style = SettingsLook.rowText,
                 color = if (focus) Theme.reason else Theme.font, maxLines = 1)
            Text(if (supporter) app.looks.info(app.looks.palette.value.look).name else translated("Looks als Dankeschön"), style = TvTheme.small,
                 color = if (focus) Theme.reason else Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Symbol(Glyph.AngleRight, TvSpec.valueIcon, color = if (focus) Theme.reason else Theme.fontVeryQuiet, strength = Strength.Semibold)
    }
}

/** The iPad's row "Bilder: … · Leeren" (tvOS `picturesRow`): a press empties the stored posters and backgrounds. */
@Composable
private fun TvPicturesRow() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val loader = remember { coil3.SingletonImageLoader.get(context) }
    var bytes by remember { mutableStateOf<Long?>(null) }
    val run = rememberCoroutineScope()
    LaunchedEffect(Unit) { bytes = withContext(Dispatchers.IO) { loader.diskCache?.size } }
    TvAction(translated("Bilder"), Glyph.Papierkorb,
             value = bytes?.let { android.text.format.Formatter.formatShortFileSize(context, it) + " · " + translated("Leeren") }, arrow = false) {
        loader.memoryCache?.clear()
        run.launch { withContext(Dispatchers.IO) { loader.diskCache?.clear(); bytes = loader.diskCache?.size } }
    }
}

/** One account of the "Konto" page (tvOS `accountRow`): picture, name, server; the active one carries the tick. */
@Composable
private fun TvAccountRow(a: ProfilePickerRule.Entry, modifier: Modifier, perform: () -> Unit) {
    TvSettingsRow(modifier, spacing = SettingsLook.rowGap, perform = perform) { focus ->
        Box(Modifier.padding(vertical = 6.dp)) { AccountCircle(a.name, a.image, TvSpec.accountStripCircle) }
        Column(Modifier.weight(1f)) {
            // Server data, not catalog text.
            Text(a.name, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(a.server, style = TvTheme.small, color = if (focus) Theme.reason else Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (a.active) Symbol(Glyph.Checkmark, TvSpec.valueIcon, color = if (focus) Theme.reason else Theme.accent, strength = Strength.Semibold)
    }
}
