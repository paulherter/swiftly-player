package de.paulherter.swiftly

import de.paulherter.swiftly.design.SwiftlyTokens
import kotlinx.coroutines.delay
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.semantics.selected
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray

/** The connected server ([serverShown]); `null` until an answer is there. */
@Composable
private fun rememberServerInfo(app: SwiftlyApplication): State<ServerShown?> {
    val inquiry = remember { mutableStateOf<ServerShown?>(null) }
    LaunchedEffect(Unit) {
        try {
            inquiry.value = app.serverShown()
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    return inquiry
}

/**
 * Mirrors `ProfileView.newOrder` in Shared (element 10), in its order: unreadable accounts, the account card, the look card,
 * "Funktionen", "Einstellungen", the management entry, the one "Hilfe" row, the version.
 *
 * A page of its own instead of a menu: a menu on a 34-point icon felt foreign, and everything in
 * it led elsewhere anyway. Sign out does not ask, as on iOS.
 *
 * The iOS structure of "Funktionen" comes from the core's profile tree (`PageId.PROFILE`, `newLayout`), but the Android facts the tree
 * needs (Live TV offered, downloads) are not fed to the core yet, so the group is mirrored by hand.
 */
@Composable
fun ProfilePage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    if (LocalWide.current && !LocalPadColumn.current) { PadProfile(app, open); return }
    val server by rememberServerInfo(app)
    val e = app.settings
    // If the page opens in the middle of an account switch, it finishes immediately: new account
    // active, profile picture in place (`AccountSwitchTransition.complete`).
    LaunchedEffect(Unit) { AccountSwitchTransition.complete() }
    val (lookEntry, looksRow) = if (app.isTv) "none" to false else app.looks.profileEntry()
    Box(Modifier.fillMaxSize()) {
    // The look's glow behind the page, as on the iPhone (its profile is a `TabPage`); not in the wide window's split profile.
    SettingPage(translated("Profil"), back, behind = if (LocalPadColumn.current || app.isTv) null else ({ scrolled ->
        de.paulherter.swiftly.support.LookHomeGlow(app, Modifier.align(Alignment.TopCenter)) { minOf(scrolled(), 300f) }
    })) {
        // The split profile's list stands a little lower under its title than the settings pages beside it.
        if (LocalPadColumn.current) Spacer(Modifier.height(PadProfileListGap))
        // u7-1b: accounts the core could not read: the sentence once, a greyed row per server, a tap signs in again.
        UnreadableAccountsRows(app, open)
        // Live TV took the Downloads tab's slot on the narrow bar: the list opens from a row under the account card, with the running count.
        var liveStore by remember { mutableStateOf<LiveStore?>(null) }
        LaunchedEffect(app.accountId()) { liveStore = withContext(Dispatchers.Default) { LiveStore.shared(app) } }
        val liveHere = liveStore?.available == true
        // The row, its rule and its value come from the core's profile (`downloadsListe`): Live TV on, Downloads on, on the phone
        // and in the tablet's profile column; the running count comes as the line under the title, the stored size as the value.
        val entries = app.downloads.entries.value
        val running = entries.count { it.state == "laedt" || it.state == "wartet" }
        val wide = LocalWide.current
        val listRow = if (app.isTv) null else remember(liveHere, e.liveActive, e.downloadsAn, running, entries.size, wide) {
            coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.PROFILE, e.convertAllowed, liveTv = liveHere, downloads = true,
                             downloadsRunning = running, newLayout = true, tablet = wide,
                             storedDownloads = entries.size, storedBytes = entries.sumOf { it.bytes })
                ?.second?.sections?.flatMap { it.rows }?.firstOrNull { it.key == "downloadsListe" }
        }
        // The account card first (iPhone 1.1: the account is the subject of the page).
        AccountCardCompact(app, server, open)
        // Right under it, as the core orders the profile.
        if (listRow != null) {
            Spacer(Modifier.height(Theme.cardGap))
            CardView {
                // One value at the right edge, as the iOS row: the running count while something loads, else the stored size.
                ValueRow(Glyph.LoadCircle, listRow.title, value = listRow.under ?: (listRow.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.value,
                         chevron = true, shows = "Downloadliste") {
                    open(Destination("downloadliste", translated("Downloads"), "Downloadliste"))
                }
            }
        }
        // **The compact look card** (iOS `newLook`): "Dein Look" with the look's name for a supporter, "Swiftly unterstützen" with
        // "Looks als Dankeschön" for everyone else; one row, one chevron. A build that sells nothing leads to the looks instead.
        if (!app.isTv) {
            val supporter = app.support.isSupporter
            Spacer(Modifier.height(Theme.cardGap))
            CardView {
                    // Without support the row every app shows: the fan of icons, two lines, the way on (`SwiftlySupportRow`).
                    if (app.support.keyEntry == null && !supporter) de.paulherter.swiftly.design.parts.SwiftlySupportRow(
                        translated("Swiftly unterstützen"), de.paulherter.swiftly.share.Share.ended(app).takeIf { app.support.byCode } ?: translated("Looks als Dankeschön"),
                        remember { de.paulherter.swiftly.support.SupportLooks.fan(app.looks) }, de.paulherter.swiftly.support.AppLook.glyph(Glyph.AngleRight, Strength.Semibold), 13f,
                        Modifier.pressRow { de.paulherter.swiftly.support.supportSheetShow(app) })
                    else {
                    // The phone's margin in every window (iOS `margin(wide: false)`), and iOS's `ViewThatFits` order: the looks beside
                    // one line per word; without the looks when they leave too little room; only then the words wrap.
                    val look = app.looks.info(app.looks.palette.value.look)
                    // Where nothing is sold, a chosen look (the gift) is named like a supporter's; the offer is for the original only.
                    val worn = supporter || look.id != "original"
                    val title = translated(if (worn) "Dein Look" else "Wähl deinen Look")
                    val note = if (worn) look.name else null
                    // A supporter's row names the look (17 semibold) under the small "Dein Look"; without one the offer is the big line.
                    val titleStyle = if (worn) Theme.footnote else Theme.categoryLarge
                    val noteStyle = if (worn) Theme.categoryLarge else Theme.footnote
                    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
                    val md = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.md.dp
                    BoxWithConstraints(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow {
                                de.paulherter.swiftly.support.openLooksOnHome(app)
                            }
                            .padding(horizontal = Theme.edgeNarrow, vertical = Theme.rowPadV), contentAlignment = Alignment.CenterStart) {
                        val density = androidx.compose.ui.platform.LocalDensity.current
                        val words = with(density) {
                            maxOf(measurer.measure(title, titleStyle, maxLines = 1, softWrap = false).size.width,
                                  note?.let { measurer.measure(it, noteStyle, maxLines = 1, softWrap = false).size.width } ?: 0).toDp()
                        }
                        val stack = if (worn) 44.dp else (de.paulherter.swiftly.design.parts.SwiftlyLookMetric.stackMiddle + 2 * de.paulherter.swiftly.design.parts.SwiftlyLookMetric.stackSide
                                     - 2 * de.paulherter.swiftly.design.parts.SwiftlyLookMetric.stackOverlap).dp
                        val room = maxWidth - 13.dp - md
                        val withLooks = words + md + stack <= room
                        val lines = if (withLooks || words <= room) 1 else 3
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(md)) {
                            if (withLooks && worn) de.paulherter.swiftly.support.LookTileView(app.looks.tileIcon(look), 44.dp)
                                else if (withLooks) de.paulherter.swiftly.design.parts.SwiftlyLookStack(listOf("LookSunset", "Standard", "LookNeonNight").map { name ->
                                { m: Modifier -> de.paulherter.swiftly.support.AppLook.picture(de.paulherter.swiftly.support.AppIcons.forAlias(name))(m) }
                            })
                            Column(Modifier.weight(1f)) {
                                Text(title, style = titleStyle, color = if (worn) Theme.fontQuiet else Theme.font, maxLines = lines, overflow = TextOverflow.Ellipsis)
                                if (note != null) Text(note, style = noteStyle, color = if (worn) Theme.font else Theme.fontQuiet, maxLines = lines, overflow = TextOverflow.Ellipsis)
                            }
                            Symbol(Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
                        }
                    }
                    }
                    // The devices that share a support stand under its look, in the same card: both belong to being a supporter.
                    if (supporter) de.paulherter.swiftly.share.Share.DevicesRow(app, open)
            }
        }
        de.paulherter.swiftly.share.Share.ReceiveCard(app, open)
        // **Funktionen:** where an area is switched on or off (the core's group, `features_section`).
        SettingGroup(translated("Funktionen")) {
            // The order is the core's `FEATURES_ORDER`: Downloads, Live TV, Swiftly Connect, then the requests.
            if (!app.isTv) {
                val downloads = app.downloads
                ChoiceRow(Glyph.LoadCircle, translated("Downloads"), null, e.downloadsAn) { an ->
                    val count = downloads.entries.value.size
                    // Turning it off with titles on the device asks instead of deleting silently.
                    if (!an && count > 0) {
                        app.sheet.value = SheetRequest(translated("%lld Titel bleiben auf dem Gerät", count) + " · " + downloadsStoredSize(app),
                            listOf(Choice("behalten", translated("Behalten")), Choice("weg", translated("Alles entfernen"))), null,
                            mapOf("behalten" to Glyph.TrayArrowDown, "weg" to Glyph.Papierkorb), cautionary = setOf("weg")) { choice ->
                            if (choice == "weg") downloads.allRemove()
                            e.downloadsAn = false
                        }
                    } else e.downloadsAn = an
                }
            }
            // No dead switch: a server without Live TV has no row.
            // iOS ProfileGroups.swift:50 `symbol: "tv"` -> IconMap.swift:162 "icon.television" (TV with antenna) = Glyph.Tv.
            if (liveHere) ChoiceRow(Glyph.Tv, translated("Live TV (Beta)"), null, e.liveActive) { on -> e.liveActive = on; liveStore?.setEnabled(on) }
            // Swiftly Connect belongs to the server, and only one that knows the other devices offers it.
            if (app.connectOffered) ChoiceRow(Glyph.Laptop, "Swiftly Connect", null, e.swiftlyConnect) { on -> app.connectSet(on) }
            if (!app.isTv) {
                // iOS `ProfileGroups.features`: the Requests area switch, there when the server offers requests (key `anfragenAn`, on by default).
                if (app.requestsOffered()) {
                    var requestsArea by remember { mutableStateOf(app.store.rememberValue("anfragenAn") != "0") }
                    ChoiceRow(Glyph.SparkleSearch, translated("Anfragen (Bereich)"), null, requestsArea) { on ->
                        requestsArea = on; app.store.remember("anfragenAn", if (on) "1" else "0")
                    }
                }
            }
        }
        // **Einstellungen:** the pages with their value on the right.
        SettingGroup(translated("Einstellungen")) {
            // The core counts the rows that are on, the chosen genres among them, as on every system (iOS `profileLinkValue("startseite")`).
            // It counts from the store; these make it count again when a row is switched beside it.
            val live = liveHere && e.liveActive
            val rails = remember(live, app.accountSwitch.intValue, app.seerrConnected.value, StartOrderStore.version.intValue, e.startOut, e.startGenres,
                e.startLibraries, e.startLive, e.newAccessDisconnected) { homeRowsValue(app, live) }
            ValueRow(Glyph.House, translated("Startseite"), value = rails, chevron = true, shows = "Darstellung") {
                open(Destination("darstellung", translated("Startseite"), "Darstellung"))
            }
            // The value on the right comes from the core's profile page, like iOS `profileLinkValue("wiedergabe")`.
            val playValue = remember(e.convertAllowed) {
                coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.PROFILE, e.convertAllowed)?.second?.sections?.flatMap { it.rows }
                    ?.firstOrNull { it.key == "wiedergabe" }?.control.let { (it as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.value }
            }
            ValueRow(Glyph.PlayOutline, translated("Wiedergabe"), value = playValue, chevron = true, shows = "Wiedergabeeinstellungen") {
                open(Destination("wiedergabe", translated("Wiedergabe"), "Wiedergabeeinstellungen"))
            }
            ValueRow(Glyph.Grid, translated("Aussehen"), chevron = true, shows = "Aussehen") {
                open(Destination("aussehen", translated("Aussehen"), "Aussehen"))
            }
            // A plain way to the looks while a gift can be picked up and nothing above leads there.
            if (!app.isTv) {
                ValueRow(Glyph.Palette, translated("Looks"), value = app.looks.info(app.looks.palette.value.look).name, chevron = true) {
                    de.paulherter.swiftly.support.openLooksOnHome(app)
                }
            }
            // iOS `newSettings`: with Downloads switched on, a row to their settings page with the size stored.
            if (!app.isTv && e.downloadsAn) {
                ValueRow(Glyph.LoadCircle, translated("Downloads"), value = downloadsStoredSize(app), chevron = true, shows = "Downloadeinstellungen") {
                    open(Destination("downloadeinstellungen", translated("Downloads"), "Downloadeinstellungen"))
                }
            }
            ValueRow(Glyph.Server, translated("Server und Abgleich"), value = app.serverName.value, chevron = true, shows = "Einstellungen") {
                open(Destination("einstellungen", translated("Allgemein"), "Einstellungen"))
            }
            PicturesRow()
        }
        // **One entry for requests, reports and the server**: the core decides which one (or none), as on iPhone.
        val management by produceState(ManagementEntry.last(app), app.accountSwitch.intValue, app.seerrConnected.value) {
            ManagementEntry.follow(app) { value = it }
        }
        management?.let { entry ->
            Spacer(Modifier.height(Theme.cardGap))
            CardView {
                ProfileRow(if (entry.kind == de.paulherter.swiftly.rustcore.ProfileEntryKind.ADMIN) Glyph.Gauge else Glyph.LoadCircle,
                           entry.title, entry.under, count = ManagementEntry.mark(entry), shows = "Verwaltung") { open(ManagementEntry.destination) }
            }
        }
        // A normal row in a group like the others (the loose row looked random).
        SettingGroup("") {
            // A build that sells nothing: the plain way to the field for a key somebody already has.
            app.support.keyEntry?.let { title ->
                ProfileRow(Glyph.Keys, title) {
                    if (app.support.isSupporter) de.paulherter.swiftly.support.supportThanksShow(app, open)
                    else de.paulherter.swiftly.support.supportSheetShow(app)
                }
            }
            val helpTitle = translated("Hilfe")
            ProfileRow(Glyph.LifeBuoy, helpTitle, shows = "Hilfe") { open(Destination("hilfe", helpTitle, "Hilfe")) }
        }
        // White at 30 percent is 2.67:1 and not allowed for text. Supporters see the heart next to it.
        de.paulherter.swiftly.support.VersionLine(app, SwiftlyApplication.VersionRow,
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 28.dp))
    }
    }
}

