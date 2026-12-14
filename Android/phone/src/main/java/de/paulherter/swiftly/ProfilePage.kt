package de.paulherter.swiftly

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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Server and version from `Kern.serverInfo`; `null` until an answer is there. */
@Composable
private fun rememberServerInfo(app: SwiftlyApplication): State<Pair<String, String>?> {
    val inquiry = remember { mutableStateOf<Pair<String, String>?>(null) }
    LaunchedEffect(Unit) {
        try {
            val o = JSONObject(withContext(Dispatchers.IO) { app.rk.serverInfo().await() })
            inquiry.value = o.optString("name") to o.optString("version")
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    return inquiry
}

/**
 * Mirrors `ProfileView` in Shared.
 *
 * A page of its own instead of a menu: a menu on a 34-point icon felt foreign, and everything in
 * it led elsewhere anyway. Sign out does not ask, as on iOS.
 */
@Composable
fun ProfilePage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val server by rememberServerInfo(app)
    // If the page opens in the middle of an account switch, it finishes immediately: new account
    // active, profile picture in place (`AccountSwitchTransition.complete`).
    LaunchedEffect(Unit) { AccountSwitchTransition.complete() }
    val (lookEntry, looksRow) = if (app.isTv) "none" to false else app.looks.profileEntry()
    SettingPage(translated("Profil"), back) {
        // **Looks at the top, by state** (`LookProfileEntry`), as on iPhone: the current look for who
        // has one to choose, the teaser for everyone else, and the supporter's status below.
        // The account card first, the looks below it (iPhone 1.1: the account is the subject of the page).
        // u7-1b: accounts the core could not read: the sentence once, a greyed row per server, a tap signs in again.
        UnreadableAccountsRows(app, open)
        AccountCards(app, server, open)
        if (!app.isTv && (lookEntry != "none" || app.support.isSupporter)) {
            Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = Theme.cardGap),
                   verticalArrangement = Arrangement.spacedBy(16.dp)) {
                when (lookEntry) {
                    "current" -> de.paulherter.swiftly.support.CurrentLookCard(app)
                    "teaser" -> de.paulherter.swiftly.support.SupportLooksCard(app)
                }
                de.paulherter.swiftly.support.SupportStatusCard(app)
            }
        }
        // **One entry for requests, reports and the server**: the core decides which one (or none), as on iPhone.
        val management by produceState(ManagementEntry.last(app), app.accountSwitch.intValue, app.seerrConnected.value) {
            value = ManagementEntry.load(app)
        }
        management?.let { entry ->
            Spacer(Modifier.height(Theme.cardGap))
            CardView {
                ProfileRow(if (entry.kind == de.paulherter.swiftly.rustcore.ProfileEntryKind.ADMIN) Glyph.Gauge else Glyph.ArrowDown,
                           entry.title, entry.under, count = ManagementEntry.mark(entry)) { open(ManagementEntry.destination) }
            }
        }
        Spacer(Modifier.height(Theme.cardGap))
        CardView {
            ProfileRow(Glyph.Play, translated("Wiedergabe"), translated("Qualität, Sprache, Player")) {
                open(Destination("wiedergabe", translated("Wiedergabe"), "Wiedergabeeinstellungen"))
            }
            SeparatorLine()
            ProfileRow(Glyph.Grid, translated("Darstellung"), translated("Startseite, Reihen, Genres")) {
                open(Destination("darstellung", translated("Darstellung"), "Darstellung"))
            }
            SeparatorLine()
            // A plain way to the looks while a gift can be picked up and nothing above leads there.
            if (looksRow) {
                ProfileRow(Glyph.Palette, translated("Looks"), translated("Original und Halloween")) {
                    de.paulherter.swiftly.support.openLooksOnHome(app)
                }
                SeparatorLine()
            }
            ProfileRow(Glyph.Gear, translated("Allgemein"), translated("Downloads, Server, Sync")) {
                open(Destination("einstellungen", translated("Allgemein"), "Einstellungen"))
            }
        }
        Spacer(Modifier.height(Theme.cardGap))
        CardView {
            ProfileRow(Glyph.Server, translated("Server hinzufügen"), translated("Jellyfin, Emby oder Plex, auch gemischt")) {
                open(Destination("serveraufnahme", translated("Server hinzufügen"), "ServerAufnahme"))
            }
            SeparatorLine()
            // Quick Connect is Jellyfin's; the other kinds have no counterpart. Inside this group since 1.1.
            if (app.can("quickConnect")) {
                ProfileRow(Glyph.TextSearch, translated("Quick Connect"), translated("Code vom Fernseher eingeben"), characterAccent = true) {
                    open(Destination("quickconnect", "Quick Connect", "QuickConnect"))
                }
                SeparatorLine()
            }
            // Affects only the current account; if others remain, the next one becomes current.
            ProfileRow(Glyph.SignOut, translated("Abmelden"), trailing = Trailing.None) {
                // Asks first, as the iPhone's action sheet does ("Von <Name> abmelden?" + a note).
                app.sheet.value = SheetRequest(translated("Von %@ abmelden?", app.username().takeIf { it != "?" }.orEmpty()),
                    listOf(Choice("aus", translated("Abmelden"))), null, mapOf("aus" to Glyph.SignOut),
                    cautionary = setOf("aus"), note = translated("Du kannst dich jederzeit wieder anmelden.")) { app.signOff() }
            }
        }
        Spacer(Modifier.height(Theme.cardGap))
        // Rate, Discord, report a bug: at the very bottom (they were in settings and hardly seen). The
        // URLs come from the package. A Play listing entry instead of the in-app prompt: that one
        // appears by itself after the third title, and a row that triggers it often showed nothing in
        // closed testing, because Google throttles the prompt and does not report whether it appeared.
        val context = androidx.compose.ui.platform.LocalContext.current
        CardView {
            ProfileRow(Glyph.Star, translated("Swiftly bewerten"), translated("Im Play Store"), trailing = Trailing.External) {
                app.addressOpen(context, app.communityAddress("play"))
            }
            SeparatorLine()
            ProfileRow(Glyph.Conversation, translated("Discord beitreten"), translated("Fragen stellen und sagen, was fehlt"), trailing = Trailing.External) {
                app.addressOpen(context, app.communityAddress("discord"))
            }
            SeparatorLine()
            ProfileRow(Glyph.Beetle, translated("Fehler melden"), translated("Auf GitHub, mit deiner App-Version"), trailing = Trailing.External) {
                app.addressOpen(context, app.communityAddress("fehler"))
            }
            SeparatorLine()
            // Next to "Report a bug" because it belongs there: whoever reports a bug in Discord attaches this.
            ProfileRow(Glyph.Document, translated("Protokoll teilen"), translated("Die letzte Stunde, ohne Zugangsdaten"), trailing = Trailing.None) {
                LogFile.distribute(context)
            }
            SeparatorLine()
            ProfileRow(Glyph.Document, translated("Open-Source-Lizenzen"), translated("Und die Quelltexte der Bausteine")) {
                open(Destination("lizenzen", translated("Open-Source-Lizenzen"), "Lizenzen"))
            }
        }
        // White at 30 percent is 2.67:1 and not allowed for text. Supporters see the heart next to it.
        de.paulherter.swiftly.support.VersionLine(app, SwiftlyApplication.VersionRow,
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 28.dp))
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
    SettingPage(translated("Quick Connect"), back) {
        Column(Modifier.padding(horizontal = Theme.edgeSpacing).widthIn(max = Theme.formWidth)) {
            Text(translated("Auf dem anderen Gerät steht ein sechsstelliger Code. Gib ihn hier ein, dann meldet es sich mit deinem Konto an."),
                 style = Theme.body.copy(lineHeight = 21.sp), color = Theme.fontQuiet, modifier = Modifier.padding(top = 10.dp))
            // 28 instead of 34: the digits are the subject of the page, so the title size.
            val digits = Theme.titleLarge.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp,
                                               fontFeatureSettings = "tnum", textAlign = TextAlign.Center)
            BasicTextField(value = code, onValueChange = { code = it.filter(Char::isDigit).take(6) }, singleLine = true,
                textStyle = digits.copy(color = Theme.font), cursorBrush = SolidColor(Theme.accent),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                modifier = Modifier.fillMaxWidth().padding(top = 26.dp).clip(smoothRoundedShape(Theme.cornerField)).background(Theme.area)
                    .padding(vertical = 16.dp),
                decorationBox = { inputField ->
                    Box(contentAlignment = Alignment.Center) {
                        if (code.isEmpty()) Text("000000", style = digits, color = Theme.fontVeryQuiet, modifier = Modifier.fillMaxWidth())
                        inputField()
                    }
                })
            // Success in the accent, failure in `error`; 13 medium.
            message?.let { Text(it, style = Theme.tile, color = if (succeeded) Theme.accent else Theme.error, modifier = Modifier.padding(top = 12.dp)) }
            // `PrimaryButtonStyle` without icon; after authorizing, the page closes by itself after two seconds.
            de.paulherter.swiftly.shared.PrimaryButton(translated(if (running) "Moment…" else "Freigeben"),
                    released = !running && code.length >= 4, modifier = Modifier.padding(top = 22.dp)) {
                running = true
                message = null
                run.launch {
                    val reason = withContext(Dispatchers.IO) { app.rk.quickConnectShare(code).await() }
                    succeeded = reason.isEmpty()
                    message = if (succeeded) translated("Freigegeben. Das andere Gerät ist gleich angemeldet.") else errorString(reason)
                    running = false
                    if (succeeded) { kotlinx.coroutines.delay(2000); back() }
                }
            }
        }
    }
}

