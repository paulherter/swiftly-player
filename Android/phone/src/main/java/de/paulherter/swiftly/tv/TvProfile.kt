package de.paulherter.swiftly.tv

import de.paulherter.swiftly.KernRules
import de.paulherter.swiftly.ProfilePickerRule
import de.paulherter.swiftly.R

import de.paulherter.swiftly.design.SwiftlyFold
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.parts.SwiftlyTvLook
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.support.SupporterAvatarHeart
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray

/** Mirrors `SectionSelection` (tvOS): the name only, no icon. The headings on the right
 *  ("PLAYBACK" etc.) are the same wording, not a second label. */
private enum class Compartment(val title: String, val glyph: Glyph) {
    Home("Startseite", Glyph.House), Playback("Wiedergabe", Glyph.PlayOutline), Tiles("Aussehen", Glyph.Grid),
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
    /** Between a group's edge and its rows, all around. */
    val groupEdge = tvDp(SwiftlyTvLook.groupEdge)
    /** Between a group title and its box (20 pt). */
    val groupTitleGap = 10.dp
    val hairlineMargin = 14.dp  // tv-spec: unrelated
    val toggleKnob = 21.dp
    val toggleInset = 2.dp
    /** A row's symbol is as large as its title (30 pt), in the 52 pt column; the arrow at its end is 24 pt. */
    val rowSymbol = 15.dp
    val rowArrow = 12.dp
    /** The check before the chosen entry of an open choice (`heading.category`, 17 pt). */
    val choiceCheck = 8.5.dp
    /** A picture before the title (`markSide`, 60 pt) and the account's own, which is larger and hangs over it (84 pt). */
    val markSide = TvSpec.headerProfileImage
    val accountAvatar = TvSpec.accountAvatar
    /** Between a title and the quiet line under it (8 pt). */
    val underGap = 4.dp
    /** Where the hairline starts when the row below it has a symbol: under its title. */
    val hairlineStart = TvSpec.rowSymbolColumn + rowGap
    /** Row text: 30 pt / 500. */
    val rowText = TvTheme.body.copy(fontWeight = FontWeight.Medium)
    /** A group's title: 44 pt / bold / -0.4. */
    val groupTitle = TvTheme.subpageTitle.copy(fontSize = 22.sp, letterSpacing = (-0.2).sp)
}

/** Every settings row has the one look now; the sharing pages still provide this, nothing reads it. It goes when they stop. */
internal val LocalSettingsLook = compositionLocalOf { false }

/** The key of the row on the right that opened a page of its own: Back lands on that row again, not on the section list. */
private var openedRow: String? = null
/** The account switch count when a sign-in page was opened: after a finished sign-in the profile opens as usual, not on that row. */
private var openedAt = -1

/** A group title of the settings: 44 pt bold, no inset (tvOS `rowGroupTitleTV`). */
@Composable
private fun SettingsHeading(text: String, modifier: Modifier = Modifier) {
    Text(text, style = SettingsLook.groupTitle, color = Theme.fontText, modifier = modifier)
}

/** One box with its title above on the bare background (`TVGroup`): title on the background, group `groupsArea`. The rows stand
 *  10 pt in from the box on every side, so their round focus surface follows the box's corner. */
@Composable
internal fun TvGroup(title: String?, footer: String? = null, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(SettingsLook.groupTitleGap)) {
        if (title != null) SettingsHeading(title)
        Column(verticalArrangement = Arrangement.spacedBy(tvDp(8f))) {
            Column(Modifier.clip(smoothRoundedShape(TvTheme.cornerBox)).background(TvTheme.groupsArea)
                       .padding(horizontal = SettingsLook.groupInset + SettingsLook.groupEdge, vertical = SettingsLook.groupEdge), content = content)
            if (footer != null) Text(footer, style = TvTheme.small, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = SettingsLook.groupInset))
        }
    }
}