/**
 * Mirrors `HilfeView`: "Problem" and "Swiftly", every row leading on with its chevron. "Fehler melden" opens its own page with the two ways
 * (GitHub, the log), "Was ist neu" shows the shipped entry of this version.
 */
@Composable
internal fun HelpPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val version = BuildConfig.VERSION_NAME
    SettingPage(translated("Hilfe"), back, trimFirstGroup = true) {
        // Rate, Discord: the URLs come from the package. A Play listing entry instead of the in-app prompt: that one
        // appears by itself after the third title, and a row that triggers it often showed nothing in closed testing, because
        // Google throttles the prompt and does not report whether it appeared.
        SettingGroup(translated("Problem")) {
            ProfileRow(Glyph.Beetle, translated("Fehler melden")) { open(Destination("fehler", translated("Fehler melden"), "Fehler")) }
            ProfileRow(Glyph.Conversation, translated("Discord beitreten")) { app.addressOpen(context, app.communityAddress("discord")) }
        }
        SettingGroup(translated("Swiftly")) {
            ValueRow(Glyph.Funkeln, translated("Was ist neu"), value = version, chevron = true) {
                app.looks.whatsNewEntry(context, version)?.let { de.paulherter.swiftly.support.whatsNewShow(app, it) }
            }
            ProfileRow(Glyph.Star, translated("Swiftly bewerten")) { app.addressOpen(context, app.communityAddress("play")) }
            ProfileRow(Glyph.Book, translated("Open-Source-Lizenzen")) {
                open(Destination("lizenzen", translated("Open-Source-Lizenzen"), "Lizenzen"))
            }
        }
    }
}

/** Mirrors `ReportView`: the report on GitHub, or only the log file. */
@Composable
internal fun ReportPage(app: SwiftlyApplication, back: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    SettingPage(translated("Fehler melden"), back, trimFirstGroup = true) {
        SettingGroup("", emptyLine = true) {
            ProfileRow(Glyph.Beetle, translated("Auf GitHub melden"), translated("Mit deiner App-Version")) {
                app.addressOpen(context, app.communityAddress("fehler"))
            }
            ProfileRow(Glyph.Document, translated("Protokoll teilen"), translated("Die letzte Stunde, ohne Zugangsdaten")) {
                LogFile.distribute(context)
            }
        }
    }
}