/**
 * Mirrors `PlaybackSettingsView`: the rows, wording, second lines, options and validation come from the core's tree page
 * "Wiedergabe" (`SettingsVm.page(PageId.PLAYBACK)`), as on iPhone, Mac and Apple TV; symbols and layout stay here. A choice opens
 * the sheet with the core's options; every write goes to the core as an intent and the page is read again. Only the rows
 * without a counterpart in the tree (buffer, pass-through, Dolby Vision 7, 5.1) stay Android-only, at the end of "Im Player".
 */
@Composable
fun PlaybackSettingsPage(app: SwiftlyApplication, back: () -> Unit, open: (Destination) -> Unit = {}) {
    val e = app.settings
    var tick by remember { mutableIntStateOf(0) }
    val core = remember(tick, e.convertAllowed) { coreSettingsPage(app, de.paulherter.swiftly.rustcore.PageId.PLAYBACK, e.convertAllowed) } ?: return
    val (vm, page) = core
    fun rowOf(key: String) = page.sections.flatMap { it.rows }.firstOrNull { it.key == key }
    fun send(i: de.paulherter.swiftly.rustcore.SettingsIntent) {
        runCatching { vm.send(i) }; e.reloadAll(); app.qualityReport(); tick++
    }
    val glyphs = mapOf("quality" to Glyph.Gauge, "tonSprache" to Glyph.Speaker, "subtitles" to Glyph.Subtitle, "utAussehen" to Glyph.Palette,
        "naechsteAuto" to Glyph.Skip, "introAbspannAuto" to Glyph.Skip, "naechsteKnopfAus" to Glyph.Skip, "skip" to Glyph.Rewind, "querformatFest" to Glyph.Rectangles,
        "technikschild" to Glyph.WaveSearch, "endzeitImPlayer" to Glyph.Clock)
    val buffer = remember { JSONArray(KernRules.bufferLevels()).let { a -> (0 until a.length()).map { a.getJSONObject(it).let { o -> Choice(o.getString("wert"), o.getString("text")) } } } }
    val passthrough = remember { listOf(
        Choice("auto", translated("Automatisch")),
        Choice("off", translated("Aus (nur PCM)")),
        Choice("ac3", translated("Nur Dolby Digital")),
        Choice("all", translated("Alle erzwingen (auch DTS, TrueHD)"))) }
    val dv7 = remember { listOf(Choice("auto", translated("Automatisch")), Choice("off", translated("Aus (spielt als HDR10)"))) }
    fun sheet(title: String, entries: List<Choice>, selected: String, select: (String) -> Unit) {
        app.sheet.value = SheetRequest(title, entries, selected, select = select)
    }

    SettingPage(page.title, back, trimFirstGroup = true) {
        page.sections.forEach { section ->
            val rows = section.rows.filter { it.showsOn.phone }
            if (rows.isEmpty()) return@forEach
            SettingGroup(section.title) {
                rows.forEachIndexed { i, row ->
                    if (i > 0) SeparatorLine()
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
                if (section.rows.any { it.key == "skip" }) {
                    // Android only: the tree has no rows for these.
                    SeparatorLine()
                    ValueRow(Glyph.WlanDisruption, translated("Puffer"), value = buffer.firstOrNull { it.value == e.bufferLevel }?.text) {
                        sheet(translated("Puffer"), buffer, e.bufferLevel) { e.bufferLevel = it }
                    }
                    SeparatorLine()
                    ValueRow(Glyph.Film, translated("Surround-Ton durchreichen"), value = passthrough.firstOrNull { it.value == e.passthrough }?.text) {
                        sheet(translated("Surround-Ton durchreichen"), passthrough, e.passthrough) { e.passthrough = it }
                    }
                    SeparatorLine()
                    ValueRow(Glyph.Film, translated("Dolby Vision Profil 7"), value = dv7.firstOrNull { it.value == e.dolbyVision7 }?.text) {
                        sheet(translated("Dolby Vision Profil 7"), dv7, e.dolbyVision7) { e.dolbyVision7 = it }
                    }
                    SeparatorLine()
                    ChoiceRow(Glyph.Speaker, translated("Mehrkanal-Ton (5.1)"),
                              translated("Schickt 5.1 und 7.1 so raus, wie sie in der Datei stehen. Kommt kein Ton, schalt es wieder aus."),
                              e.multiChannelAudio) { e.multiChannelAudio = it }
                }
            }
        }
    }
}

/** The core's settings VM and one of its tree pages for this phone; `null` when the core did not start (the page stays empty, no fallback text). */
private fun coreSettingsPage(app: SwiftlyApplication, id: de.paulherter.swiftly.rustcore.PageId, canConvert: Boolean): Pair<de.paulherter.swiftly.rustcore.SettingsVm, de.paulherter.swiftly.rustcore.SettingsPage>? = runCatching {
    val prefs = de.paulherter.swiftly.rustcore.host.SharedStringPrefs(app.getSharedPreferences("swiftly", android.content.Context.MODE_PRIVATE))
    val facts = de.paulherter.swiftly.rustcore.SettingsFacts(
        platform = de.paulherter.swiftly.rustcore.SettingsPlatform.PHONE, seerr = false, settingsSync = true, downloads = false, server = "",
        serverName = null, serverVersion = null, canConvert = canConvert, watchersPlugin = false, landscapeLockPossible = true,
        seerrConnected = false, ownHeaders = 0u, subtitleLookSummary = "", storedDownloads = 0u, storedBytes = 0L,
        accountNextAuto = null, libraries = emptyList())
    val vm = app.rk.core().settingsVmNative(de.paulherter.swiftly.rustcore.host.AndroidSettingsStore(prefs), de.paulherter.swiftly.shared.Texts.language, facts)
    val kind = when (app.kind()) { "plex" -> de.paulherter.swiftly.rustcore.ServerKind.PLEX; "emby" -> de.paulherter.swiftly.rustcore.ServerKind.EMBY; else -> de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN }
    val input = app.rk.core().settingsTreeInputNow(de.paulherter.swiftly.rustcore.SettingsAppFactsNow(
        kind = kind, liveTv = false, look = de.paulherter.swiftly.rustcore.LookCardPart.NoLook, accountName = "", isAdministrator = false, hub = null,
        downloadsRunning = 0u, version = BuildConfig.VERSION_NAME, supporter = false, cloudAvailable = false,
        addable = de.paulherter.swiftly.rustcore.SettingsAddable(false, false, emptyList(), emptyList(), emptyList()), seerr = null, diskTotalBytes = 0L, severalServers = false),
        de.paulherter.swiftly.shared.Texts.language)
    vm to checkNotNull(vm.page(id, input))
}.getOrNull()

/**
 * Mirrors `PresentationView`: General, Home (reorderable, individually switchable), Genres. One
 * genre list, no second hidden one (before, "Chips" silently swapped the data).
 */
@Composable
fun PresentationPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    val e = app.settings
    fun sheet(title: String, entries: List<Choice>, selected: String, select: (String) -> Unit) {
        app.sheet.value = SheetRequest(title, entries, selected, select = select)
    }
    SettingPage(translated("Darstellung"), back) {
        // Order of `PresentationView` (narrow): Startseite, Bibliotheken, Genres, Filme und Serien, Looks.
        SettingGroup(translated("Startseite")) {
            // ONE list in the core's order (`startReihenfolge`): fixed rows, chosen libraries and, with Seerr connected, its two sections.
            val names = remember(e.startRails, e.newAccessDisconnected) {
                selectionRead(KernRules.startRails(e.startRails.toTypedArray(), e.newAccessDisconnected)).associate { it.value to it.text }
            }
            var arrivalOn by remember { mutableStateOf(seerrArrivalOn(app)) }
            var requestsOn by remember { mutableStateOf(seerrRequestsOn(app)) }
            SortBar(startOrderEffective(app), { it }, move = { id, step -> startOrderShift(app, id, step) }) { id ->
                when {
                    id == SEERR_ARRIVAL_ROW -> ChoiceRow(Glyph.SparkleSearch, translated("Anfrage ist da"), an = arrivalOn) { arrivalOn = it; seerrArrivalSet(app, it) }
                    id == SEERR_REQUESTS_ROW -> ChoiceRow(Glyph.Funkeln, translated("Meine Anfragen"), an = requestsOn) { requestsOn = it; seerrRequestsSet(app, it) }
                    id.startsWith("library:") -> e.startLibraries.firstOrNull { "library:" + it.id == id }?.let { b ->
                        Row(Modifier.fillMaxWidth().padding(start = Theme.edgeSpacing).heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically) {
                            // The name comes from the server, not translated.
                            Text(b.name, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Box(Modifier.size(44.dp).tapOn { e.startLibraries = e.startLibraries.filter { it.id != b.id } }, contentAlignment = Alignment.Center) {
                                Symbol(Glyph.CrossCircle, 17.dp, color = Theme.fontVeryQuiet, description = translated("Löschen"))
                            }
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
                        ChoiceRow(symbolText, translated(names[id] ?: id), an = id !in e.startOut) { an ->
                            e.startOut = if (an) e.startOut - id else e.startOut + id
                        }
                    }
                }
            }
            SeparatorLine()
            // Live TV tab: greyed with a short line when the server has none; the tab itself follows the core's tabs.
            var liveStore by remember { mutableStateOf<LiveStore?>(null) }
            LaunchedEffect(app.accountId()) { liveStore = withContext(kotlinx.coroutines.Dispatchers.Default) { LiveStore.shared(app) } }
            val liveHere = liveStore?.available == true
            ChoiceRow(Glyph.PlayTv, translated("Live TV"), if (liveHere) null else translated("Dieser Server hat kein Live TV."),
                an = e.liveActive && liveHere, locked = !liveHere) { on -> e.liveActive = on; liveStore?.setEnabled(on) }
            SeparatorLine()
            // New arrivals and "next episode": wording, picker and labels from the core rows (`StartRowsFromCore`).
            val core = remember(e.newAccessDisconnected, e.continueAndNextUpOneRow, e.nextUpRewatching, e.nextUpMaxDays) { StartRowsFromCore.of(app) }
            core?.separate?.let { row ->
                SeparatorLine()
                ChoiceRow(Glyph.Shared, row.title, row.under, core.on(row)) { e.newAccessDisconnected = it }
            }
            core?.oneRow?.let { row ->
                SeparatorLine()
                ChoiceRow(Glyph.Rectangles, row.title, row.under, core.on(row)) { e.continueAndNextUpOneRow = it; e.coreSwitchesChanged?.invoke() }
            }
            core?.rewatch?.let { row ->
                SeparatorLine()
                ChoiceRow(Glyph.Rewind, row.title, row.under, core.on(row)) { e.nextUpRewatching = it }
            }
            core?.picker(core.maxDays)?.let { p ->
                SeparatorLine()
                ValueRow(Glyph.FastForward, p.title, value = p.value) {
                    sheet(p.title, p.entries, p.selected) { e.nextUpMaxDays = it.toInt() }
                }
            }
        }
        Footer(translated("Zum Umsortieren an den Griffen rechts ziehen."))

        // Mirrors `libraryRails` in `PresentationView`: custom rows from the server's libraries and
        // collections, after the fixed rows, sortable among themselves.
        SettingGroup(translated("Bibliotheken und Sammlungen")) {
            Row(Modifier.fillMaxWidth().pressRow { open(Destination("bibliothekswahl", translated("Bibliothek hinzufügen"), "Bibliothekswahl")) }
                    .padding(horizontal = Theme.edgeSpacing, vertical = 15.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Box(Modifier.width(Theme.characterColumn), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, 15.dp, color = Theme.accent, strength = Strength.Semibold) }
                Text(translated("Bibliothek hinzufügen"), style = Theme.listTitle, color = Theme.accent)
            }
        }

        SettingGroup(translated("Genres")) {
            // One list, two forms.
            PresentationShape(Glyph.Rows, translated("Als eigene Reihen"), !e.genreChips) { e.genreChips = false }
            SeparatorLine()
            PresentationShape(Glyph.Pill, translated("Als Chips über den Reihen"), e.genreChips) { e.genreChips = true }
            if (e.startGenres.isNotEmpty()) SeparatorLine()
            SortBar(e.startGenres, { it }, move = { g, step ->
                val list = e.startGenres.toMutableList()
                val from = list.indexOf(g)
                val to = (from + step).coerceIn(0, list.lastIndex)
                if (from >= 0 && from != to) { list.removeAt(from); list.add(to, g); e.startGenres = list }
            }) { g ->
                Row(Modifier.fillMaxWidth().padding(start = Theme.edgeSpacing).heightIn(min = 52.dp), verticalAlignment = Alignment.CenterVertically) {
                    // The genre name in 15 regular: it is an entry, not a row with a title.
                    Text(g, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f))
                    Box(Modifier.size(44.dp).tapOn { e.startGenres = e.startGenres - g }, contentAlignment = Alignment.Center) {
                        Symbol(Glyph.CrossCircle, 17.dp, color = Theme.fontVeryQuiet, description = translated("Löschen"))
                    }
                }
            }
            if (e.startGenres.isNotEmpty()) SeparatorLine()
            Row(Modifier.fillMaxWidth().pressRow { open(Destination("genrewahl", translated("Genre hinzufügen"), "Genrewahl")) }
                    .padding(horizontal = Theme.edgeSpacing, vertical = 15.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Box(Modifier.width(Theme.characterColumn), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, 15.dp, color = Theme.accent, strength = Strength.Semibold) }
                Text(translated("Genre hinzufügen"), style = Theme.listTitle, color = Theme.accent)
            }
        }

        SettingGroup(translated("Filme und Serien")) {
            ChoiceRow(Glyph.BarFilled, translated("Fortschritt auf Kacheln"), an = e.progress) { e.progress = it }
            SeparatorLine()
            ChoiceRow(Glyph.Bookmark, translated("Merkliste"), translated("Auf Film- und Serienseiten"),
                      e.watchlist) { e.watchlist = it }
            SeparatorLine()
            ChoiceRow(Glyph.TextBlock, translated("Alphabet in Listen"), an = e.alphabet) { e.alphabet = it }
            SeparatorLine()
            ChoiceRow(Glyph.TextOutline, translated("Titel als Logo"), translated("Wenn dein Server eins hat"),
                      e.titleAsLogo) { e.titleAsLogo = it }
            SeparatorLine()
            // Device switch the core applies to every list (library, Home, search); same row as `AppearanceView.lists` on iOS.
            ChoiceRow(Glyph.Rectangles, translated("Leere Serien ausblenden"), translated("Serien ohne Folgen bleiben weg"),
                      e.hideEmptySeries) { e.hideEmptySeries = it; e.coreSwitchesChanged?.invoke() }
            SeparatorLine()
            ChoiceRow(Glyph.Rectangles, translated("Fehlende Folgen zeigen"),
                      translated("Folgen, die der Server kennt, die aber nicht da sind, bleiben ausgegraut"),
                      e.showMissingEpisodes) { e.showMissingEpisodes = it; e.coreSwitchesChanged?.invoke() }
            SeparatorLine()
            ChoiceRow(Glyph.Rectangles, translated("Folgenbild in Listen"),
                      translated("Folgen zeigen ihr eigenes Bild statt des Serienposters"),
                      e.episodeImagesInLists) { e.episodeImagesInLists = it; e.coreSwitchesChanged?.invoke() }
            SeparatorLine()
            ChoiceRow(Glyph.Rectangles, translated("Sammlungen im Querformat"), null,
                      e.landscapeCollections) { e.landscapeCollections = it; e.coreSwitchesChanged?.invoke() }
            // Only where the plugin was found on this server.
            if (e.watchersPlugin == "1") {
                SeparatorLine()
                ChoiceRow(Glyph.Person, translated("Gesehen von"), translated("Zeigt auf Titelseiten, wer einen Titel gesehen hat"),
                          e.watchersShow) { e.watchersShow = it }
            }
        }
        if (!app.isTv) LooksGroup(app)
    }
}

@Composable
private fun PresentationShape(symbol: Glyph, title: String, selected: Boolean, select: () -> Unit) {
    // Selected means white and surface, not color: the checkmark in white, the row on `erhoeht`.
    // The accent carries state, not rank among siblings.
    RowsLayout(symbol, title, null, Theme.font,
                 Modifier.background(if (selected) Theme.raised else Color.Transparent).tapOn(select)) {
        if (selected) Symbol(Glyph.Checkmark, 13.dp, color = Theme.font, strength = Strength.Semibold)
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
    SettingPage(syncPage?.title ?: translated("Allgemein"), back, trimFirstGroup = true) {
        // No downloads on TV: there is no storage to fill (tvOS).
        if (!app.isTv) OfflineGroup(app)
        // The design's server card: the name with the version below it, the reload mark checks the connection.
        SettingGroup(translated("Server")) {
            ValueRow(Glyph.Server, server?.first?.takeIf { it.isNotEmpty() } ?: app.serverName.value.orEmpty().ifEmpty { "Jellyfin" },
                      under = result ?: server?.second?.takeIf { it.isNotEmpty() }?.let { "Jellyfin $it" },
                      value = if (checks) translated("Moment…") else null, inPlace = true,
                      perform = if (checks) null else { {
                          checks = true
                          run.launch {
                              result = try {
                                  val o = JSONObject(withContext(Dispatchers.IO) { app.rk.serverInfo().await() })
                                  translated("Erreichbar — Jellyfin %@", o.optString("version"))
                              } catch (e: CancellationException) { throw e } catch (e: Exception) { errorString(app, e) }
                              checks = false
                          }
                      } })
            SeparatorLine()
            // Custom headers (issue #4). Only for servers behind a service like Cloudflare Access; everyone
            // else never enters here.
            val count = remember(app.accountSwitch.intValue) { org.json.JSONArray(app.ownHeaders(app.activeServer())).length() }
            ValueRow(Glyph.Keys, translated("Eigene Header"), translated("Für einen Dienst vor dem Server"),
                      value = if (count == 0) null else count.toString(), chevron = true) {
                open(Destination("eigenkoepfe", translated("Eigene Header"), "EigeneKoepfe"))
            }
            if (app.can("seerr")) {
                SeparatorLine()
                ValueRow(Glyph.SparkleSearch, "Seerr", translated("Anfragen, was noch nicht da ist"),
                          value = if (app.seerrConnected.value) translated("Verbunden") else null, chevron = true) {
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
        de.paulherter.swiftly.support.VersionLine(app, "${SwiftlyApplication.VersionRow} · Media3 1.9.4",
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 26.dp))
    }
}

/** Mirrors `GenreSelectionView`: the server's genres not yet on the home screen. A tap adds one. */
@Composable
fun GenreSelectionPage(app: SwiftlyApplication, back: () -> Unit) {
    val e = app.settings
    var all by remember { mutableStateOf<List<String>?>(null) }
    LaunchedEffect(Unit) {
        all = try {
            JSONArray(withContext(Dispatchers.IO) { app.rk.genres().await() }).let { a -> (0 until a.length()).map { a.getString(it) } }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    SettingPage(translated("Genre hinzufügen"), back) {
        val list = all ?: return@SettingPage
        val free = list.filter { it !in e.startGenres }
        if (free.isEmpty()) {
            // Two cases, two sentences: the server has none, or all are already there.
            Text(translated(if (list.isEmpty()) "Auf deinem Server sind keine Genres hinterlegt." else "Alle Genres stehen schon auf der Startseite."),
                 style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 8.dp))
        } else {
            SettingGroup(translated("Auf deinem Server")) {
                free.forEachIndexed { i, g ->
                    if (i > 0) SeparatorLine()
                    // The whole row is the button, without a chevron: it leads nowhere, it adds.
                    Box(Modifier.tapOn { e.startGenres = e.startGenres + g; back() }) { ValueRow(Glyph.Tag, g) }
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
    SettingPage(translated("Bibliothek hinzufügen"), back) {
        val list = free ?: return@SettingPage
        if (list.isEmpty()) {
            // Two cases, two sentences: the server has none, or all are already there.
            Text(translated(if (e.startLibraries.isEmpty()) "Auf deinem Server gibt es keine Bibliotheken." else "Alle Bibliotheken und Sammlungen stehen schon auf der Startseite."),
                 style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 8.dp))
        } else {
            SettingGroup(translated("Auf deinem Server")) {
                list.forEachIndexed { i, b ->
                    if (i > 0) SeparatorLine()
                    Box(Modifier.tapOn { e.startLibraries = e.startLibraries + b; back() }) {
                        ValueRow(if (b.collection) Glyph.Store else Glyph.Grid, b.name)
                    }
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
            SeparatorLine()
            ChoiceRow(Glyph.Funkeln, translated("Fledermäuse und Spinnennetz"),
                      looks.seasonEnd(look)?.let { translated("Bis %@ dabei. Farbe und Icon bleiben.", it) },
                      looks.effectsOn.value) { looks.setEffects(it) }
        }
        if (look.iconName != null) {
            SeparatorLine()
            ChoiceRow(Glyph.AppIcon, translated("App-Icon"), an = saved.optBoolean("icon", true)) { on ->
                looks.change { if (on) it.remove("icon") else it.put("icon", false) }
                looks.applyIcon(context)
            }
        }
    }
}