/** The symbol column of a settings row: symbol 20 in a 26 column, white like the title (it names the row). */
@Composable
private fun RowSymbol(glyph: Glyph?, focus: Boolean) {
    if (glyph == null) return
    Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
        Symbol(glyph, SettingsLook.rowSymbol, color = if (focus) Theme.reason else Theme.fontText, strength = Strength.Medium)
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
    val returnRow = remember { openedRow.takeIf { openedAt < 0 || openedAt == app.accountSwitch.intValue }.also { if (it == null) openedRow = null; openedAt = -1 } }
    val returnFocus = remember { FocusRequester() }
    // Every way into the right column lands on its top row, a request for one of its rows too, unless it comes back to that row.
    val comingBack = remember { booleanArrayOf(false) }
    fun returning(key: String): Modifier = if (key == returnRow) Modifier.focusRequester(returnFocus) else Modifier
    LaunchedEffect(Unit) {
        if (returnRow == null) return@LaunchedEffect
        openedRow = null
        // After the page and the first focus have settled (`firstFocus` waits twice the deadline).
        kotlinx.coroutines.delay(3 * TvTheme.focusDeadline)
        comingBack[0] = true
        runCatching { returnFocus.requestFocus() }
        comingBack[0] = false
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
    val passthrough = remember { passthroughChoices() }
    val dv7 = remember { dolbyVision7Choices() }
    val seconds = remember { JSONArray(KernRules.span()).let { a -> (0 until a.length()).map { a.getInt(it) } } }
    val audioChoice = remember { selectionRead(KernRules.audioLanguages()) }
    val subtitleSelection = remember { selectionRead(KernRules.languages(translated("Aus"))) }
    fun secondsSelection() = seconds.map { Choice(it.toString(), translated("%lld s", it)) }

    var server by remember { mutableStateOf<ServerShown?>(null) }
    LaunchedEffect(Unit) {
        try {
            server = app.serverShown()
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
    val serverRow = listOfNotNull(server?.name?.ifEmpty { null } ?: app.serverName.value,
                                     server?.shownLine).joinToString(" · ")

    // The look's glow stands still here (`lookGlow(fixed:)` on tvOS): the two columns scroll on their own.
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
            Column(Modifier.width(TvSpec.sectionColumnWidth).alpha(leftAlpha).focusProperties { enter = tvColumnEntry { left } }
                    .verticalScroll(rememberScrollState()).padding(vertical = TvTheme.edgeTop).focusGroup()) {
                // **The iPad's profile list, in its order** (tvOS `ProfileView`): the title, the account card that opens
                // "Konto", the support card, "Funktionen", "Einstellungen", "Hilfe". Which rows exist, their titles and values
                // come from the core's profile page (`PageId.PROFILE`); the open area carries the selected surface.
                Text(translated("Profil"), style = TvTheme.subpageTitle, color = Theme.fontText,
                     modifier = Modifier.padding(bottom = SettingsLook.hairlineMargin))
                val profileVm = rememberTvSettingsVm(app, server?.version)
                val liveOffered = TvLiveHolder.model?.available == true
                val profile = remember(profileVm, profileTick, liveOffered) { profileVm?.let { it.setStartLibraries(tvStartLibraries(app)); tvSettingsPage(app, it, de.paulherter.swiftly.rustcore.PageId.PROFILE) } }
                // The quality beside "Wiedergabe" is the one the page shows and the film uses.
                val playbackVm = rememberTvSettingsVm(app, server?.version, everyServer = true)
                val quality = remember(playbackVm, profileTick) { playbackVm?.let { tvSettingsPage(app, it, de.paulherter.swiftly.rustcore.PageId.PROFILE) }?.let(::tvPlaybackValue) }
                Column(verticalArrangement = Arrangement.spacedBy(TvSpec.groupGap)) {
                    TvGroup(null) {
                        TvAccountCard(app, serverRow, selected = compartment == Compartment.Account,
                                      modifier = if (compartment == Compartment.Account) Modifier.focusRequester(left) else Modifier,
                                      focusChanged = { if (it) compartment = Compartment.Account }) { runCatching { right.requestFocus() } }
                    }
                    if (app.support.available || app.support.isSupporter) TvGroup(null) {
                        TvSupportCard(app)
                        // The devices that share a support stand under its look: both belong to being a supporter.
                        if (app.support.isSupporter) de.paulherter.swiftly.share.Share.TvDevicesRow(app, returning("geraete")) { openedRow = "geraete"; open(it) }
                    }
                    val rows = profile?.sections.orEmpty().flatMap { it.rows }.filter { it.showsOn.tv }
                    // "Funktionen": the switches that turn an area on. No dead switch: a server without Live TV has no row.
                    val liveRow = rows.firstOrNull { it.key == "liveAktiv" }?.takeIf { it.enabled }
                    val requestsOffered = rows.any { (it.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.page == de.paulherter.swiftly.rustcore.PageId.SEERR }
                    val connectRow = rows.firstOrNull { it.key == "swiftlyConnect" }
                    if (liveRow != null || connectRow != null || requestsOffered) {
                        TvGroup(profile?.sections?.firstOrNull { s -> s.rows.any { it.key == "liveAktiv" || it.key == "swiftlyConnect" } }?.title ?: translated("Funktionen")) {
                            liveRow?.let { row ->
                                val on = (row.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Switch)?.on == true
                                TvToggleRow(row.title, on, Glyph.Tv) {
                                    // The page is read again; the row keeps its identity, so focus stays on it.
                                    profileVm?.let { vm -> runCatching { vm.send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch(row.key, !on)) } }
                                    TvLiveHolder.model?.setEnabled(!on)
                                    app.settings.reloadAll(); app.settings.coreSwitchesTell()
                                    profileTick++
                                }
                            }
                            connectRow?.let { row ->
                                if (liveRow != null) SeparatorLine()
                                TvToggleRow(row.title, app.settings.swiftlyConnect, Glyph.Laptop) { app.connectSet(!app.settings.swiftlyConnect) }
                            }
                            if (requestsOffered) {
                                if (liveRow != null || connectRow != null) SeparatorLine()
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
                            val value = when (area) { Compartment.ServerSync -> row.under ?: link.value; Compartment.Playback -> quality ?: link.value; else -> link.value }
                            TvAreaRow(row.title, area.glyph, value, selected = area == compartment,
                                      modifier = if (area == compartment) Modifier.focusRequester(left) else Modifier,
                                      focusChanged = { if (it) compartment = area }) { runCatching { right.requestFocus() } }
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
                    .focusProperties { enter = tvColumnEntry { if (comingBack[0]) FocusRequester.Default else right } }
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
                        Compartment.Home -> {
                            // tvOS: only while the Live TV tab is there; its switch stands under "Funktionen", the channels here.
                            val liveOn = TvLiveHolder.tabOn
                            if (liveOn) TvGroup(translated("Live TV")) {
                                TvAction(translated("Sender bearbeiten"), Glyph.Tv, modifier = first.then(returning("sender"))) {
                                    openedRow = "sender"
                                    open(Destination("senderbearbeiten", translated("Sender bearbeiten"), "SenderBearbeiten"))
                                }
                            }
                            // Without the Live TV group the first home row is where a step in lands.
                            TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.HOME, open, if (liveOn) Modifier else first, opened, setOpened, reportRow,
                                add = TvHomeAdd(freeLibraries, allGenres, genresDisturbed), enter = { runCatching { right.requestFocus() } }, changed = { profileTick++ })
                        }
                        Compartment.Playback -> {
                            TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.PLAYBACK, open, first, opened, setOpened, reportRow, returning = ::returning, enter = { runCatching { right.requestFocus() } }, changed = { profileTick++ })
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
                        Compartment.Tiles -> TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.TILES, open, first, opened, setOpened, reportRow, enter = { runCatching { right.requestFocus() } }, changed = { profileTick++ },
                            leading = if (tvLookRowShown(app)) { { m: Modifier -> TvLookEntryRow(app, m) } } else null)
                        Compartment.ServerSync -> TvCorePage(app, de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC, open, first, opened, setOpened, reportRow, server, returning = ::returning, enter = { runCatching { right.requestFocus() } }, changed = { profileTick++ })
                        Compartment.Account -> {
                            // The iPad's and Mac's "Konto" page (tvOS `.account`): the accounts as rows (a press switches),
                            // then what can be added, the cold-start question and sign-out. The settings sync stands on
                            // "Server und Abgleich", where the core puts it.
                            val accounts = remember(app.accountSwitch.intValue) { ProfilePickerRule.accounts(app) }
                            val active = accounts.firstOrNull { it.active }
                            val anchor = active ?: accounts.firstOrNull()
                            TvGroup(translated("Konten")) {
                                accounts.forEachIndexed { i, a ->
                                    if (i > 0) SeparatorLine(SettingsLook.markSide + SettingsLook.rowGap)
                                    TvAccountRow(a, if (tvOnServerOf(a, active)) serverRow else a.server, if (a === anchor) first else Modifier) { if (!a.active) app.switchAccount(a.id) }
                                }
                            }
                            // u7-1b: accounts the core could not read: a block of its own, a press signs in again.
                            TvUnreadableAccountRows(app, open)
                            TvGroup(translated("Hinzufügen")) {
                                TvAction(translated("Konto hinzufügen"), Glyph.Plus, navigation = true, modifier = (if (anchor == null) first else Modifier).then(returning("weiteresKonto"))) {
                                    openedRow = "weiteresKonto"; openedAt = app.accountSwitch.intValue
                                    open(Destination("weiteresKonto", translated("Konto hinzufügen"), "WeiteresKonto"))
                                }
                                SeparatorLine()
                                TvAction(translated("Server hinzufügen"), Glyph.Server, navigation = true, modifier = returning("serveraufnahme")) {
                                    openedRow = "serveraufnahme"; openedAt = app.accountSwitch.intValue
                                    open(Destination("serveraufnahme", translated("Server hinzufügen"), "ServerAufnahme"))
                                }
                            }
                            // The way back from "off" in the cold-start picker.
                            TvGroup(null) { AskAtLaunchRow(app) }
                            TvGroup(null) { TvAction(translated("Abmelden"), Glyph.SignOut) { app.signOff() } }
                        }
                        Compartment.Swiftly -> {
                            // Mirrors the "Swiftly" section on tvOS: a TV has no browser, so an address opens as a QR code. Rating opens
                            // the Play Store, which Android TV has.
                            // "Support Swiftly" first: the one row of this section that is always worth a look.
                            val supportShown = app.support.available || app.support.isSupporter
                            TvGroup(translated(compartment.title)) {
                            if (app.support.isSupporter) {
                                TvSupportStatusRow(app)
                                SeparatorLine()
                            }
                            if (supportShown) {
                                TvSupportEntryRow(app, first)
                                SeparatorLine()
                            }
                            de.paulherter.swiftly.share.Share.TvReceiveRow(app)
                            TvAction(translated("Swiftly bewerten"), Glyph.Star, navigation = true, modifier = if (supportShown) Modifier else first) {
                                app.addressOpen(context, app.communityAddress("play"))
                            }
                            SeparatorLine()
                            TvAction(translated("Discord beitreten"), Glyph.Conversation, navigation = true, modifier = returning("discord")) {
                                openedRow = "discord"
                                open(Destination("discord", translated("Discord beitreten"), TV_CODE_PAGE))
                            }
                            SeparatorLine()
                            TvAction(translated("Fehler melden"), Glyph.Beetle, navigation = true, modifier = returning("fehler")) {
                                openedRow = "fehler"
                                open(Destination("fehler", translated("Fehler melden"), TV_CODE_PAGE))
                            }
                            SeparatorLine()
                            // The TV has no share sheet: the log goes out as a QR code (SP-044), like "Share log" on tvOS.
                            TvAction(translated("Protokoll teilen"), Glyph.Document, navigation = true, modifier = returning("protokoll")) {
                                openedRow = "protokoll"
                                open(Destination("protokolllink", translated("Protokoll teilen"), "ProtokollLink"))
                            }
                            SeparatorLine()
                            TvAction(translated("Open-Source-Lizenzen"), Glyph.Book, navigation = true, modifier = returning("lizenzen")) {
                                openedRow = "lizenzen"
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

// MARK: - Rows

/** The version row (tvOS `TVVersionEntry`): a value row like its neighbours, with a heart after the number for supporters. */
@Composable
private fun TvVersionDisplay(app: SwiftlyApplication, version: String) =
    TvDisplay(translated("Version"), version, Glyph.Info, trailing = if (app.support.isSupporter) Glyph.HeartFilled else null)

/** Row without action, a status only. Mirrors `DisplayRow`. Unlike every row beside it not a
 *  button: a status without effect that still accepts focus is a trap on a TV. */
@Composable
private fun TvDisplay(title: String, value: String, glyph: Glyph? = null, modifier: Modifier = Modifier, trailing: Glyph? = null) {
    Row(modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.rowGap)) {
        RowSymbol(glyph, false)
        Text(title, style = SettingsLook.rowText, color = Theme.fontText,
             maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        SettingsValue(value, trailing, enabled = true, focus = false)
    }
}

/** Value and the symbol after it at the right end of a row; on the white focus surface both turn dark, in a locked row both are very quiet. */
@Composable
private fun SettingsValue(value: String, trailing: Glyph?, enabled: Boolean, focus: Boolean) {
    val ink = if (focus) Theme.reason else if (enabled) Theme.fontQuiet else Theme.fontVeryQuiet
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.valueGap)) {
        if (value.isNotEmpty()) Text(value, style = SettingsLook.rowText, color = ink, maxLines = 1)
        if (trailing != null) Symbol(trailing, SettingsLook.rowArrow, color = ink, strength = Strength.Semibold)
    }
}

/** Row that triggers something, with or without value and trailing arrow. Mirrors `SwiftlyRow` on tvOS. `name` is the server's
 *  wording (genre) and does not go through the catalog. `expanded` (a value row) turns the arrow up. `enabled = false` is dimmed
 *  and takes no focus. `navigation` adds the right arrow of a row that opens a page (tvOS `SwiftlyRow(.navigation)`). */
@Composable
internal fun TvAction(title: String = "", glyph: Glyph? = null, name: String? = null, value: String? = null,
                        arrow: Boolean = value != null, expanded: Boolean = false, enabled: Boolean = true,
                        navigation: Boolean = false, modifier: Modifier = Modifier, perform: () -> Unit) {
    TvSettingsRow(modifier, enabled = enabled, spacing = SettingsLook.rowGap, perform = perform) { focus ->
        RowSymbol(glyph, focus)
        Text(name ?: title, style = SettingsLook.rowText, color = if (focus) Theme.reason else if (enabled) Theme.fontText else Theme.fontVeryQuiet,
             maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        val trailing = if (navigation) Glyph.AngleRight else if (!arrow) null else if (expanded) Glyph.AngleUp else Glyph.AngleDown
        if (value != null || trailing != null) SettingsValue(value.orEmpty(), trailing, enabled, focus)
    }
}

/** A row with a value that opens its choice **below it** instead of a sheet (tvOS: `valueRow`). One open at a
 *  time; the choice is the same row shape, indented, with a check on the current one. A choice closes the row and
 *  hands focus back to it. */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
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
        SwiftlyFold(open) {
            // The choices start under the title (symbol column + gap), each with the hairline of a row; the check column is always
            // reserved, so no label moves when the choice changes. Chosen is the title's ink, the others step back.
            Column(Modifier.fillMaxWidth().padding(start = SettingsLook.hairlineStart)
                       // While they fold away the choices take no focus: it would be lost with them.
                       .focusProperties { enter = { if (open) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
                entries.forEach { c ->
                    val isSelected = c.value == selected
                    SeparatorLine()
                    TvSettingsRow(Modifier.semantics { this.selected = isSelected }, spacing = SettingsLook.rowGap,
                                  perform = { select(c.value); setOpened(null); runCatching { header.requestFocus() } }) { focus ->
                        Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
                            if (isSelected) Symbol(Glyph.Checkmark, SettingsLook.choiceCheck, color = if (focus) Theme.reason else Theme.fontText, strength = Strength.Semibold)
                        }
                        Text(c.text, style = SettingsLook.rowText, color = if (focus) Theme.reason else if (isSelected) Theme.fontText else Theme.fontQuiet,
                             maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

/** The drawn switch. Mirrors `SwiftlySwitchGlyph` (tvOS). Not a Material `Switch`: own size, own radius, own motion. Focus sits on
 *  the row, not on the switch. The knob is white in both states, the off track white 16 %, on a focused row dark 18 %, on is the
 *  accent. Locked keeps its position, dimmed. */
@Composable
internal fun TvToggle(an: Boolean, enabled: Boolean = true, focus: Boolean = false) {
    val width = TvSpec.toggleWidth
    val circle = SettingsLook.toggleKnob
    val inset = SettingsLook.toggleInset
    val offset by animateDpAsState(if (an) width - circle - inset else inset, motion(SwiftlyMotion.Role.Select), label = "schalterVersatz")
    // Only switching on/off glides; the focus changes the off track at once (focus never cross-fades a fill).
    val onTrack = if (!enabled) Theme.accent.copy(alpha = TvSpec.toggleTrackOnDisabledOpacity) else Theme.accent
    val offTrack = if (enabled && focus) Theme.reason.copy(alpha = 0.18f) else SwiftlyTokens.Colors.controlSwitchOff.color
    val share by animateFloatAsState(if (an) 1f else 0f, motion(SwiftlyMotion.Role.Select), label = "schalterAn")
    val capsule = androidx.compose.ui.graphics.lerp(offTrack, onTrack, share)
    Box(Modifier.width(width).height(TvSpec.toggleHeight).clip(CircleShape).background(capsule)) {
        Box(Modifier.offset(x = offset, y = inset).size(circle).clip(CircleShape)
                .background(if (enabled) Color.White else Color.White.copy(alpha = TvSpec.toggleKnobDisabledOpacity)))
    }
}

/** Row with a switch on the right. Mirrors `SwiftlyRow(.toggle)`. The whole row is pressed. */
@Composable
internal fun TvToggleRow(title: String, an: Boolean, glyph: Glyph? = null, enabled: Boolean = true, modifier: Modifier = Modifier,
                         /** What the switch does, or why it is dimmed. */
                         under: String? = null, perform: () -> Unit) {
    // The switch is drawn, not a widget: without this the row tells neither a screen reader nor a test whether it is on.
    val state = modifier.semantics { toggleableState = ToggleableState(an); role = Role.Switch }
    TvSettingsRow(state, enabled = enabled, spacing = SettingsLook.rowGap, perform = perform) { focus ->
        RowSymbol(glyph, focus)
        RowTitle(title, under, focus, Modifier.weight(1f), enabled = enabled, lines = 2)
        TvToggle(an, enabled, focus)
    }
}

/** A row's title with the quiet line under it, if it has one. */
@Composable
internal fun RowTitle(title: String, under: String?, focus: Boolean, modifier: Modifier = Modifier, enabled: Boolean = true, lines: Int = 1) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(SettingsLook.underGap)) {
        Text(title, style = SettingsLook.rowText, color = if (focus) Theme.reason else if (enabled) Theme.fontText else Theme.fontVeryQuiet,
             maxLines = lines, overflow = TextOverflow.Ellipsis)
        if (under != null) Text(under, style = TvTheme.small, color = if (focus) Theme.reason else Theme.fontVeryQuiet,
                                maxLines = if (lines == 1) 1 else 8, overflow = TextOverflow.Ellipsis)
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

/** Hairline between rows (tvOS `SwiftlyRow.hairline`): one point along the top edge inside the next row, so it takes no height of its
 *  own and the next row's white focus surface covers it. [start]: under the next row's title; zero where that row has no symbol. */
@Composable
internal fun SeparatorLine(start: Dp = SettingsLook.hairlineStart) {
    Box(Modifier.fillMaxWidth().padding(start = start).height(0.dp).drawBehind {
        drawRect(Theme.line, size = androidx.compose.ui.geometry.Size(size.width, tvDp(1f).toPx()))
    })
}

// MARK: - Account

/** The picture of another account (tvOS `ProfileCharacter`): own address instead of `app.rk`. */
@Composable
internal fun AccountCircle(name: String, image: String?, size: Dp) = de.paulherter.swiftly.ProfileCharacter(name, image, size)

/** Whether [a] is on the server of the account in use: its row names the server's kind and version too (tvOS `accountRow`). */
internal fun tvOnServerOf(a: ProfilePickerRule.Entry, active: ProfilePickerRule.Entry?): Boolean =
    a.active || active != null && a.address.isNotEmpty() && a.address == active.address

/** u7-1b: the notice once, then one focusable row per server the core could not read ("Emby · Neu anmelden nötig"). Nothing without rows. */
@androidx.compose.runtime.Composable
internal fun TvUnreadableAccountRows(app: de.paulherter.swiftly.SwiftlyApplication, open: (de.paulherter.swiftly.Destination) -> Unit) {
    val found = de.paulherter.swiftly.rememberUnreadableAccounts(app) ?: return
    Column(Modifier.padding(horizontal = SettingsLook.groupInset), verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs))) {
        found.notice?.let { Text(it, style = TvTheme.small, color = Theme.fontQuiet) }
        found.rows.forEachIndexed { i, row ->
            val kind = de.paulherter.swiftly.ServerKind.from(row.kind)
            if (i > 0) SeparatorLine()
            TvSettingsRow(spacing = SettingsLook.rowGap, perform = { open(de.paulherter.swiftly.signInAgainDestination(kind, row.address, row.user)) }) { focus ->
                Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
                    androidx.compose.foundation.Image(androidx.compose.ui.res.painterResource(when (kind) {
                        ServerKind.Jellyfin -> R.drawable.brand_jellyfin_icon
                        ServerKind.Plex -> R.drawable.brand_plex
                        ServerKind.Emby -> R.drawable.brand_emby
                    }), null, Modifier.size(TvSpec.rowSymbolColumn))
                }
                RowTitle(kind.displayName, null, focus, Modifier.weight(1f))
                SettingsValue(row.under, Glyph.AngleDown, enabled = true, focus = focus)
            }
        }
    }
}

/** The groups of a settings page on the TV: the core's rows in the order Apple TV places them. */
internal class TvSettingsGroup(val title: String, val rows: List<de.paulherter.swiftly.rustcore.SettingsTreeRow>, val footer: String? = null)

/** Every way into a column of the profile lands on [row], only a page of its own that closes gives the focus back to the row that opened it. */
internal fun tvColumnEntry(row: () -> FocusRequester): androidx.compose.ui.focus.FocusDirection.() -> FocusRequester =
    { if (FocusRemember.givingBack) FocusRequester.Default else row() }

/** Whether the row can hold the focus: a display row cannot, only the server's own (OK asks the server). */
internal fun tvRowTakesFocus(row: de.paulherter.swiftly.rustcore.SettingsTreeRow): Boolean = row.key == "serverInfo" ||
    row.control !is de.paulherter.swiftly.rustcore.SettingsRowControl.Info && row.control !is de.paulherter.swiftly.rustcore.SettingsRowControl.Status &&
    row.control !is de.paulherter.swiftly.rustcore.SettingsRowControl.Meter

/** The place of the row a step into the area lands on: the first one that can hold the focus, -1 without one. A display row must not
 *  use the place up, or OK on an area whose first row is a display (Server und Abgleich) found no row to enter. */
internal fun tvEntryRow(rows: List<de.paulherter.swiftly.rustcore.SettingsTreeRow>): Int = rows.indexOfFirst(::tvRowTakesFocus)

/**
 * Where each row of the core's page stands (tvOS `ProfileView.rows`): on "Startseite" the switches under the rows, then "Nächste Folge", no reset
 * (the genres follow as a group of their own); on "Wiedergabe" the picture with the frame rate, the flow, then the player's own; on "Server und Abgleich" the server with Seerr, the sync, and [advanced] right below. Every
 * other page keeps the core's groups.
 */
internal fun tvSettingsGroups(page: de.paulherter.swiftly.rustcore.SettingsPage, advanced: de.paulherter.swiftly.rustcore.SettingsPage?): List<TvSettingsGroup> {
    val all = page.sections.flatMap { it.rows }
    fun pick(vararg keys: String) = keys.mapNotNull { k -> all.firstOrNull { it.key == k } }
    fun around(key: String) = page.sections.firstOrNull { s -> s.rows.any { it.key == key } }
    return when (page.id) {
        de.paulherter.swiftly.rustcore.PageId.HOME -> listOf(
            TvSettingsGroup(page.title, page.sections.firstOrNull()?.rows.orEmpty() + pick("neuGetrennt", "weiterschauenEineReihe")),
            TvSettingsGroup(around("naechsteWiederschauen")?.title.orEmpty(), pick("naechsteWiederschauen", "naechsteMaxTage")))
        de.paulherter.swiftly.rustcore.PageId.PLAYBACK -> {
            val picture = pick("quality", "tonSprache", "subtitles", "utAussehen", "bildrateAnpassen")
            val flow = pick("naechsteAuto", "introAbspannAuto", "naechsteKnopfAus", "skip")
            val rest = page.sections.lastOrNull()?.rows.orEmpty().filter { it !in picture && it !in flow }
            listOf(picture, flow, rest).mapIndexed { i, rows ->
                val section = page.sections.getOrNull(i)
                TvSettingsGroup(section?.title.orEmpty().ifEmpty { page.title }, rows, section?.footer)
            }
        }
        de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC -> listOf(
            TvSettingsGroup(translated("Server"), pick("serverInfo", "seerr")),
            TvSettingsGroup(around("einstellungenSync")?.title.orEmpty(), pick("einstellungenSync"), around("einstellungenSync")?.footer),
            TvSettingsGroup(advanced?.title.orEmpty(), advanced?.sections.orEmpty().flatMap { it.rows }.filter { it.key == "eigeneHeader" || it.key == "pufferstufe" }))
        else -> page.sections.map { TvSettingsGroup(it.title.ifEmpty { page.title }, it.rows, it.footer) }
    }.filter { it.rows.isNotEmpty() }
}

/** Whether "Verwaltung" stands under the server (tvOS `ProfileView`, `.server`): below the Seerr row and only while Seerr is connected. */
internal fun tvManagementShows(seerrRow: Boolean, connected: Boolean): Boolean = seerrRow && connected

/** How many own headers the row names. The core's page does not know the device's list and always says [none] ("Keine"). */
internal fun ownHeadersShown(count: Int, none: String?): String? = if (count == 0) none else count.toString()

/** The symbol before a settings row: Apple TV's own for four rows, else the one the core names. "Startseite" has none. */
internal fun tvRowGlyph(page: de.paulherter.swiftly.rustcore.PageId, row: de.paulherter.swiftly.rustcore.SettingsTreeRow): Glyph? = when {
    page == de.paulherter.swiftly.rustcore.PageId.HOME -> null
    row.key == "quality" -> Glyph.Gauge
    row.key == "bildrateAnpassen" -> Glyph.Film
    row.key == "pufferstufe" -> Glyph.Wlan
    row.key == "serverInfo" -> Glyph.Server
    else -> row.icon?.let { settingsGlyphs[it] } ?: Glyph.Gear
}

/** The core's symbol names of the TV's settings rows. */
private val settingsGlyphs = mapOf(
    "speaker.wave.2" to Glyph.Speaker, "captions.bubble" to Glyph.Subtitle, "textformat.size" to Glyph.SizeText, "forward.end" to Glyph.SkipOutline,
    "forward" to Glyph.Forward, "eye.slash" to Glyph.EyeSlash, "gobackward" to Glyph.Rewind, "waveform.badge.magnifyingglass" to Glyph.WaveSearch,
    "clock" to Glyph.Clock, "chart.bar" to Glyph.Bar, "bookmark" to Glyph.Bookmark, "eye" to Glyph.EyeOpen, "textformat.abc" to Glyph.TextBlock,
    "textformat" to Glyph.TextOutline, "rectangle.dashed" to Glyph.SquareDashed, "photo" to Glyph.PhotoSolid, "sparkle.magnifyingglass" to Glyph.SparkleSearch,
    "arrow.triangle.2.circlepath" to Glyph.Reload, "key" to Glyph.Keys, "play" to Glyph.PlayOutline, "text.alignleft" to Glyph.TextLeft,
    "calendar" to Glyph.Calendar, "rectangle.stack" to Glyph.Pile, "tv" to Glyph.Tv)

/** What "Startseite" can still add as rows: the libraries and collections not chosen yet, and every genre of the server. */
private class TvHomeAdd(val libraries: List<de.paulherter.swiftly.StartLibraryItem>, val genres: List<String>, val genresDisturbed: Boolean)

/**
 * **One settings page, wording, rows, values and questions from the core's settings tree** (`SettingsVm.page`), laid out with
 * the TV settings rows (groups, switch rows, rows that open their choice below). Writes go to the core as intents; the page
 * is read again after each one. The core decides which rows exist on TV (`showsOn.tv`) and which are greyed (`enabled`,
 * with its reason in `under`, e.g. "Dieser Server hat kein Live TV."). Live TV on/off (`liveAktiv`) also reaches the tab
 * list through the Live model.
 */
@Composable
private fun TvCorePage(app: SwiftlyApplication, rootId: de.paulherter.swiftly.rustcore.PageId, open: (Destination) -> Unit, first: Modifier,
                       opened: String?, setOpened: (String?) -> Unit, report: (String, Float) -> Unit, server: ServerShown? = null, add: TvHomeAdd? = null,
                       /** Marks the row that opened a page of its own, for the way back. */
                       returning: (String) -> Modifier = { Modifier }, enter: () -> Unit = {}, changed: () -> Unit = {},
                       /** A row of the app's own above the first group's rows; it takes the entry focus. */
                       leading: (@Composable (Modifier) -> Unit)? = null) {
    var tick by remember { mutableIntStateOf(0) }
    // The Home row being moved and how far it went (tvOS `HomeRowMoveMode`: idle / moving, Back restores).
    var movingRow by remember { mutableStateOf<String?>(null) }
    var movedBy by remember { mutableIntStateOf(0) }
    val cancelFocus = remember { FocusRequester() }
    var ask by remember { mutableStateOf<Pair<String, de.paulherter.swiftly.rustcore.ConfirmKind>?>(null) }
    val scope = rememberCoroutineScope()
    val vm = rememberTvSettingsVm(app, server?.version, tvPageForEveryServer(rootId)) ?: return
    val live = TvLiveHolder.model?.available == true
    val page = remember(vm, tick, rootId, live) { tvSettingsPage(app, vm, rootId) } ?: return
    val serverPage = rootId == de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC
    val advanced = remember(tick, serverPage) { if (serverPage) tvSettingsPage(app, vm, de.paulherter.swiftly.rustcore.PageId.ADVANCED) else null }
    // **One entry for requests, reports and the server** (core `profileEntry`): below Seerr, opens its page.
    val management by produceState(if (serverPage) ManagementEntry.last(app) else null, app.accountSwitch.intValue, app.seerrConnected.value) {
        if (serverPage) ManagementEntry.follow(app) { value = it }
    }
    // OK on the server's row asks it; the answer comes as the message on top, after twelve seconds at the latest (tvOS `connectionCheck(deadline:)`).
    var checking by remember { mutableStateOf(false) }
    fun check() {
        if (checking) return
        checking = true
        scope.launch {
            try {
                app.message.value = try {
                    kotlinx.coroutines.withTimeoutOrNull(12_000) {
                        reachableLine(app.serverShown())
                    } ?: translated("Der Server hat nicht geantwortet.")
                } catch (x: CancellationException) { throw x } catch (x: Exception) { errorString(app, x) }
            } finally { checking = false }
        }
    }
    fun send(i: de.paulherter.swiftly.rustcore.SettingsIntent) {
        runCatching { vm.send(i) }
        // The core wrote the value into the preference file: the cached settings read it again and the rules in the core
        // (missing episodes, episode image, one Home row) get the stored values, as the phone does after every change.
        app.settings.reloadAll(); app.settings.coreSwitchesTell()
        // The title page asks for its plan with the reported quality, before any film starts.
        app.qualityReport()
        tick++
    }
    // The areas on the left say what is set here ("6 Reihen"): they are read again after every change.
    LaunchedEffect(tick) { if (tick > 0) changed() }
    // Back while a Home row moves puts it back where it was (the system's back reaches no key handler on newer Android TV).
    androidx.activity.compose.BackHandler(enabled = movingRow != null) {
        val row = movingRow
        if (row != null && movedBy != 0) {
            send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.Shift(row, -movedBy)))
            de.paulherter.swiftly.StartOrderStore.version.intValue++
        }
        movingRow = null; movedBy = 0
    }
    // The question opens with focus on "Abbrechen" (the safe answer).
    LaunchedEffect(ask) { if (ask != null) { withFrameNanos { }; withFrameNanos { }; runCatching { cancelFocus.requestFocus() } } }
    // The answered question takes its focused row away: the focus stays in this column instead of falling to the areas on the left.
    fun answered() { ask = null; scope.launch { withFrameNanos { }; withFrameNanos { }; enter() } }
    ask?.let { (title, kind) ->
        TvGroup(title + "?") {
            TvAction(translated("Abbrechen"), modifier = Modifier.focusRequester(cancelFocus)) { answered() }
            SeparatorLine(start = 0.dp)
            TvAction(title) { send(de.paulherter.swiftly.rustcore.SettingsIntent.Confirm(kind, true)); answered() }
        }
    }
    var leadingUsed = false
    var entryFound = false
    tvSettingsGroups(page, advanced).forEach { group ->
        val requestsOff = app.store.rememberValue("anfragenAn") == "0"
        val rows = group.rows.filter { it.showsOn.tv && !(requestsOff && it.key == "seerr") &&
            (it.control !is de.paulherter.swiftly.rustcore.SettingsRowControl.Link || it.key in setOf("utAussehen", "eigeneHeader", "seerr") ||
             add != null && (it.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.page == de.paulherter.swiftly.rustcore.PageId.HOME_ADD_ROW) }
        if (rows.isEmpty()) return@forEach
        val ownRow = leading?.takeIf { !leadingUsed }
        leadingUsed = true
        // The row a step in lands on, decided here and not while a group is drawn: a group drawn again on its own (the management row
        // arrives later) would find the place taken and lose it.
        val entryRow = if (ask != null || entryFound || ownRow != null) -1 else tvEntryRow(rows)
        if (ownRow != null || entryRow >= 0) entryFound = true
        TvGroup(group.title, group.footer) {
            ownRow?.let { it(first); SeparatorLine() }
            rows.forEachIndexed { i, row ->
                val c = row.control
                val focusable = tvRowTakesFocus(row)
                val m = if (i == entryRow) first else Modifier
                val glyph = tvRowGlyph(rootId, row)
                // Display rows, the movable Home rows and "Reihe hinzufügen" stand without a symbol.
                val bare = glyph == null || !focusable || c is de.paulherter.swiftly.rustcore.SettingsRowControl.Reorder ||
                    (add != null && (c as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.page == de.paulherter.swiftly.rustcore.PageId.HOME_ADD_ROW)
                if (i > 0) SeparatorLine(if (bare) 0.dp else SettingsLook.hairlineStart)
                if (row.key == "serverInfo") TvAction(name = row.title, glyph = glyph, value = server?.shownLine ?: "—",
                                                      arrow = false, modifier = m) { check() }
                else when (c) {
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Switch -> {
                        // The player's rows say their second line only where they are dimmed, as the reason.
                        val under = row.under?.takeIf { rootId != de.paulherter.swiftly.rustcore.PageId.PLAYBACK || !row.enabled }
                        TvToggleRow(row.title, c.on, glyph, enabled = row.enabled, modifier = m, under = under) {
                            send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch(row.key, !c.on))
                            if (row.key == "liveAktiv") TvLiveHolder.model?.setEnabled(!c.on)
                            // The running sync keeps its own state: without this, switched on it began only after the next start.
                            if (row.key == "einstellungenSync") app.settingsSync.onSet(!c.on)
                        }
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Choice -> TvValueRow(row.title, glyph, c.shown, opened, setOpened, report,
                        c.options.map { Choice(it.value, it.label) }, c.selected, enabled = row.enabled, modifier = m) {
                        send(de.paulherter.swiftly.rustcore.SettingsIntent.SetChoice(row.key, it))
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Info -> TvDisplay(row.title, c.value)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Status -> TvDisplay(row.title, c.text)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Meter -> TvDisplay(row.title, c.text)
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Link -> if (add != null && c.page == de.paulherter.swiftly.rustcore.PageId.HOME_ADD_ROW) {
                        // Opens its choices in place, as on Apple TV (`ProfileView.rows`), instead of a page of its own.
                        TvValueRow(translated("Reihe hinzufügen"), null, if (add.libraries.isEmpty()) translated("Keins offen") else "", opened, setOpened, report,
                            add.libraries.map { Choice(it.id, it.name) }, "", modifier = m) { id ->
                            add.libraries.firstOrNull { it.id == id }?.let { app.settings.libraryNamed(it.id, it.name); send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.AddLibrary(it.id, it.name, it.collection))) }
                        }
                    } else TvAction(row.title, glyph, value = when (row.key) {
                            "seerr" -> translated(if (app.seerrConnected.value) "Verbunden" else "Nicht verbunden")
                            "eigeneHeader" -> ownHeadersShown(org.json.JSONArray(app.ownHeaders(app.activeServer())).length(), c.value)
                            else -> c.value
                        },
                        arrow = false, navigation = true, modifier = m.then(returning(row.key))) {
                        openedRow = row.key
                        when (row.key) {
                            "utAussehen" -> open(Destination("untertitelaussehen", row.title, "Untertitelaussehen"))
                            "seerr" -> open(Destination("seerr", "Seerr", "Seerr"))
                            else -> open(Destination("eigenkoepfe", row.title, "EigeneKoepfe"))
                        }
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Reorder -> Column {
                        // One ⇅ control per row, as tvOS: the order lives in the same store the phone reads. Each step is
                        // written at once (the core's `Shift`); Back undoes the steps of this move.
                        val e = app.settings
                        val rowFocus = remember { HashMap<String, FocusRequester>() }
                        // A removed row takes the focus with it: it goes to the row that moves up (the last one: the row above),
                        // never to the areas on the left. `enter()` first puts it back into the right column.
                        // The genres stand in a group of their own below and do not move.
                        val items = c.items.filterNot { it.id.startsWith("genre:") }
                        val removed: (Int) -> Unit = { at ->
                            val next = items.getOrNull(at + 1) ?: items.getOrNull(at - 1)
                            tick++
                            scope.launch { withFrameNanos { }; withFrameNanos { }; enter(); runCatching { rowFocus[next?.id]?.requestFocus() } }
                        }
                        items.forEachIndexed { j, item ->
                            val own = rowFocus.getOrPut(item.id) { FocusRequester() }
                            androidx.compose.runtime.key(item.id) {
                            if (j > 0) SeparatorLine(start = 0.dp)
                            val shove: (Int) -> Unit = { step -> send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.Shift(item.id, step))); de.paulherter.swiftly.StartOrderStore.version.intValue++ }
                            val isMoving = movingRow == item.id
                            val resting = movingRow != null && !isMoving
                            val mover: @Composable () -> Unit = {
                                TvMoveButton(isMoving, released = !resting,
                                    press = { if (isMoving) { movingRow = null; movedBy = 0 } else { movingRow = item.id; movedBy = 0 } },
                                    step = { d -> val at = items.indexOfFirst { it.id == item.id }
                                             if (at + d in items.indices) { shove(d); movedBy += d } },
                                    cancel = { if (movedBy != 0) shove(-movedBy); movingRow = null; movedBy = 0 })
                            }
                            when {
                                item.id.startsWith("library:") -> TvLibraryRow(item.title, mover, resting,
                                    remove = { e.startLibraries = e.startLibraries.filter { "library:" + it.id != item.id }; removed(j) }, first = (if (j == 0) m else Modifier).focusRequester(own))
                                else -> TvRailsRow(item.title, item.on, mover, resting,
                                    toggle = { e.startOut = if (item.id in e.startOut) e.startOut - item.id else e.startOut + item.id; tick++ }, first = (if (j == 0) m else Modifier).focusRequester(own))
                            }
                            }
                        }
                    }
                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Action -> {
                        val kindAsk = c.confirm
                        TvAction(row.title, glyph, value = c.value, arrow = false, enabled = row.enabled, modifier = m) {
                            if (kindAsk != null) ask = row.title to kindAsk else send(de.paulherter.swiftly.rustcore.SettingsIntent.Action(row.key))
                        }
                    }
                    else -> Unit
                }
            }
            if (group.rows.any { it.key == "serverInfo" } && tvManagementShows(rows.any { it.key == "seerr" }, app.seerrConnected.value)) management?.let { entry ->
                SeparatorLine()
                val admin = entry.kind == de.paulherter.swiftly.rustcore.ProfileEntryKind.ADMIN
                TvAction(name = entry.title, glyph = if (admin) Glyph.Gauge else Glyph.LoadCircle, value = if (admin) ManagementEntry.mark(entry).takeIf { it > 0 }?.toString() else null,
                         arrow = false, navigation = true, modifier = returning("verwaltung")) { openedRow = "verwaltung"; open(ManagementEntry.destination) }
            }
        }
    }
    if (add != null) TvGenreGroup(app, add, opened, setOpened, report, enter, removed = { tick++ },
        append = { g -> send(de.paulherter.swiftly.rustcore.SettingsIntent.Home(de.paulherter.swiftly.rustcore.SettingsHomeEdit.AddGenre(g))) })
}

/** "Genres" on "Startseite" (tvOS): the chosen ones, a press removes one, then the row that adds one. */
@Composable
private fun TvGenreGroup(app: SwiftlyApplication, add: TvHomeAdd, opened: String?, setOpened: (String?) -> Unit, report: (String, Float) -> Unit,
                         enter: () -> Unit, removed: () -> Unit, append: (String) -> Unit) {
    val chosen = app.settings.startGenres.filter { it.isNotBlank() }
    val free = add.genres.filter { it !in chosen }
    val scope = rememberCoroutineScope()
    val spots = remember { HashMap<String, FocusRequester>() }
    val adds = remember { FocusRequester() }
    TvGroup(translated("Genres")) {
        chosen.forEachIndexed { i, name -> androidx.compose.runtime.key(name) {
            TvAction(name = name, value = translated("Entfernen"), arrow = false, modifier = Modifier.focusRequester(spots.getOrPut(name) { FocusRequester() })) {
                // The removed row takes the focus with it: it goes to the row that moves up, never to the areas on the left.
                val next = chosen.getOrNull(i + 1)
                app.settings.startGenres = app.settings.startGenres - name
                removed()
                scope.launch { withFrameNanos { }; withFrameNanos { }; enter(); runCatching { (next?.let { spots[it] } ?: adds).requestFocus() } }
            }
            SeparatorLine(start = 0.dp)
        } }
        TvValueRow(translated("Genre hinzufügen"), null,
            if (add.genresDisturbed && add.genres.isEmpty()) translated("Server ist abgetaucht") else if (free.isEmpty()) translated("Keins offen") else "",
            opened, setOpened, report, free.map { Choice(it, it) }, "", modifier = Modifier.focusRequester(adds), select = append)
    }
}

// MARK: - The core's settings pages

/**
 * Whether a page's values hold for every server. The film's start reads the quality without a server (`Settings.alwaysDirectPlay`,
 * `bitratesLimit`) and the player's menu writes it so: kept per server, a choice here was shown and never used (F-559). The phone's
 * page does the same. The Home rows and the hidden libraries stay per server.
 */
internal fun tvPageForEveryServer(page: de.paulherter.swiftly.rustcore.PageId) = page == de.paulherter.swiftly.rustcore.PageId.PLAYBACK

internal fun tvSettingsFacts(server: String?, everyServer: Boolean, serverName: String?, serverVersion: String?, converts: Boolean, seerrOn: Boolean,
                             watchers: Boolean, accountNext: Boolean?, requestsOn: Boolean = true) =
    de.paulherter.swiftly.rustcore.SettingsFacts(
        platform = de.paulherter.swiftly.rustcore.SettingsPlatform.TV, seerr = requestsOn, settingsSync = true, downloads = false,
        server = if (everyServer) "" else server.orEmpty().lowercase().trimEnd('/'),
        serverName = serverName, serverVersion = serverVersion, canConvert = converts, watchersPlugin = watchers, landscapeLockPossible = false,
        seerrConnected = seerrOn, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
        accountNextAuto = accountNext, libraries = emptyList())

/** The settings view model of the TV (`SettingsVm` over the shared preference file), one per profile page visit. */
@Composable
private fun rememberTvSettingsVm(app: SwiftlyApplication, serverVersion: String?, everyServer: Boolean = false): de.paulherter.swiftly.rustcore.SettingsVm? {
    val seerrOn = app.seerrConnected.value
    val requestsOn = app.requestsOffered()
    // Whether this account may have video converted: without it the quality choice has only "Original".
    val converts = app.settings.convertAllowed
    // "Gesehen von" is a row only where the server has the plugin; "Nächste Folge automatisch" shows the account's own choice until one is made here.
    val watchers = app.settings.watchersPlugin == "1"
    val accountNext = app.settings.nextAutomaticOfAccount
    return remember(serverVersion, seerrOn, requestsOn, converts, everyServer, watchers, accountNext) {
        runCatching {
            val facts = tvSettingsFacts(app.activeServer(), everyServer, app.serverName.value, serverVersion, converts, seerrOn, watchers, accountNext, requestsOn)
            app.rk.core().settingsVmNative(app.store.forCore(), de.paulherter.swiftly.shared.Texts.language, facts).also { vm ->
                // The names the Home page resolved: the store keeps only ids, and a chosen library without a name is no row in the list.
                vm.setStartLibraries(tvStartLibraries(app))
            }
        }.getOrNull()
    }
}

/** The libraries and collections chosen as Home rows, as the core's settings model takes them. */
private fun tvStartLibraries(app: SwiftlyApplication): List<de.paulherter.swiftly.rustcore.HomeLibraryChoice> =
    app.settings.startLibraries.map { de.paulherter.swiftly.rustcore.HomeLibraryChoice(it.id, it.name, it.collection) }

/** What the core's profile page says beside "Wiedergabe". */
internal fun tvPlaybackValue(profile: de.paulherter.swiftly.rustcore.SettingsPage): String? = profile.sections.flatMap { it.rows }
    .firstNotNullOfOrNull { row -> (row.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.takeIf { it.page == de.paulherter.swiftly.rustcore.PageId.PLAYBACK }?.value }

/** One page of the core's settings tree for the TV, with the profile in the iPad's grouping (`newLayout`). */
private fun tvSettingsPage(app: SwiftlyApplication, vm: de.paulherter.swiftly.rustcore.SettingsVm,
                           id: de.paulherter.swiftly.rustcore.PageId): de.paulherter.swiftly.rustcore.SettingsPage? = runCatching {
    val kind = when (app.kind()) { "plex" -> de.paulherter.swiftly.rustcore.ServerKind.PLEX; "emby" -> de.paulherter.swiftly.rustcore.ServerKind.EMBY; else -> de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN }
    val input = app.rk.core().settingsTreeInputNow(de.paulherter.swiftly.rustcore.SettingsAppFactsNow(
        kind = kind, liveTv = TvLiveHolder.model?.available == true, look = de.paulherter.swiftly.rustcore.LookCardPart.NoLook, accountName = app.username(),
        isAdministrator = false, hub = null, downloadsRunning = 0u, version = de.paulherter.swiftly.BuildConfig.VERSION_NAME, supporter = false,
        // Plex keeps settings only in Apple's cloud, which Android has not: the core then leaves the sync row out, as on the phone.
        cloudAvailable = false,
        addable = de.paulherter.swiftly.rustcore.SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null, diskTotalBytes = 0L,
        newLayout = true, severalServers = false),
        de.paulherter.swiftly.shared.Texts.language)
    vm.page(id, input)
}.getOrNull()

// MARK: - Left column rows

/** An entry of the left column (tvOS `areaRow`: `SwiftlyRow(.navigation)`): symbol, name, the value the core gives, a chevron.
 *  The open area carries the selected surface (`surfaceSelected`); focus is the white surface. */
@Composable
private fun TvAreaRow(title: String, glyph: Glyph, value: String?, selected: Boolean, modifier: Modifier = Modifier,
                      focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    SelectedRow(selected, modifier) {
        TvSettingsRow(Modifier, focusChanged = focusChanged, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            RowSymbol(glyph, focus)
            // The name is measured first; the value takes what is left and gives way.
            Text(title, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val ink = if (focus) Theme.reason else Theme.fontQuiet
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.valueGap)) {
                Text(value.orEmpty(), style = SettingsLook.rowText, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     textAlign = androidx.compose.ui.text.style.TextAlign.End, modifier = Modifier.weight(1f))
                Symbol(Glyph.AngleRight, SettingsLook.rowArrow, color = ink, strength = Strength.Semibold)
            }
        }
    }
}

/** The surface of the open area, in the shape of the row's focus surface. */
@Composable
private fun SelectedRow(selected: Boolean, modifier: Modifier, row: @Composable () -> Unit) {
    Box(modifier.semantics { this.selected = selected }) {
        if (selected) Box(Modifier.matchParentSize()
            .layout { m, c -> val p = m.measure(c.copy(minWidth = c.maxWidth + (TvSpec.rowInset * 2).roundToPx(), maxWidth = c.maxWidth + (TvSpec.rowInset * 2).roundToPx())); layout(c.maxWidth, p.height) { p.place(-TvSpec.rowInset.roundToPx(), 0) } }
            .clip(smoothRoundedShape(TvTheme.cornerRow)).background(Color.White.copy(alpha = SwiftlyTvLook.coverGlass)))
        row()
    }
}

/** The account as the iPad's card (tvOS `accountCard`): picture, name, server; a press opens "Konto" on the right. */
@Composable
private fun TvAccountCard(app: SwiftlyApplication, serverRow: String, selected: Boolean, modifier: Modifier = Modifier,
                          focusChanged: (Boolean) -> Unit, perform: () -> Unit) {
    SelectedRow(selected, modifier) {
        TvSettingsRow(Modifier, focusChanged = focusChanged, spacing = SettingsLook.rowGap, perform = perform) { focus ->
            // The picture is larger than its place and hangs over it on every side, as on tvOS.
            Box(Modifier.size(SettingsLook.markSide).wrapContentSize(unbounded = true)) {
                Box {
                    ProfileImage(app, SettingsLook.accountAvatar)
                    SupporterAvatarHeart(app, SettingsLook.accountAvatar)
                }
            }
            // Server data, not catalog text.
            RowTitle(app.username(), serverRow, focus, Modifier.weight(1f))
            Symbol(Glyph.AngleRight, SettingsLook.rowArrow, color = if (focus) Theme.reason else Theme.fontQuiet, strength = Strength.Semibold)
        }
    }
}

/** The iPad's card under the account (tvOS `supportCard`): "Swiftly unterstützen · Looks als Dankeschön", for a supporter
 *  "Dein Look" with the look's name. Opens the TV's support page. A build that sells nothing leads to the looks instead. */
@Composable
private fun TvSupportCard(app: SwiftlyApplication) {
    val supporter = app.support.isSupporter
    val asks = app.support.keyEntry == null
    val look = app.looks.info(app.looks.palette.value.look)
    // Where nothing is sold, a chosen look (the gift) is named like a supporter's.
    val worn = supporter || (!asks && look.id != "original")
    TvSettingsRow(Modifier.semantics(mergeDescendants = true) { role = Role.Button }, spacing = SettingsLook.rowGap,
                  perform = { if (asks || supporter) tvSupportOpen(app) else tvLooksOpen(app) }) { focus ->
        TvSupportMark(app)
        RowTitle(translated(if (worn) "Dein Look" else if (asks) "Swiftly unterstützen" else "Wähl deinen Look"),
                 if (worn) look.name else if (asks) translated("Looks als Dankeschön") else null,
                 focus, Modifier.weight(1f))
        Symbol(Glyph.AngleRight, SettingsLook.rowArrow, color = if (focus) Theme.reason else Theme.fontQuiet, strength = Strength.Semibold)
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

/** One account of the "Konto" page (tvOS `accountRow`): picture, name, server (the active one's with its kind and version); the active one
 *  carries the tick before the chevron. */
@Composable
private fun TvAccountRow(a: ProfilePickerRule.Entry, under: String, modifier: Modifier, perform: () -> Unit) {
    TvSettingsRow(modifier, spacing = SettingsLook.rowGap, perform = perform) { focus ->
        AccountCircle(a.name, a.image, SettingsLook.markSide)
        // Server data, not catalog text.
        RowTitle(a.name, under, focus, Modifier.weight(1f))
        val ink = if (focus) Theme.reason else Theme.fontQuiet
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.valueGap)) {
            if (a.active) Symbol(Glyph.Checkmark, SettingsLook.rowArrow, color = ink, strength = Strength.Semibold)
            Symbol(Glyph.AngleRight, SettingsLook.rowArrow, color = ink, strength = Strength.Semibold)
        }
    }
}