/** Mirrors `QuickConnectView`: authorize another device's code. */
@Composable
fun QuickConnectPage(app: SwiftlyApplication, back: () -> Unit) {
    var code by remember { mutableStateOf("") }
    var running by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf<String?>(null) }
    var succeeded by remember { mutableStateOf(false) }
    val run = rememberCoroutineScope()
    val field = remember { FocusRequester() }
    LaunchedEffect(Unit) { delay(420); runCatching { field.requestFocus() } }
    fun share() {
        running = true
        message = null
        run.launch {
            val reason = withContext(Dispatchers.IO) { app.rk.quickConnectShare(code).await() }
            succeeded = reason.isEmpty()
            message = if (succeeded) translated("Freigegeben. Das andere Gerät ist gleich angemeldet.") else errorString(reason)
            running = false
            if (succeeded) { delay(2000); back() }
        }
    }
    // The form frame of every other form page: the button stands at the bottom, above the keyboard (iOS `Subpage(form:dock:)`).
    Subpage(app, form = translated("Quick Connect"), back = back, dock = {
        de.paulherter.swiftly.shared.PrimaryButton(translated(if (running) "Moment…" else "Freigeben"), released = !running && code.length >= 4) { share() }
    }) {
        Text(translated("Auf dem anderen Gerät steht ein sechsstelliger Code. Gib ihn hier ein, dann meldet es sich mit deinem Konto an."),
             style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet, modifier = Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.railTitle.dp))
        // One centred style for field and placeholder: number and "000000" stand in the same place.
        val digits = Theme.titleLarge.copy(letterSpacing = 0.sp, fontFeatureSettings = "tnum", textAlign = TextAlign.Center)
        BasicTextField(value = code, onValueChange = { code = it.filter(Char::isDigit).take(6) }, singleLine = true,
            textStyle = digits.copy(color = Theme.font), cursorBrush = SolidColor(Theme.accent),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
            modifier = Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.xl.dp).clip(smoothRoundedShape(Theme.cornerField)).background(Theme.area)
                .padding(vertical = SwiftlyTokens.Spacing.lg.dp).focusRequester(field),
            decorationBox = { inputField ->
                Box(contentAlignment = Alignment.Center) {
                    if (code.isEmpty()) Text("000000", style = digits, color = Theme.fontVeryQuiet, modifier = Modifier.fillMaxWidth())
                    inputField()
                }
            })
        message?.let { Text(it, style = Theme.tile, color = if (succeeded) Theme.accent else Theme.error,
                            modifier = Modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.md.dp)) }
    }
}

/**
 * Mirrors `PlaybackSettingsView`: the rows, wording, second lines, options and validation come from the core's tree page
 * "Wiedergabe" (`SettingsVm.page(PageId.PLAYBACK)`), as on iPhone, Mac and Apple TV; symbols and layout stay here. A choice opens
 * the sheet with the core's options; every write goes to the core as an intent and the page is read again. The rows without a
 * counterpart in the tree (5.1, pass-through, Dolby Vision 7) stand below under "Erweitert", as on Android TV; the buffer stands with
 * the core's "Erweitert" rows on "Server und Abgleich".
 */
@Composable
fun PlaybackSettingsPage(app: SwiftlyApplication, back: () -> Unit, open: (Destination) -> Unit = {}) {
    val e = app.settings
    var tick by remember { mutableIntStateOf(0) }
    val core = remember(tick, e.convertAllowed, e.nextAutomaticOfAccount) { coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.PLAYBACK, e.convertAllowed) } ?: return
    val (vm, page) = core
    fun rowOf(key: String) = page.sections.flatMap { it.rows }.firstOrNull { it.key == key }
    fun send(i: de.paulherter.swiftly.rustcore.SettingsIntent) {
        runCatching { vm.send(i) }; e.reloadAll(); app.qualityReport(); tick++
    }
    val glyphs = mapOf("quality" to Glyph.Gauge, "tonSprache" to Glyph.Speaker, "subtitles" to Glyph.Subtitle, "utAussehen" to Glyph.SizeText,
        "naechsteAuto" to Glyph.Skip, "naechsteKnopfAus" to Glyph.EyeSlash, "introAbspannAuto" to Glyph.Forward, "skip" to Glyph.Rewind, "querformatFest" to Glyph.Rectangles,
        "technikschild" to Glyph.WaveSearch, "endzeitImPlayer" to Glyph.Clock)
    fun sheet(title: String, entries: List<Choice>, selected: String, select: (String) -> Unit) {
        app.sheet.value = SheetRequest(title, entries, selected, select = select)
    }

    val wide = LocalWide.current
    // On its own page the wide window has two columns: "Bild und Ton" on the left, "Ablauf" and "Im Player" on the right
    // (PlaybackSettingsView.swift:62). In the profile's right column it stays one.
    val columns = if (wide && !LocalPadColumn.current) page.sections.partition { s -> s.rows.any { it.key == "quality" } }.toList() else listOf(page.sections)
    SettingPage(page.title, back, trimFirstGroup = true) {
        Row(verticalAlignment = Alignment.Top) {
            columns.forEachIndexed { at, sections ->
                Column(Modifier.weight(1f)) {
                    for (section in sections) {
                        // The rows iOS draws (`PlaybackSettingsView`): its own list of keys, not everything the core's page holds
                        // (the mobile-data bitrate is not on the iPhone's page; "Nächste-Folge-Knopf ausblenden" is, PlaybackSettingsView.swift:161).
                        // The wide window has no landscape lock: the tablet is not held in one orientation (iPad keeps the row off, too).
                        val rows = section.rows.filter { it.showsOn.phone && it.key in playbackKeys && !(wide && it.key == "querformatFest") }
                        if (rows.isEmpty()) continue
                        SettingGroup(section.title) {
                            rows.forEachIndexed { i, row ->
                                val glyph = glyphs[row.key] ?: Glyph.Gear
                                when (val c = row.control) {
                                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Switch ->
                                        ChoiceRow(glyph, row.title, row.under, c.on, locked = !row.enabled) {
                                            send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch(row.key, it))
                                        }
                                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Choice ->
                                        ValueRow(glyph, row.title, row.under, c.shown, dimmedDown = !row.enabled) {
                                            sheet(row.title, c.options.map { Choice(it.value, it.label) }, c.selected) {
                                                send(de.paulherter.swiftly.rustcore.SettingsIntent.SetChoice(row.key, it))
                                            }
                                        }
                                    is de.paulherter.swiftly.rustcore.SettingsRowControl.Link ->
                                        ValueRow(glyph, row.title, row.under, c.value, chevron = true) {
                                            if (row.key == "utAussehen") open(Destination("untertitelaussehen", row.title, "Untertitelaussehen"))
                                        }
                                    else -> Unit
                                }
                            }
                        }
                    }
                    // Android only: surround and Dolby Vision (the core page has no such rows), the TV's rows, values and words.
                    if (at == columns.lastIndex) SettingGroup(translated("Erweitert")) {
                        ChoiceRow(Glyph.Speaker, translated("Mehrkanal-Ton (5.1)"),
                                  translated("Schickt 5.1 und 7.1 so raus, wie sie in der Datei stehen. Kommt kein Ton, schalt es wieder aus."),
                                  e.multiChannelAudio) { e.multiChannelAudio = it }
                        val passthrough = remember { passthroughChoices() }
                        ValueRow(Glyph.PlayRectangle, translated("Surround-Ton durchreichen"), value = passthrough.firstOrNull { it.value == e.passthrough }?.text) {
                            sheet(translated("Surround-Ton durchreichen"), passthrough, e.passthrough) { e.passthrough = it }
                        }
                        val dv7 = remember { dolbyVision7Choices() }
                        ValueRow(Glyph.PlayRectangle, translated("Dolby Vision Profil 7"), value = dv7.firstOrNull { it.value == e.dolbyVision7 }?.text) {
                            sheet(translated("Dolby Vision Profil 7"), dv7, e.dolbyVision7) { e.dolbyVision7 = it }
                        }
                    }
                }
            }
        }
    }
}

private val playbackKeys = setOf("quality", "tonSprache", "subtitles", "utAussehen", "naechsteAuto", "introAbspannAuto", "naechsteKnopfAus", "skip",
    "querformatFest", "technikschild", "endzeitImPlayer")

/** The core's settings VM and one of its tree pages for this phone; `null` when the core did not start (the page stays empty, no fallback text). */
private fun coreSettingsPage(app: SwiftlyApplication, id: de.paulherter.swiftly.rustcore.PageId, canConvert: Boolean, seerr: Boolean = false,
                             liveTv: Boolean = false, downloads: Boolean = false, downloadsRunning: Int = 0, newLayout: Boolean = false,
                             tablet: Boolean = false, storedDownloads: Int = 0, storedBytes: Long = 0L,
                             server: String = "", seerrConnected: Boolean = false,
                             homeLibraries: List<de.paulherter.swiftly.rustcore.HomeLibraryChoice>? = null): Pair<de.paulherter.swiftly.rustcore.SettingsVm, de.paulherter.swiftly.rustcore.SettingsPage>? = runCatching {
    val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
        platform = if (tablet) de.paulherter.swiftly.rustcore.SettingsPlatform.TABLET else de.paulherter.swiftly.rustcore.SettingsPlatform.PHONE,
        seerr = seerr, settingsSync = true, downloads = downloads, server = server,
        serverName = null, serverVersion = null, canConvert = canConvert, watchersPlugin = false, landscapeLockPossible = true,
        seerrConnected = seerrConnected, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = storedDownloads.toUInt(), storedBytes = storedBytes,
        accountNextAuto = app.settings.nextAutomaticOfAccount, libraries = emptyList())
    val vm = app.rk.core().settingsVmNative(app.store.forCore(), de.paulherter.swiftly.shared.Texts.language, facts)
    val kind = when (app.kind()) { "plex" -> de.paulherter.swiftly.rustcore.ServerKind.PLEX; "emby" -> de.paulherter.swiftly.rustcore.ServerKind.EMBY; else -> de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN }
    val input = app.rk.core().settingsTreeInputNow(de.paulherter.swiftly.rustcore.SettingsAppFactsNow(
        kind = kind, liveTv = liveTv, look = de.paulherter.swiftly.rustcore.LookCardPart.NoLook, accountName = "", isAdministrator = false, hub = null,
        downloadsRunning = downloadsRunning.toUInt(), version = BuildConfig.VERSION_NAME, supporter = false, cloudAvailable = false,
        addable = de.paulherter.swiftly.rustcore.SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null, diskTotalBytes = 0L,
        newLayout = newLayout, severalServers = false),
        de.paulherter.swiftly.shared.Texts.language)
    homeLibraries?.let { vm.setStartLibraries(it) }
    vm to checkNotNull(vm.page(id, input))
}.getOrNull()

/** "6 Reihen": how many rows Start shows, counted by the core; `null` when it did not start. */
private fun homeRowsValue(app: SwiftlyApplication, live: Boolean): String? =
    coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.PROFILE, app.settings.convertAllowed, liveTv = live,
        server = app.activeServer().orEmpty().lowercase().trimEnd('/'), seerrConnected = app.seerrConnected.value,
        homeLibraries = app.settings.startLibraries.map { de.paulherter.swiftly.rustcore.HomeLibraryChoice(it.id, it.name, it.collection) })
        ?.second?.sections?.flatMap { it.rows }?.firstOrNull { it.key == "startseite" }
        ?.control.let { (it as? de.paulherter.swiftly.rustcore.SettingsRowControl.Link)?.value }

/**
 * Mirrors `PresentationView`: General, Home (reorderable, individually switchable), Genres. One
 * genre list, no second hidden one (before, "Chips" silently swapped the data).
 */
@Composable
fun PresentationPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit, tiles: Boolean = false) {
    val e = app.settings
    fun sheet(title: String, entries: List<Choice>, selected: String, select: (String) -> Unit) {
        app.sheet.value = SheetRequest(title, entries, selected, select = select)
    }
    // iOS has two pages from one view: `.start` ("Startseite": Reihen, Genres) and `.tiles` ("Kacheln und Listen": Filme und Serien, Nächste Folge, Looks).
    SettingPage(translated(if (tiles) "Aussehen" else "Startseite"), back) { // AppearanceView.swift:63-64
        if (!tiles) {
        // "Läuft gerade" is only arranged here; whether Live TV exists at all is switched on the profile page "Funktionen".
        var liveStore by remember { mutableStateOf<LiveStore?>(null) }
        LaunchedEffect(app.accountId()) { liveStore = withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
        val liveOn = liveStore?.tabs?.contains(de.paulherter.swiftly.rustcore.AppTab.LIVE_TV) == true
        val rails: @Composable () -> Unit = {
        SettingGroup(translated("Reihen"), titleFromEdge = true) { androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyRowRuleFromEdge provides true) {
            // ONE list in the core's order (`startReihenfolge`): fixed rows, chosen libraries, "Läuft gerade" and, with Seerr connected, its two sections.
            val names = remember(e.startRails, e.newAccessDisconnected) {
                selectionRead(KernRules.startRails(e.startRails.toTypedArray(), e.newAccessDisconnected)).associate { it.value to it.text }
            }
            SortBar(startOrderEffective(app, liveOn), { it }, move = { id, step -> startOrderShift(app, id, step, liveOn) }) { id, handle ->
                when {
                    id == LIVE_NOW_ROW -> SortToggle(Glyph.Tv, translated("Läuft gerade"), e.startLive, handle) { e.startLive = it }
                    id == SEERR_ARRIVAL_ROW -> SortToggle(Glyph.LoadCircle, translated("Anfrage ist da"), seerrArrivalOn(app), handle) { seerrArrivalSet(app, it) }
                    id == SEERR_REQUESTS_ROW -> SortToggle(Glyph.TrayArrowDown, translated("Meine Anfragen"), seerrRequestsOn(app), handle) { seerrRequestsSet(app, it) }
                    id.startsWith("library:") -> e.startLibraries.firstOrNull { "library:" + it.id == id }?.let { b ->
                        // The name comes from the server, not translated.
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            DeleteMark { e.startLibraries = e.startLibraries.filter { it.id != b.id } }
                            SwiftlyRow(SwiftlyRowMode.Value, b.name, Modifier.weight(1f), icon = AppRow.icon(Glyph.Pile), look = AppRow.look) { handle() }
                        }
                    }
                    else -> {
                        val symbolText = when (id) {
                            "weiterschauen" -> Glyph.PlayCircle
                            "naechsteFolge" -> Glyph.SkipOutline
                            "neueFilme" -> Glyph.Film
                            "neueSerien" -> Glyph.Tv
                            else -> Glyph.Funkeln
                        }
                        SortToggle(symbolText, translated(names[id] ?: id), id !in e.startOut, handle) { an ->
                            e.startOut = if (an) e.startOut - id else e.startOut + id
                        }
                    }
                }
            }
            // New arrivals and "next episode": wording, switch and labels from the core rows (`StartRowsFromCore`).
            val core = remember(e.newAccessDisconnected, e.continueAndNextUpOneRow, e.nextUpRewatching, e.nextUpMaxDays) { StartRowsFromCore.of(app) }
            core?.separate?.let { row ->
                // The switch stands in the column of the rows above, the handle's place stays empty (iOS `.row(handleSpace: true)`).
                SortToggle(Glyph.Shared, row.title, core.on(row), HandleSpace) { e.newAccessDisconnected = it }
            }
            core?.oneRow?.let { row ->
                SeparatorLine()
                SortToggle(Glyph.Pile, row.title, core.on(row), HandleSpace, row.under) { e.continueAndNextUpOneRow = it; e.coreSwitchesTell() }
            }
            // "Bibliothek hinzufügen" belongs to the rows it adds to (iOS: "Reihe hinzufügen" at the end of the "Reihen" list).
            AddRow(translated("Reihe hinzufügen"), handleSpace = true) { open(Destination("bibliothekswahl", translated("Reihe hinzufügen"), "Bibliothekswahl")) }
        } }
        }
        val genres: @Composable () -> Unit = {
        SettingGroup(translated("Genres"), titleFromEdge = true) { androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyRowRuleFromEdge provides true) {
            // One list, two forms.
            PresentationShape(Glyph.Rows, translated("Als eigene Reihen"), !e.genreChips) { e.genreChips = false }
            PresentationShape(Glyph.Pill, translated("Als Chips über den Reihen"), e.genreChips) { e.genreChips = true }
            SortBar(e.startGenres, { it }, move = { g, step ->
                val list = e.startGenres.toMutableList()
                val from = list.indexOf(g)
                val to = (from + step).coerceIn(0, list.lastIndex)
                if (from >= 0 && from != to) { list.removeAt(from); list.add(to, g); e.startGenres = list }
            }) { g, handle ->
                // The genre name comes from the server, so it stays as it is.
                Row(verticalAlignment = Alignment.CenterVertically) {
                    DeleteMark { e.startGenres = e.startGenres - g }
                    SwiftlyRow(SwiftlyRowMode.Value, g, Modifier.weight(1f), look = AppRow.look) { handle() }
                }
            }
            AddRow(translated("Genre hinzufügen")) { open(Destination("genrewahl", translated("Genre hinzufügen"), "Genrewahl")) }
        } }
        }
        // Two columns where each has room for its rows (iOS: 640 and wider): the rows on the left, the genres on the right.
        BoxWithConstraints {
            if (LocalWide.current && maxWidth >= 640.dp) Row(verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) { rails() }
                Column(Modifier.weight(1f)) { genres() }
            } else Column { rails(); genres() }
        }
        }
        if (tiles) {
        // iOS AppearanceView.swift:109 `general`: rows, order, wording and second lines are the core's section "Filme und Serien"
        // (only the missing-episode and episode-image rows carry a line there); icons by key (SettingsRowsFeed.swift:341).
        // The libraries row shows "Alle" or "2 von 3" from the core, which needs the server's libraries as facts (iOS `facts(model)`).
        var views by remember { mutableStateOf<List<de.paulherter.swiftly.rustcore.SettingsLibrary>>(emptyList()) }
        LaunchedEffect(app.accountId()) { views = runCatching { withContext(Dispatchers.IO) { app.rk.libraryViews() } }.getOrDefault(emptyList()) }
        val lookRows = remember(e.watchersPlugin, views, e.librariesOff) { coreSection(app, "Filme und Serien", watchersPlugin = e.watchersPlugin == "1", libraries = views) }
        SettingGroup(lookRows?.title ?: translated("Filme und Serien")) {
            lookRows?.rows?.forEach { row ->
                if (row.key == "bibliotheken") {
                    // iOS AppearanceView.swift:114: a navigation row with the core's value ("Alle", "2 von 3").
                    val link = (row.control as? de.paulherter.swiftly.rustcore.SettingsControl.Link)?.value
                    ValueRow(Glyph.Pile, row.title, value = link, chevron = true) {
                        open(Destination("bibliothekenschalter", row.title, "Bibliothekenschalter"))
                    }
                    return@forEach
                }
                val switch = lookSwitch(e, row.key) ?: return@forEach
                ChoiceRow(switch.first, row.title, row.under, switch.second()) { on -> switch.third(on) }
            }
        }
        // Jellyfin's "Next Up" options (iOS `nextUp`): wording and values come from the core rows, the picker is the standard sheet.
        val core = remember(e.newAccessDisconnected, e.continueAndNextUpOneRow, e.nextUpRewatching, e.nextUpMaxDays) { StartRowsFromCore.of(app) }
        if (core?.rewatch != null || core?.picker(core.maxDays) != null) SettingGroup(translated("Nächste Folge")) {
            core?.rewatch?.let { row ->
                ChoiceRow(Glyph.Rewind, row.title, row.under, core.on(row)) { e.nextUpRewatching = it }
            }
            core?.picker(core.maxDays)?.let { p ->
                ValueRow(Glyph.Calendar, p.title, value = p.value) {
                    sheet(p.title, p.entries, p.selected) { e.nextUpMaxDays = it.toInt() }
                }
            }
        }
        if (!app.isTv) LooksGroup(app)
        }
    }
}

/** One section of the core's settings rows (`SettingsVm.sections()`, iOS `SettingsRowsFeed.section`) by its German title key. */
private fun coreSection(app: SwiftlyApplication, titleKey: String, watchersPlugin: Boolean, libraries: List<de.paulherter.swiftly.rustcore.SettingsLibrary>): de.paulherter.swiftly.rustcore.SettingsSection? = runCatching {
    val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
        platform = de.paulherter.swiftly.rustcore.SettingsPlatform.PHONE, seerr = false, settingsSync = true, downloads = false, server = app.settings.serverKey(),
        serverName = null, serverVersion = null, canConvert = false, watchersPlugin = watchersPlugin, landscapeLockPossible = false,
        seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
        accountNextAuto = null, libraries = libraries)
    app.rk.core().settingsVmNative(app.store.forCore(), de.paulherter.swiftly.shared.Texts.language, facts)
        .sections().sections.firstOrNull { it.titleKey == titleKey }
}.getOrNull()

/**
 * The switches of "Filme und Serien" by the core's row key: icon (iOS SettingsRowsFeed.swift:347-351), value and write. The writes go
 * through `Settings` (it syncs); the device switches the core applies to every list tell it at once.
 */
private fun lookSwitch(e: Settings, key: String): Triple<Glyph, () -> Boolean, (Boolean) -> Unit>? = when (key) {
    "fortschritt" -> Triple(Glyph.Bar, { e.progress }, { v -> e.progress = v })
    "merklisteAn" -> Triple(Glyph.Bookmark, { e.watchlist }, { v -> e.watchlist = v })
    "gesehenVonAn" -> Triple(Glyph.EyeOpen, { e.watchersShow }, { v -> e.watchersShow = v })
    "alphabetAn" -> Triple(Glyph.TextBlock, { e.alphabet }, { v -> e.alphabet = v })
    "titelAlsLogo" -> Triple(Glyph.TextOutline, { e.titleAsLogo }, { v -> e.titleAsLogo = v })
    "leereSerienAusblenden" -> Triple(Glyph.LayersMinus, { e.hideEmptySeries }, { v -> e.hideEmptySeries = v; e.coreSwitchesTell() })
    "fehlendeFolgenAn" -> Triple(Glyph.SquareDashed, { e.showMissingEpisodes }, { v -> e.showMissingEpisodes = v; e.coreSwitchesTell() })
    "folgenbildInListen" -> Triple(Glyph.PhotoSolid, { e.episodeImagesInLists }, { v -> e.episodeImagesInLists = v; e.coreSwitchesTell() })
    "sammlungenQuer" -> Triple(Glyph.RotateLandscape, { e.landscapeCollections }, { v -> e.landscapeCollections = v; e.coreSwitchesTell() })
    else -> null
}

/** A form of the genre list (`form(...)` in `PresentationView`): a value row with the check at its end; the chosen one sits on `raised`. */
@Composable
private fun PresentationShape(symbol: Glyph, title: String, selected: Boolean, select: () -> Unit) {
    Box(Modifier.background(if (selected) Theme.raised else Color.Transparent).semantics { this.selected = selected }) {
        SwiftlyRow(SwiftlyRowMode.Value, title, icon = AppRow.icon(symbol), look = AppRow.look, action = select) {
            // Selected means white, not colour: the accent carries state, not rank among siblings.
            if (selected) Symbol(Glyph.Checkmark, 13.dp, color = Theme.font, strength = Strength.Semibold)
        }
    }
}

/** A switch row of a sortable list: the handle sits at the end (`.row(handle: true)` on iOS). */
@Composable
private fun SortToggle(symbol: Glyph, title: String, on: Boolean, handle: @Composable () -> Unit, under: String? = null, change: (Boolean) -> Unit) {
    val jerk = rememberJerk()
    SwiftlyRow(SwiftlyRowMode.Toggle, title, icon = AppRow.icon(symbol), under = under, isOn = on, onIsOnChange = change, look = AppRow.look,
               tick = { jerk(Jerk.Lightweight) }) { handle() }
}

/** The room of the grip on a row that cannot be moved, so every switch of the card stands on one line. */
private val HandleSpace: @Composable () -> Unit = { Spacer(Modifier.size(40.dp, SwiftlyTokens.Size.switchHeight.dp)) }

/** The remove mark of a library or genre entry: the red minus in front of the row, as the system's list has it in edit mode on iOS. */
@Composable
private fun DeleteMark(remove: () -> Unit) {
    Box(Modifier.padding(start = SwiftlyTokens.Spacing.sm.dp).size(44.dp).tapOn(remove).semantics { contentDescription = translated("Löschen") },
        contentAlignment = Alignment.Center) {
        Box(Modifier.size(22.dp).clip(CircleShape).background(Theme.error), contentAlignment = Alignment.Center) {
            Symbol(Glyph.Minus, 12.dp, color = SwiftlyTokens.Colors.baseWhite.color, strength = Strength.Bold)
        }
    }
}

/** "Add ..." at the end of a list: a plus in the icon column and the title in the accent, the row of iOS `AppearanceView` (20 pt plus, 17 medium, the handle's place kept free). */
@Composable
private fun AddRow(title: String, handleSpace: Boolean = false, perform: () -> Unit) {
    SeparatorLine()
    Row(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow(perform)
            .padding(start = SwiftlyTokens.Spacing.rowPadH.dp, end = SwiftlyTokens.Spacing.rowPadH.dp + (if (handleSpace) 40.dp else 0.dp), top = Theme.rowPadV, bottom = Theme.rowPadV),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Theme.rowPadV)) {
        Box(Modifier.width(Theme.rowIconWidth), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, Theme.rowSymbolSize, color = Theme.accent) }
        Text(title, style = Theme.body.copy(fontSize = Theme.rowTitleSize, fontWeight = FontWeight.Medium), color = Theme.accent)
    }
}

/** Mirrors `SettingsView` without Offline and Integration: server and connection. */
@Composable
fun SettingsPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val server by rememberServerInfo(app)
    var checks by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    val run = rememberCoroutineScope()
    // Title, group titles and the sync footer come from the core's tree page "Server und Abgleich".
    val syncTick = app.settingsSync.on.value
    val syncPage = remember(syncTick, result) { coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.SERVER_SYNC, true)?.second }
    val syncSection = syncPage?.sections?.firstOrNull { it.rows.any { r -> r.key == "einstellungenSync" } }
    // Phone and tablet show the one page (`SettingsView(page: .server)`): server, sync and a folded "Erweitert", no Offline group.
    // Only the TV keeps the groups below.
    LaunchedEffect(Unit) { runCatching { app.seerrLookUp() } }
    if (!app.isTv || LocalWide.current) { ServerSyncWide(app, open, back, server, syncPage?.title, syncSection); return }
    SettingPage(syncPage?.title ?: translated("Allgemein"), back, trimFirstGroup = true) {
        // No downloads on TV: there is no storage to fill (tvOS).
        if (!app.isTv) OfflineGroup(app)
        // The design's server card: the name with the version below it, the reload mark checks the connection.
        SettingGroup(translated("Server")) {
            ValueRow(Glyph.Server, server?.name?.takeIf { it.isNotEmpty() } ?: app.serverName.value.orEmpty().ifEmpty { ServerKind.from(app.kind()).shownName },
                      under = result ?: server?.takeIf { it.version.isNotEmpty() }?.let { "${it.kindName} ${it.version}" },
                      value = if (checks) translated("Moment…") else null, inPlace = true,
                      perform = if (checks) null else { {
                          checks = true
                          run.launch {
                              result = try {
                                  reachableLine(app.serverShown())
                              } catch (e: CancellationException) { throw e } catch (e: Exception) { errorString(app, e) }
                              checks = false
                          }
                      } })
            // Custom headers (issue #4). Only for servers behind a service like Cloudflare Access; everyone
            // else never enters here.
            val count = remember(app.accountSwitch.intValue) { org.json.JSONArray(app.ownHeaders(app.activeServer())).length() }
            ValueRow(Glyph.Keys, translated("Eigene Header"),
                      value = if (count == 0) null else count.toString(), chevron = true) {
                open(Destination("eigenkoepfe", translated("Eigene Header"), "EigeneKoepfe"))
            }
            if (app.requestsOffered()) {
                ValueRow(Glyph.SparkleSearch, "Seerr", translated("Anfragen, was noch nicht da ist"),
                          value = if (app.seerrConnected.value && app.seerrCarries.value) translated("Angemeldet") else null, chevron = true) {
                    open(Destination("seerr", "Seerr", "Seerr"))
                }
            }
        }
        // Settings follow the account to every device (`SettingsSyncRun`). On by default. The design's switch row has no second
        // line: the footer under the card says where it lives and when it last agreed (the core's text).
        if (app.can("settingsSync")) {
            SettingGroup(syncSection?.title?.ifEmpty { null } ?: translated("Abgleich")) {
                ChoiceRow(Glyph.Rotate, syncSection?.rows?.firstOrNull { it.key == "einstellungenSync" }?.title ?: translated("Auf allen Geräten gleich"),
                          null, app.settingsSync.on.value) { app.settingsSync.onSet(it) }
            }
            syncSection?.footer?.takeIf { it.isNotEmpty() }?.let { Footer(it) }
        }
        // "Support Swiftly" and the app icon, last, as on iPhone.
        de.paulherter.swiftly.support.SupportSettingsGroup(app, open)
        de.paulherter.swiftly.support.VersionLine(app, SwiftlyApplication.VersionRow,
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.pageWide.dp))
    }
}

/**
 * **"Server und Abgleich" on phone and tablet** (iOS `SettingsView(page: .server)`): the "Server" group (the server with its check line and
 * the reload mark, "Verbindung" with the answer time, Seerr), the "Abgleich" group with its footer, the folded "Erweitert" card (own headers,
 * the buffer, the delete lock) and the version line.
 */
@Composable
private fun ServerSyncWide(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit, server: ServerShown?,
                           title: String?, syncSection: de.paulherter.swiftly.rustcore.SettingsTreeSection?) {
    var checks by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    var ms by remember { mutableStateOf<Long?>(null) }
    var advancedOpen by remember { mutableStateOf(false) }
    var lockTick by remember { mutableIntStateOf(0) }
    val run = rememberCoroutineScope()
    val storedKind = remember { app.serverKindName() }
    val kindName = server?.kindName ?: storedKind
    // The stored Seerr session is checked once per open (iOS `SeerrModel.lookUp`): "Angemeldet" only while it carries.
    LaunchedEffect(Unit) { runCatching { app.seerrLookUp() } }
    // The answer time is measured once when the page opens, as on iOS (`measureConnection`).
    LaunchedEffect(Unit) {
        val start = System.nanoTime()
        runCatching { withContext(Dispatchers.IO) { app.rk.serverInfo().await() } }.onSuccess { ms = (System.nanoTime() - start) / 1_000_000 }
    }
    // The delete lock is a row of the core's services group, offered where Seerr exists (the page tree leaves it out without Seerr facts).
    val requestsHere = app.requestsOffered()
    val lock = remember(lockTick, requestsHere) {
        if (!requestsHere) null else runCatching {
            val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
                platform = de.paulherter.swiftly.rustcore.SettingsPlatform.PHONE, seerr = true, settingsSync = true, downloads = false, server = app.settings.serverKey(),
                serverName = null, serverVersion = null, canConvert = false, watchersPlugin = false, landscapeLockPossible = false,
                seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
                accountNextAuto = null, libraries = emptyList())
            val vm = app.rk.core().settingsVmNative(app.store.forCore(), de.paulherter.swiftly.shared.Texts.language, facts)
            vm to vm.sections().sections.flatMap { it.rows }.firstOrNull { it.key == "loeschenSperren" }
        }.getOrNull()
    }
    val lockRow = lock?.second
    // The buffer row of the core's page "Erweitert" ("Netzwerk"), as on the TV's server page.
    var bufferTick by remember { mutableIntStateOf(0) }
    val bufferCore = remember(bufferTick, app.accountSwitch.intValue) {
        coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.ADVANCED, true)?.let { (vm, page) ->
            page.sections.flatMap { it.rows }.firstOrNull { it.key == BUFFER_KEY }?.let { vm to it }
        }
    }
    SettingPage(title ?: translated("Server und Abgleich"), back, trimFirstGroup = true) {
        SettingGroup(translated("Server")) {
            ValueRow(Glyph.Server, server?.name?.takeIf { it.isNotEmpty() } ?: app.serverName.value.orEmpty().ifEmpty { ServerKind.from(app.kind()).shownName },
                      under = result ?: server?.takeIf { it.version.isNotEmpty() }?.let { "${it.kindName} ${it.version}" },
                      value = if (checks) translated("Moment…") else null, inPlace = true,
                      perform = if (checks) null else { {
                          checks = true
                          run.launch {
                              result = try {
                                  reachableLine(app.serverShown())
                              } catch (e: CancellationException) { throw e } catch (e: Exception) { errorString(app, e) }
                              checks = false
                          }
                      } })
            ValueRow(Glyph.Gauge, translated("Verbindung"), value = ms?.let { "$it ms · $kindName" } ?: "…")
            if (app.requestsOffered()) {
                ValueRow(Glyph.SparkleSearch, "Seerr",
                          value = if (app.seerrConnected.value && app.seerrCarries.value) translated("Angemeldet") else null, chevron = true) {
                    open(Destination("seerr", "Seerr", "Seerr"))
                }
            }
        }
        if (app.can("settingsSync")) {
            SettingGroup(translated("Abgleich")) {
                ChoiceRow(Glyph.Rotate, syncSection?.rows?.firstOrNull { it.key == "einstellungenSync" }?.title ?: translated("Auf allen Geräten gleich"),
                          null, app.settingsSync.on.value) { app.settingsSync.onSet(it) }
            }
            syncSection?.footer?.takeIf { it.isNotEmpty() }?.let { Footer(it) }
        }
        Spacer(Modifier.height(Theme.cardGap))
        CardView {
            SwiftlyRow(SwiftlyRowMode.Action, translated("Erweitert"), icon = AppRow.icon(Glyph.SliderControl),
                       trailingIcon = AppRow.glyph(if (advancedOpen) "chevron.up" else "chevron.down"), look = AppRow.look, action = { advancedOpen = !advancedOpen })
            de.paulherter.swiftly.design.SwiftlyFold(advancedOpen) {
                Column {
                    val count = remember(app.accountSwitch.intValue) { org.json.JSONArray(app.ownHeaders(app.activeServer())).length() }
                    ValueRow(Glyph.Keys, translated("Eigene Header"),
                              value = if (count == 0) translated("Keine") else count.toString(), chevron = true) {
                        open(Destination("eigenkoepfe", translated("Eigene Header"), "EigeneKoepfe"))
                    }
                    bufferCore?.let { (vm, row) ->
                        val choice = row.control as? de.paulherter.swiftly.rustcore.SettingsRowControl.Choice ?: return@let
                        ValueRow(Glyph.Wlan, row.title, row.under, choice.shown) {
                            app.sheet.value = SheetRequest(row.title, choice.options.map { Choice(it.value, it.label) }, choice.selected, select = {
                                runCatching { vm.send(de.paulherter.swiftly.rustcore.SettingsIntent.SetChoice(BUFFER_KEY, it)) }
                                app.settings.reloadAll(); app.settings.coreSwitchesTell(); bufferTick++
                            })
                        }
                    }
                    val control = lockRow?.control as? de.paulherter.swiftly.rustcore.SettingsControl.Switch
                    if (lock != null && lockRow != null && control != null) ChoiceRow(Glyph.TrashOff, lockRow.title, null, control.on) { on ->
                        runCatching { lock.first.send(de.paulherter.swiftly.rustcore.SettingsIntent.SetSwitch("loeschenSperren", on)) }
                        app.settings.coreSwitchesTell(); lockTick++
                    }
                }
            }
        }
        de.paulherter.swiftly.support.VersionLine(app, SwiftlyApplication.VersionRow,
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.pageWide.dp))
    }
}

/** Mirrors `GenreSelectionView`: the server's genres not yet on the home screen. A tap adds one. */
@Composable
fun GenreSelectionPage(app: SwiftlyApplication, back: () -> Unit) {
    val e = app.settings
    var all by remember { mutableStateOf<List<String>?>(null) }
    var failed by remember { mutableStateOf(false) }
    var cause by remember { mutableStateOf<String?>(null) }
    var attempt by remember { mutableIntStateOf(0) }
    LaunchedEffect(attempt) {
        failed = false
        all = try {
            JSONArray(withContext(Dispatchers.IO) { app.rk.genres().await() }).let { a -> (0 until a.length()).map { a.getString(it) } }
        } catch (e: CancellationException) { throw e } catch (e: Exception) { cause = failureWord(e); failed = true; null }
    }
    // iPad: these two pages carry the reading width without a leading frame around it, so their scroll view centres them.
    SettingPage(translated("Genre hinzufügen"), back, readAt = Alignment.CenterHorizontally) {
        if (failed) DisturbHint(app.serverAddress(), cause, retry = { attempt++ })
        val list = all ?: return@SettingPage
        val free = list.filter { it !in e.startGenres }
        if (free.isEmpty()) {
            // Two cases, two sentences: the server has none, or all are already there.
            Text(translated(if (list.isEmpty()) "Auf deinem Server sind keine Genres hinterlegt." else "Alle Genres stehen schon auf der Startseite."),
                 style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 8.dp))
        } else {
            SettingGroup(translated("Auf deinem Server")) {
                free.forEachIndexed { i, g ->
                    // The whole row is the button, without a chevron: it leads nowhere, it adds.
                    Box(Modifier.pressRow { e.startGenres = e.startGenres + g; back() }) { ValueRow(Glyph.Tag, g) }
                }
            }
        }
    }
}

/** Mirrors `LibrarySelectionView`: the server's libraries and collections not yet on the home screen. A tap adds one. */
@Composable
fun LibrarySelectionPage(app: SwiftlyApplication, back: () -> Unit) {
    val e = app.settings
    var free by remember { mutableStateOf<List<StartLibraryItem>?>(null) }
    LaunchedEffect(Unit) { free = startSelectionLoad(app) }
    SettingPage(translated("Reihe hinzufügen"), back, readAt = Alignment.CenterHorizontally) { // centred as the genres above
        val list = free ?: return@SettingPage
        if (list.isEmpty()) {
            // Two cases, two sentences: the server has none, or all are already there.
            Text(translated(if (e.startLibraries.isEmpty()) "Auf deinem Server gibt es keine Bibliotheken." else "Alle Bibliotheken und Sammlungen stehen schon auf der Startseite."),
                 style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 8.dp))
        } else {
            SettingGroup(translated("Auf deinem Server")) {
                list.forEachIndexed { i, b ->
                    Box(Modifier.pressRow { e.startLibraries = e.startLibraries + b; back() }) {
                        ValueRow(Glyph.Pile, b.name)
                    }
                }
            }
        }
    }
}

/**
 * Mirrors `LibraryTogglesView`: one switch per library, grouped by kind, with "Alle ein" / "Alle aus" at the end of each heading.
 * The core decides what is allowed (the last library that is on stays on) and which groups exist; the page asks it for the
 * groups after every write. States: loading, failed (with a retry), nothing to switch, the list.
 */
@Composable
fun LibraryTogglesPage(app: SwiftlyApplication, back: () -> Unit) {
    val e = app.settings
    var attempt by remember { mutableIntStateOf(0) }
    var views by remember { mutableStateOf<List<de.paulherter.swiftly.rustcore.SettingsLibrary>?>(null) }
    var failed by remember { mutableStateOf(false) }
    var written by remember { mutableIntStateOf(0) }
    LaunchedEffect(attempt, app.accountId()) {
        views = null; failed = false
        runCatching { withContext(Dispatchers.IO) { app.rk.libraryViews() } }.onSuccess { views = it }.onFailure { if (it is CancellationException) throw it; failed = true }
    }
    val vm = remember(views) {
        views?.let { list ->
            runCatching {
                val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
                    platform = de.paulherter.swiftly.rustcore.SettingsPlatform.PHONE, seerr = false, settingsSync = true, downloads = false, server = e.serverKey(),
                    serverName = null, serverVersion = null, canConvert = false, watchersPlugin = false, landscapeLockPossible = false,
                    seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
                    accountNextAuto = null, libraries = list)
                app.rk.core().settingsVmNative(app.store.forCore(), de.paulherter.swiftly.shared.Texts.language, facts)
            }.getOrNull()
        }
    }
    val groups = remember(vm, written) { vm?.let { runCatching { it.libraryToggles() }.getOrDefault(emptyList()) } ?: emptyList() }
    fun send(intent: de.paulherter.swiftly.rustcore.SettingsIntent) {
        runCatching { vm?.send(intent) }; e.reloadAll(); written++
    }
    SettingPage(translated("Bibliotheken"), back, trimFirstGroup = true) {
        when {
            groups.isNotEmpty() -> groups.forEach { group ->
                val allOn = group.rows.all { it.on }
                SettingGroup(translated(when (group.kind) { "movies" -> "Filme"; "tvshows" -> "Serien"; else -> "Gemischt" }), headerAction = {
                    // iOS: the heading's button, 15 in the accent.
                    Text(translated(if (allOn) "Alle aus" else "Alle ein"), style = Theme.body, color = Theme.accent,
                         modifier = Modifier.tapOn { send(de.paulherter.swiftly.rustcore.SettingsIntent.SetLibraryGroup(group.kind, !allOn)) })
                }) {
                    group.rows.forEach { row ->
                        ChoiceRow(when (group.kind) { "movies" -> Glyph.Film; "tvshows" -> Glyph.Tv; else -> Glyph.Pile }, row.name, an = row.on, locked = !row.enabled) {
                            send(de.paulherter.swiftly.rustcore.SettingsIntent.SetLibrary(row.id, it))
                        }
                    }
                }
            }
            else -> Column(Modifier.fillMaxWidth().height((androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp * 0.6f).dp)
                               .padding(horizontal = Theme.edgeSpacing),
                           horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp, Alignment.CenterVertically)) {
                val quiet = Theme.body.copy(textAlign = TextAlign.Center)
                when {
                    failed -> {
                        Text(translated("Die Bibliotheken konnten nicht geladen werden."), style = quiet, color = Theme.fontQuiet)
                        Text(translated("Erneut versuchen"), style = Theme.body, color = Theme.accent, modifier = Modifier.tapOn { attempt++ })
                    }
                    views == null -> {
                        de.paulherter.swiftly.design.parts.SwiftlySpinner()
                        Text(translated("Bibliotheken werden geladen"), style = quiet, color = Theme.fontQuiet)
                    }
                    else -> Text(translated("Hier gibt es nichts zu schalten."), style = quiet, color = Theme.fontQuiet)
                }
            }
        }
    }
}

/** What is available as a custom home row (`Kern.startSelection`); empty on error. */
suspend fun startSelectionLoad(app: SwiftlyApplication): List<StartLibraryItem> = try {
    val raw = app.settings.startLibrariesJson()
    JSONArray(withContext(Dispatchers.IO) { app.rk.startSelection(raw).await() }).let { a ->
        (0 until a.length()).map { a.getJSONObject(it).let { o -> StartLibraryItem(o.getString("id"), o.optString("name"), o.optBoolean("sammlung", false)) } }
    }
} catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }

/**
 * **Looks, in the flow of the page** (`AppearanceView.looks`): the look being worn with "Ändern"
 * (the choice happens in the panel on the home page), the season's effects while it lasts, and
 * whether the look brings its icon.
 */
@Composable
private fun LooksGroup(app: SwiftlyApplication) {
    val looks = app.looks
    val saved = de.paulherter.swiftly.support.JSONObjectOrEmpty(looks.saved.value)
    val look = looks.info(saved.optString("look", "original"))
    val context = androidx.compose.ui.platform.LocalContext.current
    SettingGroup(translated("Looks")) {
        de.paulherter.swiftly.support.CurrentLookRow(app)
        if (looks.seasonActive(look)) {
            ChoiceRow(Glyph.Funkeln, looks.effectName(look),
                      looks.seasonNotice(look),
                      looks.effectsOn.value) { looks.setEffects(it) }
        }
        if (look.iconName != null) {
            ChoiceRow(Glyph.AppIcon, translated("App-Icon"), an = saved.optBoolean("icon", true)) { on ->
                looks.change { if (on) it.remove("icon") else it.put("icon", false) }
                looks.applyIcon(context)
            }
        }
        // Test builds only: Winter before its window.
        if (looks.testBuild) {
            ChoiceRow(Glyph.Calendar, translated("Winter jetzt"), translated("Nur in Testversionen. Zeigt die Looks vom 24. Dezember."),
                      looks.winterNow.value) { on ->
                looks.setWinterNow(on)
            }
        }
    }
}

/** "Bilder: 12 MB · Leeren" (iOS profile row): a tap empties the stored posters and backgrounds (the image cache). */
@Composable
private fun PicturesRow() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val loader = remember { coil3.SingletonImageLoader.get(context) }
    var bytes by remember { mutableStateOf<Long?>(null) }
    val run = rememberCoroutineScope()
    LaunchedEffect(Unit) { bytes = withContext(Dispatchers.IO) { loader.diskCache?.size } }
    val value = bytes?.let { android.text.format.Formatter.formatShortFileSize(context, it) + " · " + translated("Leeren") }
    // iOS `.action` row: no mark at its end (`ValueRow(inPlace:)` would add the reload arrow).
    SwiftlyRow(SwiftlyRowMode.Action, translated("Bilder"), icon = AppRow.icon(Glyph.Papierkorb), value = value?.ifEmpty { null }, look = AppRow.look,
               action = {
        loader.memoryCache?.clear()
        run.launch { withContext(Dispatchers.IO) { loader.diskCache?.clear(); bytes = loader.diskCache?.size } }
    })
}

/**
 * "Konto" (iOS `KontoView`): the accounts, what can be added, sign out. The profile's card leads here; nothing that the profile
 * showed before is gone.
 */
@Composable
fun KontoPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    // "Konten" as a list of every account, "Hinzufügen" with the account row, sign-out with its arrow (phone and tablet alike).
    SettingPage(translated("Konto"), back, trimFirstGroup = true) {
        SettingGroup(translated("Konten")) {
            AccountList(app)
            // The way back from "Nicht mehr fragen": the same setting as the picker's.
            if (remember(app.accountSwitch.intValue) { ProfilePickerRule.accounts(app) }.size > 1) {
                var asks by remember { mutableStateOf(ProfilePickerRule.asks(app)) }
                ChoiceRow(Glyph.Cluster, translated("Beim Start fragen, wer schaut"), an = asks) { asks = it; ProfilePickerRule.set(app, it) }
            }
        }
        SettingGroup(translated("Hinzufügen")) {
            ProfileRow(Glyph.Plus, translated("Konto hinzufügen")) { open(Destination("weiteresKonto", translated("Konto hinzufügen"), "WeiteresKonto")) }
            ProfileRow(Glyph.Server, translated("Server hinzufügen")) {
                open(Destination("serveraufnahme", translated("Server hinzufügen"), "ServerAufnahme"))
            }
            if (app.can("quickConnect")) {
                ProfileRow(Glyph.TextSearch, translated("Quick Connect")) { open(Destination("quickconnect", "Quick Connect", "QuickConnect")) }
            }
        }
        SettingGroup("", emptyLine = true) {
            ProfileRow(Glyph.SignOut, translated("Abmelden")) {
                app.sheet.value = SheetRequest(translated("Von %@ abmelden?", app.username().takeIf { it != "?" }.orEmpty()),
                    listOf(Choice("aus", translated("Abmelden"))), null, mapOf("aus" to Glyph.SignOut),
                    cautionary = setOf("aus"), note = translated("Du kannst dich jederzeit wieder anmelden.")) { app.signOff() }
            }
        }
    }
}


/** The pages that stand in the split profile's right column; every other destination is pushed over the profile as before. */
private val ColumnTypes = setOf("Konto", "Darstellung", "Aussehen", "Wiedergabeeinstellungen", "Downloadeinstellungen", "Einstellungen", "Verwaltung", "Hilfe", "Downloadliste")

/**
 * **The profile in the wide layout** (`PadProfile`): the list as a column of at most `profileListWidth` (45 percent of the width, never less
 * than 340), a hairline, and the page of the chosen row beside it, starting on "Konto". The X of the place stands at the top right.
 */
@Composable
private fun PadProfile(app: SwiftlyApplication, open: (Destination) -> Unit) {
    var shown by remember { mutableStateOf(DebugOpen.pending?.column() ?: Destination("konto", translated("Konto"), "Konto")) }
    val close = LocalPlaceClose.current
    val drive: (Destination) -> Unit = { d -> if (KernRules.pageType(d.type) in ColumnTypes) shown = d else open(d) }
    // Downloads switched off while its list stands in the column: back to the account (iOS `needsDownloads`).
    val downloadsOn = app.settings.downloadsAn
    LaunchedEffect(downloadsOn) {
        if (!downloadsOn && shown.type in setOf("Downloadliste", "Downloadeinstellungen")) shown = Destination("konto", translated("Konto"), "Konto")
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val listWidth = minOf(420.dp, maxOf(340.dp, maxWidth * 0.45f))
        Row(Modifier.fillMaxSize()) {
            Box(Modifier.width(listWidth).fillMaxHeight()) {
                CompositionLocalProvider(LocalPadColumn provides true, LocalPlaceClose provides null, LocalProfileShown provides shown.type) { ProfilePage(app, drive, {}) }
            }
            Box(Modifier.width(1.dp).fillMaxHeight().background(Theme.line))
            Box(Modifier.weight(1f).fillMaxHeight()) {
                androidx.compose.runtime.key(shown.type) {
                    CompositionLocalProvider(LocalPadColumn provides true, LocalPlaceClose provides null, LocalPlaceDeepClose provides null, LocalCloseOverColumn provides (close != null)) {
                        Subpage(app, shown, open, {})
                    }
                }
            }
        }
        close?.let { Box(Modifier.align(Alignment.TopEnd).padding(end = Theme.margin(true) - 6.dp,
            top = androidx.compose.foundation.layout.WindowInsets.statusBars.asPaddingValues().calculateTopPadding() + PadTopRowGap + Theme.headerTop)) { PlaceCloseButton(it) } }
    }
}
