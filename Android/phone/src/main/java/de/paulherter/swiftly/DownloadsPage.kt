package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.DownloadOrphans
import de.paulherter.swiftly.rustcore.downloadLanguageName
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.ui.composed
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.design.parts.SwiftlyWashKind
import de.paulherter.swiftly.design.parts.swiftlyWashFeedback
import de.paulherter.swiftly.design.smoothRoundRectPath
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.future.await
import android.net.Uri
import de.paulherter.swiftly.shared.PrimaryButton
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.runtime.getValue
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.*
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.swiftlyZoomSource
import de.paulherter.swiftly.design.SwiftlyVisibility
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook
import de.paulherter.swiftly.design.parts.SwiftlyActionListMenu
import de.paulherter.swiftly.design.parts.SwiftlyDownloadRow
import de.paulherter.swiftly.design.parts.SwiftlyDownloadTone
import de.paulherter.swiftly.design.parts.SwiftlyMenuEntry
import de.paulherter.swiftly.design.parts.SwiftlyPlayerCircle
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

private fun size(bytes: Long) = KernRules.downloadSize(bytes)

/**
 * Mirrors iOS `DownloadRing`: one symbol for all states. Downloading: an arc with a square (the
 * square means pause, not cancel; nothing is discarded here). Done: filled circle with an arrow,
 * not a checkmark, which belongs to "watched".
 */
@Composable
fun DownloadRing(p: DownloadItem?, mass: Dp = 28.dp,
                 /** The estimated progress between two reports, the same value as the number and bar beside it. */
                 shareNow: Double? = null) {
    val raw = if (p?.state == "laedt") shareNow ?: p.share else p?.share
    val share by animateFloatAsState((raw ?: 0.0).toFloat().coerceAtLeast(0.02f), SwiftlyMotion.glide(), label = "ring")
    Box(Modifier.size(mass), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val thin = 1.5.dp.toPx()
            val thick = 2.dp.toPx()
            val r = size.minDimension / 2
            when (p?.state) {
                null -> drawCircle(Theme.fontQuiet, r - thin / 2, style = Stroke(thin))
                "wartet" -> drawCircle(Theme.fontVeryQuiet, r - thick / 2,
                    style = Stroke(thick, pathEffect = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 4.dp.toPx()))))
                "laedt", "angehalten" -> {
                    // Same track as `ProgressBar`: white 30 %, the length of the whole.
                    drawCircle(SwiftlyTokens.Colors.ringTrack.color, r - thick / 2, style = Stroke(thick))
                    drawArc(if (p.state == "laedt") Theme.accent else Theme.fontQuiet, -90f, 360f * share, false,
                            topLeft = Offset(thick / 2, thick / 2), size = Size(size.width - thick, size.height - thick),
                            style = Stroke(thick, cap = StrokeCap.Round))
                    if (p.state == "laedt") {
                        val k = size.minDimension * 0.32f
                        // The square means pause, not cancel; accent color like the arc.
                        drawPath(smoothRoundRectPath(Offset((size.width - k) / 2, (size.height - k) / 2), Size(k, k), 1.5.dp.toPx()), Theme.accent)
                    }
                }
                "fertig" -> drawCircle(Theme.accent, r)
                // `error`, not `warning`: an aborted download went wrong.
                "fehler" -> drawCircle(Theme.error, r - thick / 2, style = Stroke(thick))
            }
        }
        when (p?.state) {
            // Mirrors `image(...)` on iPhone: semibold, arrow and exclamation mark 13, pause and play 11.
            null -> Symbol(Glyph.ArrowDown, 13.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Laden"))
            "wartet" -> Symbol(Glyph.Pause, 11.dp, color = Theme.fontVeryQuiet, strength = Strength.Semibold, description = translated("Wartet"))
            "laedt" -> Box(Modifier.semantics { contentDescription = translated("Lädt, anhalten") })
            "angehalten" -> Symbol(Glyph.Play, 11.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Angehalten, fortsetzen"))
            "fertig" -> Symbol(Glyph.ArrowDown, 13.dp, color = Theme.reason, strength = Strength.Semibold, description = translated("Geladen, entfernen"))
            "fehler" -> Symbol(Glyph.Exclamation, 13.dp, color = Theme.error, strength = Strength.Semibold, description = translated("Fehlgeschlagen, erneut versuchen"))
        }
    }
}

/** The ring with a 44 dp touch area; smaller is not tappable. */
@Composable
private fun RingButton(app: SwiftlyApplication, p: DownloadItem?, mass: Dp = 28.dp, shareNow: Double? = null, create: () -> Unit = {}) {
    // Start, pause, resume: a haptic tick on tap, like any other button with consequences.
    val jerk = rememberJerk()
    Box(Modifier.size(44.dp).tapOn { jerk(Jerk.Lightweight); app.downloads.paintTap(p, create) }, contentAlignment = Alignment.Center) {
        DownloadRing(p, mass, shareNow)
    }
}

/**
 * Mirrors `LoadSheet`, shown before every start. Which of the three layouts applies is decided by
 * `DownloadRules.slot` and `mayLoad`, not by the sheet. A movie picks its quality here
 * (`qualitySelect`); a series brings it from the download choice.
 */
fun loadSheetShow(app: SwiftlyApplication, newOne: List<DownloadItem>, images: Map<String, String>, title: String,
                    qualitySelect: Boolean = false) {
    val v = app.downloads
    val free = v.free()
    val slot = JSONObject(KernRules.downloadSpace(newOne.sumOf { it.bytes }, free, DownloadItem.list(v.entries.value)))
    val header = if (slot.getBoolean("reicht")) translated("%@ laden", title) else translated("Nicht genug Platz")
    app.sheet.value = SheetRequest(header, emptyList(), null, content = { close ->
        LoadContent(app, newOne, images, free, qualitySelect, close)
    }) {}
}

@Composable
private fun LoadContent(app: SwiftlyApplication, original: List<DownloadItem>, images: Map<String, String>,
                       free: Long, qualitySelect: Boolean, close: () -> Unit) {
    val v = app.downloads
    var choice by remember { mutableStateOf("original") }
    // The items in the chosen quality: Matroska and estimated size once converting.
    val selectable = app.settings.downloadQualitySelectable
    // **The audio tracks of a film**, to choose one before loading. A series brings its choice from the selection.
    var offer by remember { mutableStateOf(AudioOffer.none) }
    LaunchedEffect(Unit) {
        if (qualitySelect && selectable && original.size == 1)
            offer = audioOfferRead(runCatching { app.rk.downloadAudioOptions(arrayOf(original[0].id), app.settings.audioLanguage).await() }.getOrNull())
    }
    var audioChosen by remember { mutableStateOf<String?>(null) }
    val audioSelect = qualitySelect && selectable && offer.offered
    val audio = audioChosen ?: offer.preset
    // The items in the chosen quality and audio: Matroska and estimated size once converting.
    val newOne = remember(choice, audio, audioSelect) {
        val base = if (!qualitySelect || choice == "original") original
        else JSONArray(KernRules.downloadInQuality(DownloadItem.list(original), choice)).let { a ->
            (0 until a.length()).map { DownloadItem.read(a.getJSONObject(it)) }
        }
        if (!audioSelect) base
        else JSONArray(app.rk.downloadWithAudio(DownloadItem.list(base), audio)).let { a ->
            (0 until a.length()).map { DownloadItem.read(a.getJSONObject(it)) }
        }
    }
    val bytes = newOne.sumOf { it.bytes }
    // Built by the server: the size is an estimate. Converted, not only cut down to one audio track.
    val converted = newOne.any { it.streamed }
    val recomputed = newOne.any { it.converted }
    val slot = remember(bytes) { JSONObject(KernRules.downloadSpace(bytes, free, DownloadItem.list(v.entries.value))) }
    val offered = remember(selectable) {
        qualitiesRead(KernRules.downloadQualities(selectable, JSONArray(original.map { JSONArray(listOf(it.bytes, it.runtimeTicks ?: 0L)) }).toString()))
    }
    val selectionShow = qualitySelect && selectable && offered.size > 1
    /** The size with "≈" when estimated. */
    fun sizeText(b: Long) = (if (converted) "≈ " else "") + size(b)
    @Composable fun audioRow() {
        SheetPickRow(Glyph.Speaker, translated("Ton")) { AudioBadge(audio, offer.options) { audioChosen = it } }
    }
    @Composable fun qualityRow() {
        SheetPickRow(Glyph.Funkeln, translated("Qualität")) {
            QualityBadge(choice, offered, true,
                               size = { q -> original.sumOf { KernRules.downloadEstimated(q, it.bytes, it.runtimeTicks ?: 0L) } }) { choice = it }
        }
    }
    val load = { v.insert(newOne, images) }
    Column(Modifier.padding(top = 4.dp, bottom = 16.dp)) {
        when {
            !slot.getBoolean("reicht") -> {
                SheetRow(Glyph.Drive, translated("Diese Datei"), sizeText(bytes))
                // The obvious way out is a smaller version; if that is enough, the sheet switches.
                if (selectionShow) qualityRow()
                if (audioSelect) audioRow()
                SheetRow(Glyph.Drive, translated("Frei auf dem Gerät"), size(free), cautionary = true)
                if (slot.getBoolean("reichtNachAufraeumen")) {
                    SheetRow(Glyph.CheckmarkCircle, translated("Gesehene Titel"), size(slot.getLong("entbehrlichBytes")))
                    ButtonRail {
                        LoadButton(translated("Gesehene entfernen und laden"), true) {
                            close()
                            val distance = slot.getJSONArray("entbehrlich").let { a -> (0 until a.length()).map { a.getString(it) } }
                            v.remove(distance)
                            load()
                        }
                        LoadButton(translated("Abbrechen"), false, perform = close)
                    }
                } else {
                    SheetHint(translated("Auch nach dem Entfernen der gesehenen Titel reicht der Platz nicht. In den Einstellungen unter Offline steht, was belegt ist."))
                    ButtonRail { LoadButton(translated("Verstanden"), false, perform = close) }
                }
            }
            !v.mayLoad() -> {
                SheetRow(Glyph.Drive, translated("Größe"), sizeText(bytes))
                SheetRow(Glyph.WlanFrom, translated("Kein WLAN"), translated("Mobilfunk"), cautionary = true)
                ButtonRail {
                    LoadButton(translated("In die Warteschlange"), true) { close(); load() }
                    LoadButton(translated("Jetzt über Mobilfunk laden"), false) {
                        close(); app.settings.onlyOverWLAN = false; load()
                    }
                }
                SheetHint(translated("Der Download startet von selbst, sobald WLAN da ist."))
            }
            else -> {
                SheetRow(Glyph.Drive, translated("Größe"), sizeText(bytes))
                if (selectionShow) qualityRow()
                else {
                    // If the series comes converted from the choice, the tier is shown first.
                    val q = newOne.firstOrNull()?.takeIf { it.converted }?.let { KernRules.downloadBadge(it.quality.orEmpty()) }
                    val c = newOne.singleOrNull()?.container?.uppercase()
                    listOfNotNull(q, c).takeIf { it.isNotEmpty() }?.let { SheetRow(Glyph.Funkeln, translated("Qualität"), it.joinToString(" · ")) }
                }
                // A series brings the language along from its selection; a film chooses here.
                if (audioSelect) audioRow()
                else newOne.firstOrNull()?.takeIf { it.audioIndex != null }?.audioLanguage?.let {
                    SheetRow(Glyph.Speaker, translated("Ton"), downloadLanguageName(it, java.util.Locale.getDefault().toLanguageTag()))
                }
                SheetRow(Glyph.Drive, translated("Danach frei"), size(slot.getLong("freiDanach")))
                ButtonRail { LoadButton(translated("Laden"), true) { close(); load() } }
                if (recomputed) SheetHint(translated("Der Server wandelt die Datei beim Laden um. Die Größe ist geschätzt, Untertitel kommen als eigene Dateien mit."))
                else if (converted) SheetHint(translated("Der Server legt die Datei beim Laden mit nur einer Tonspur an. Die Größe ist geschätzt, Untertitel kommen als eigene Dateien mit."))
                else SheetHint(translated("Swiftly lädt die Originaldatei, in derselben Qualität wie beim Streamen."))
            }
        }
    }
}

/** `LoadSheet.detail`: the symbol, the label (15) and the value on the right, 52 high, the sheet's hairline over it edge to edge. */
@Composable
private fun SheetRow(glyph: Glyph, title: String, value: String, cautionary: Boolean = false) {
    Box(Modifier.fillMaxWidth()) {
        de.paulherter.swiftly.design.parts.SwiftlySheetLine()
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Theme.edgeSpacing).padding(vertical = SwiftlyTokens.Spacing.md.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            val ink = if (cautionary) Theme.warning else Theme.font
            Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { Symbol(glyph, Theme.rowTitleSize.value.dp, color = ink) }
            Text(title, style = Theme.body, color = ink, modifier = Modifier.weight(1f))
            Text(value, style = Theme.body.copy(fontFeatureSettings = "tnum"), color = Theme.font)
        }
    }
}

/** The quality and sound rows: the same line with the choice on the right (`qualityRow`, `audioRow`). */
@Composable
private fun SheetPickRow(glyph: Glyph, title: String, pick: @Composable () -> Unit) {
    Box(Modifier.fillMaxWidth()) {
        de.paulherter.swiftly.design.parts.SwiftlySheetLine()
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = Theme.edgeSpacing).padding(vertical = SwiftlyTokens.Spacing.xs.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            Box(Modifier.width(20.dp), contentAlignment = Alignment.Center) { Symbol(glyph, Theme.rowTitleSize.value.dp, color = Theme.font) }
            Text(title, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f))
            pick()
        }
    }
}

@Composable
private fun ButtonRail(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.md.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), content = content)
}

/** `LoadSheet.button`: the primary (filled) or secondary button, text only. */
@Composable
private fun LoadButton(text: String, main: Boolean, perform: () -> Unit) {
    de.paulherter.swiftly.design.parts.SwiftlyButton(text, de.paulherter.swiftly.design.parts.SwiftlyButtonStyle(
        if (main) de.paulherter.swiftly.design.parts.SwiftlyButtonMode.Primary else de.paulherter.swiftly.design.parts.SwiftlyButtonMode.Secondary,
        look = AppLogin.buttons), perform, Modifier.fillMaxWidth())
}

@Composable
private fun SheetHint(text: String) {
    Text(text, style = Theme.caption, color = Theme.fontQuiet,
        modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.sm.dp))
}

private data class DownloadGroup(val id: String, val title: String, val bytes: Long, val seriesIdentifier: String?, val episodes: List<String>)

private fun groupsRead(json: String): List<DownloadGroup> = JSONArray(json).let { a ->
    (0 until a.length()).map { i ->
        val o = a.getJSONObject(i)
        DownloadGroup(o.getString("id"), o.getString("titel"), o.optLong("bytes"), o.fieldText("serienId"),
                       o.getJSONArray("folgen").let { f -> (0 until f.length()).map { f.getString(it) } })
    }
}

private fun rung(p: DownloadItem) = KernRules.downloadQualityName(p.quality.orEmpty())

/** Like `Downloadzeile.subline`: episode or runtime, then the state. Downloading and errors replace everything. */
private fun subline(p: DownloadItem, loaded: Long = p.loaded): String {
    val parts = mutableListOf<String>()
    // Translated: German "F" for Folge, English "E" for episode. Was hard-coded "F", even in English.
    if (p.season != null && p.episode != null) parts += translated("S%d F%d", p.season, p.episode)
    else p.runtimeTicks?.takeIf { it >= 600_000_000L }?.let { parts += translated("%lld Min.", (it / 600_000_000L).toInt()) }
    when (p.state) {
        // Fixed unit, fixed digits (`DownloadRules.progress`): `size` switched mid-download from
        // "845 MB" to "1 GB" and "1,01 GB", and the row changed width at every step. When
        // converting, the end is estimated, so "≈" precedes it.
        "laedt" -> return JSONArray(KernRules.downloadProgress(loaded, p.bytes)).let { f ->
            translated("%@ von %@", f.getString(0), (if (p.streamed) "≈ " else "") + f.getString(1))
        }
        "wartet" -> { parts += translated("wartet"); if (p.converted) parts += rung(p) }
        "angehalten" -> { parts += translated("angehalten"); if (p.converted) parts += rung(p) }
        "fehler" -> return p.reason?.let { translated(it) } ?: translated("Fehlgeschlagen")
        else -> {
            parts += size(p.bytes)
            // The chosen tier is shown where the container is otherwise shown.
            if (p.converted) parts += rung(p) else p.container?.let { parts += it.uppercase() }
            // Quiet, no error color: the file is still running.
            if (!p.stillOnTheServer) parts += translated("nicht mehr auf dem Server")
        }
    }
    return parts.joinToString(" · ")
}


/**
 * Mirrors `DownloadsView`. On top what is still running, below what is on the device; a series is
 * one row. Removal goes through "Edit", not swiping: running items are selectable too, and so is
 * a series as a whole. The storage bar deliberately has no fixed upper limit.
 */
/** The rows for files no list entry claims (u2-1b): offered again, or listed for cleanup. */
internal fun LazyListScope.orphanItems(orphans: DownloadOrphans, offerAgain: () -> Unit, removeUnknown: () -> Unit) {
    if (orphans.offers.isNotEmpty()) {
        item(key = "waisen-wieder") {
            OrphanRow(translated("Fertige Downloads gefunden"),
                translated("Die Dateien sind noch da, nur die Liste kennt sie nicht mehr."),
                translated("Wieder aufnehmen")) { offerAgain() }
        }
    }
    if (orphans.unknown.isNotEmpty()) {
        item(key = "waisen-unbekannt") {
            OrphanRow(translated("Unbekannte Dateien entfernen"),
                translated("Diese Dateien liegen im Download-Ordner, aber in deiner Liste fehlt der Eintrag dazu."),
                translated("Entfernen")) { removeUnknown() }
        }
    }
}

/** "Nothing loaded yet" when the list is empty. */
@Composable
internal fun DownloadsEmptyState(entriesEmpty: Boolean, orphans: DownloadOrphans) {
    // Files the core found without an entry are rows of their own; the page is not "empty" then.
    if (entriesEmpty && orphans.offers.isEmpty() && orphans.unknown.isEmpty()) {
        EmptyState(Glyph.LoadCircle, translated("Noch nichts geladen"),
            translated("Lad was runter, bevor der Zug ins Funkloch fährt."))
    }
}

/** A row for files no list entry claims: title, one line why, one button. Nothing is deleted from here without the dialog. */
@Composable
private fun OrphanRow(title: String, explain: String, button: String, onClick: () -> Unit) {
    // The page margin of the title and the other rows (it sat at x = 0).
    Row(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, style = Theme.listTitle, color = Theme.font)
            Text(explain, style = Theme.small, color = Theme.fontQuiet)
        }
        Spacer(Modifier.width(SwiftlyTokens.Spacing.md.dp))
        TextButton(onClick = onClick) { Text(button, style = Theme.listTitle, color = Theme.accent) }
    }
}

/**
 * The download list. A tab (`back == null`) is a `TabPage` with the storage bar under the title; pushed from the profile (`back` set, Live TV took the
 * tab's slot) it is a `Subpage` with edit on the right (iOS `DownloadsView(subpage:)`).
 */
@Composable
fun DownloadsPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: (() -> Unit)? = null) {
    val v = app.downloads
    val all = v.entries.value
    val orphans = v.orphans.value
    var confirmUnknown by remember { mutableStateOf(false) }
    val ongoing = all.filter { it.state != "fertig" }.sortedBy { it.created }
    val finished = all.filter { it.state == "fertig" }
    val groups = remember(finished) { groupsRead(KernRules.downloadGroups(DownloadItem.list(finished))) }
    var edit by remember { mutableStateOf(false) }
    var selected by remember { mutableStateOf(emptySet<String>()) }
    LaunchedEffect(all.isEmpty()) { if (all.isEmpty()) { edit = false; selected = emptySet() } }
    val network = v.network.value
    fun toggle(ids: List<String>) { selected = if (ids.all { it in selected }) selected - ids.toSet() else selected + ids }

    val list = rememberLazyListState()
    ToTopEffect(list)
    val density = LocalDensity.current
    val offset by remember {
        derivedStateOf { if (list.firstVisibleItemIndex > 0) 100f else list.firstVisibleItemScrollOffset / density.density }
    }

    // Nothing is deleted without this question (`DownloadOrphanBlock`).
    CompositionLocalProvider(LocalSwiftlySheetLook provides appSheetLook()) {
        SwiftlyActionListMenu(confirmUnknown, { confirmUnknown = false }, translated("%lld Dateien löschen? Das geht nicht rückgängig.", orphans.unknown.size),
            listOf(SwiftlyMenuEntry(translated("Löschen"), destructive = true, action = { v.removeUnknownFiles() })))
    }
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
    val editTrailing: @Composable () -> Unit = { if (all.isNotEmpty()) EditButton(edit, glass = back != null) { edit = it; if (!it) selected = emptySet() } }
    // No usage under the title: the same information is at the storage bar.
    val cacheBelow: @Composable (Float) -> Unit = { if (all.isNotEmpty()) Box(Modifier.padding(top = 12.dp)) { CacheBar(all.sumOf { it.bytes }, remember(all) { v.free() }) } }
    // The page zooms out of the row's picture (iOS `zoomID`).
    val pick = de.paulherter.swiftly.design.parts.swiftlyZoomPick()
    val body: @Composable (androidx.compose.ui.unit.Dp) -> Unit = { headerDp ->
        // The empty state lives inside the page body, under the header: as a sibling above the whole page it caught the touches meant for the profile picture.
        Box(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize().areaContent(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list,
                   contentPadding = PaddingValues(top = headerDp, bottom = if (edit) maxOf(84.dp + LocalBarRoom.current, LocalTabRoom.current) else if (back != null) 24.dp + LocalHeaderRestRoom.current else LocalTabRoom.current + 12.dp)) {
            if (ongoing.isNotEmpty()) {
                item(key = "kopf-laufend") {
                    GroupsTitle(translated(if (network) "Lädt gerade" else "Wartet auf Netz"), Modifier.padding(top = 4.dp))
                }
                items(ongoing, key = { "l-" + it.id }, contentType = { "zeile" }) { p ->
                    DownloadRow(app, p, v.imageFile(p.id), p.art == "folge", edit, p.id in selected,
                        perform = if (edit) { { toggle(listOf(p.id)) } } else null,
                        modifier = rowMoves())
                }
            }
            orphanItems(orphans, offerAgain = { v.offerAgain() }, removeUnknown = { confirmUnknown = true })
            if (groups.isNotEmpty()) {
                // No heading above the downloaded items. It used to say "On the device", but on the downloads
                // page everything is on the device, so it said nothing. The gap to "Downloading" above stays.
                item(key = "abstand-geraet") { Spacer(Modifier.height(if (ongoing.isEmpty()) 4.dp else 26.dp)) }
                items(groups, key = { "g-" + it.id }, contentType = { "zeile" }) { g ->
                    val sid = g.seriesIdentifier
                    val first = all.firstOrNull { it.id == g.episodes.firstOrNull() }
                    // The JNI call and the JSON run per membership change, not per progress tick.
                    val shared = remember(g.episodes, all.size) {
                        KernRules.downloadShared(DownloadItem.list(all.filter { it.id in g.episodes }))
                    }
                    if (sid != null && first != null) {
                        // One row in both positions, no swap, so it slides with the others.
                        // The series' own page (DownloadsView.swift:642). Without network the page of what is on the device, at once.
                        DownloadRow(app, first, v.imageFile(sid), false, edit, g.episodes.all { it in selected }, zoomId = sid,
                            perform = { if (edit) toggle(g.episodes) else {
                                pick?.note(DownloadsZoomRow, sid)
                                open(Destination(sid, g.title, if (network) "Series" else "Downloadserie"))
                            } },
                            group = g.title to (translated("%lld Folgen", g.episodes.size) + " · " + size(g.bytes)
                                + shared.let { if (it.isEmpty()) "" else " · $it" }),
                            modifier = rowMoves())
                    } else if (first != null) {
                        // The title page (DownloadsView.swift:632). An episode without its series has no page to open and plays.
                        DownloadRow(app, first, v.imageFile(first.id), first.art == "folge", edit, first.id in selected, zoomId = first.id,
                            perform = {
                                if (edit) toggle(listOf(first.id))
                                else if (first.art == "folge") app.play.value = PlayRequest(first.id, first.resumeFrom)
                                else { pick?.note(DownloadsZoomRow, first.id); open(Destination(first.id, first.title, "Movie")) }
                            },
                            modifier = rowMoves())
                    }
                }
            }
        }
        DownloadsEmptyState(all.isEmpty(), orphans)
        }
    }
    if (back == null) TabPage(app, translated("Downloads"), { offset }, open, trailing = editTrailing, below = cacheBelow, content = body)
    else Subpage(PushedTitle(translated("Downloads"), back), { offset }, right = editTrailing, below = cacheBelow, rest = list, content = body)
    if (edit) {
        DeleteBar(app, selected, Modifier.align(Alignment.BottomCenter)) {
            v.remove(selected)
            selected = emptySet()
            edit = false
        }
    }
    }
}

/**
 * Mirrors `DownloadsEditToggle`: pencil and cross at the top right, on the download list and on the page of a downloaded series.
 * On a tab the bare header symbol (22, the cross in the accent); [glass] on a pushed page: the round disc like its way back.
 */
@Composable
internal fun EditButton(edit: Boolean, glass: Boolean, setDown: (Boolean) -> Unit) {
    val label = translated(if (edit) "Fertig" else "Bearbeiten")
    if (glass) Box(Modifier.size(SwiftlyTokens.Size.controlHeight.dp), contentAlignment = Alignment.Center) {
        SwiftlyPlayerCircle(if (edit) "xmark" else "pencil.fill", label, AppIcons, onClick = { setDown(!edit) })
    }
    else Box(Modifier.size(SwiftlyTokens.Size.controlHeight.dp).tapOn { setDown(!edit) }, contentAlignment = Alignment.Center) {
        Symbol(if (edit) Glyph.Cross else Glyph.Pencil, Theme.actionSymbol,
               color = if (edit) Theme.accent else Theme.font, filled = !edit, description = label)
    }
}

/**
 * Mirrors `DeleteBar`: the main button at full width, disabled while nothing is selected;
 * before it, the sheet with "Remove". "Remove 3 · 7.42 GB".
 */
@Composable
internal fun DeleteBar(app: SwiftlyApplication, selected: Set<String>, modifier: Modifier, remove: () -> Unit) {
    val jerk = rememberJerk()
    val bytes = app.downloads.entries.value.filter { it.id in selected }.sumOf { it.bytes }
    val title = translated("%lld entfernen", selected.size) + " · " + size(bytes)
    // On a tab the button stands above the tab bar's strip (iOS `stripHeight + 8`), wide and on a pushed page 8 above the edge.
    val strip = if (LocalWide.current) 0.dp else (LocalBarRoom.current - SwiftlyTokens.Spacing.md.dp).coerceAtLeast(0.dp)
    Box(modifier.fillMaxWidth().background(Theme.reason)
            .padding(horizontal = Theme.edgeSpacing).padding(bottom = strip + SwiftlyTokens.Spacing.sm.dp)) {
        PrimaryButton(title, released = selected.isNotEmpty()) {
            app.sheet.value = SheetRequest(title, listOf(Choice("weg", translated("Entfernen"))), null,
                                          mapOf("weg" to Glyph.Papierkorb), cautionary = setOf("weg")) { jerk(Jerk.Medium); remove() }
        }
    }
}

/**
 * Mirrors `cacheBar`, instead of an upper limit: our share in the accent, free space in
 * `erhoeht`, together the whole capsule. 6 high.
 */
@Composable
private fun CacheBar(used: Long, free: Long) {
    val whole = (used + free.coerceAtLeast(0)).coerceAtLeast(1).toFloat()
    val own = (used / whole).coerceIn(0f, 1f)
    Row(Modifier.fillMaxWidth().height(6.dp).clip(CircleShape).clearAndSetSemantics {}) {
        if (own > 0f) Box(Modifier.weight(own).fillMaxHeight().background(Theme.accent))
        if (own < 1f) Box(Modifier.weight(1f - own).fillMaxHeight().background(Theme.raised))
    }
}

/**
 * One clock for all downloading rows. It runs only while at least one row is visibly downloading
 * (the list builds only visible rows), and only on the main thread: registered and unregistered
 * from `DisposableEffect`.
 */
private object DownloadTick {
    val strike = mutableLongStateOf(0L)
    private var user = 0
    private var run: kotlinx.coroutines.Job? = null
    private val section = kotlinx.coroutines.MainScope()
    fun an() { if (user++ == 0) run = section.launch { while (true) { delay(250); strike.longValue++ } } }
    fun from() { if (--user == 0) { run?.cancel(); run = null } }
}

/**
 * The row's image, `null` while its file is not there. The image loader does not ask twice for the same file, so a row drawn before
 * the image was fetched stayed empty; from nothing to a file is a change it sees. [arrived] counts the images that came in.
 */
@Composable
internal fun rememberRowImage(file: File, arrived: Int): File? = remember(file, arrived) { file.takeIf { it.exists() } }

/**
 * Mirrors `Downloadzeile`: still 116 x 65 (landscape) or poster 64 x 96, spacing 12, title 15
 * semibold on one line, sub-line 12 with tabular digits in the state color, below it the shared
 * `ProgressBar` as a capsule. Vertical padding 10.
 *
 * While downloading the row keeps counting, four times a second on one clock for all rows
 * (`DownloadTick`). A loop per row at 30 ticks per second meant six loops with a JNI call and a
 * recomposition per frame for six downloads, for a number nobody reads that fast. The manager
 * reports at most once a second; in between `ProgressEstimator` in the core keeps
 * estimating. Number, bar and ring read the same value. Estimating happens only while bytes
 * really arrive: paused, waiting, failed or offline, the number is shown immediately.
 *
 * In edit mode the circle slides in from the left and pushes the row ahead of it, with the sheet
 * curve and for all rows at once; with reduced motion it is a cross-fade.
 */
@Composable
private fun DownloadRow(app: SwiftlyApplication, p: DownloadItem, image: File, landscape: Boolean,
                          edit: Boolean, selected: Boolean, perform: (() -> Unit)?, lengthy: (() -> Unit)? = null,
                          /** Title and sub-line when the row stands for a whole series. */
                          group: Pair<String, String>? = null, /** The row's picture is where its page zooms out of. */ zoomId: String? = null,
                          modifier: Modifier = Modifier) {
    val comesWas = group == null && p.state == "laedt" && app.downloads.network.value
    DisposableEffect(p.id, comesWas) {
        if (comesWas) DownloadTick.an() else KernRules.downloadEstimatorHalt(p.id)
        onDispose { if (comesWas) DownloadTick.from() }
    }
    val loaded = when {
        // Reading the tick ties the row to the clock: it recomposes on every tick, otherwise not.
        comesWas -> { DownloadTick.strike.longValue; KernRules.downloadEstimatorValue(p.id, p.loaded) }
        group == null && (p.state == "angehalten" || p.state == "laedt") -> maxOf(KernRules.downloadEstimatorValue(p.id, p.loaded), p.loaded)
        else -> p.loaded
    }
    val share = if (p.bytes > 0) (loaded.toDouble() / p.bytes).coerceIn(0.0, 1.0) else p.share
    val running = group == null && (p.state == "laedt" || p.state == "angehalten")
    SwiftlyDownloadRow(
        title = group?.first ?: p.title, line = group?.second ?: subline(p, loaded),
        modifier = modifier.fillMaxWidth().dim(perform, lengthy).padding(horizontal = Theme.edgeSpacing),
        tone = if (group != null) SwiftlyDownloadTone.Quiet else when (p.state) {
            "laedt" -> SwiftlyDownloadTone.Loading
            "fehler" -> SwiftlyDownloadTone.Failed
            else -> SwiftlyDownloadTone.Quiet
        },
        share = if (running) share?.toFloat() else null,
        thumb = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                // The part's own mark only fades; here it slides in and pushes the row ahead of it.
                SwiftlyVisibility(edit,
                    enter = expandHorizontally(Motion.sheet(), Alignment.Start) + slideInHorizontally(Motion.sheet()) { -it } + fadeIn(Motion.sheet()),
                    exit = shrinkHorizontally(Motion.sheet(), Alignment.Start) + slideOutHorizontally(Motion.sheet()) { -it } + fadeOut(Motion.sheet())) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Symbol(if (selected) Glyph.CheckmarkCircleFilled else Glyph.Ring, SwiftlyTokens.TypeScale.headingCategory.size.dp,
                               color = if (selected) Theme.accent else Theme.fontVeryQuiet, strength = Strength.Semibold)
                        Spacer(Modifier.width(SwiftlyTokens.Spacing.md.dp))
                    }
                }
                // Watched as in the episode list, also offline: the state is stored in the item. Only on a
                // single row; a series row stands for many episodes.
                val watched = group == null && p.watched
                val picture = rememberRowImage(image, app.downloads.imagesArrived.intValue)
                Box(Modifier.size(if (landscape) Theme.episodeWidth else 64.dp, if (landscape) Theme.episodeHeight else 96.dp)
                        .then(if (zoomId != null) Modifier.swiftlyZoomSource(zoomId, DownloadsZoomRow) else Modifier)
                        .clip(smoothRoundedShape(SwiftlyTokens.Radius.thumb.dp)).background(Theme.area), contentAlignment = Alignment.Center) {
                    if (picture == null) Symbol(if (landscape) Glyph.Tv else Glyph.Film, Theme.actionSymbol, color = Theme.font)
                    else ServerPicture(model = picture, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
                    if (watched) WatchedCheckmark()
                }
            }
        },
        trailing = {
            if (group != null) Symbol(Glyph.AngleRight, 13.dp, color = Theme.font)
            else Box {
                SwiftlyVisibility(!edit,
                    enter = expandHorizontally(Motion.sheet(), Alignment.End) + fadeIn(Motion.sheet()),
                    exit = shrinkHorizontally(Motion.sheet(), Alignment.End) + fadeOut(Motion.sheet())) {
                    RingButton(app, p, shareNow = share)
                }
            }
        })
}

/** The list's name for the zoom into a page (`swiftlyZoomSource`). */
private const val DownloadsZoomRow = "downloads"

/** How the rows of the list come, go and close up (iOS `Theme.reveal` on the list). */
private fun LazyItemScope.rowMoves(): Modifier = Modifier.animateItem(Motion.reveal(), Motion.reveal(), Motion.reveal())

/**
 * Mirrors `SelectionTap` + `Abdunkeln`: no gray surface. Tapping here only selects or plays; the
 * content dims briefly (`SwiftlyWashPressStyle(.dim)`), which is enough feedback. Without an action the row stays still.
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
private fun Modifier.dim(perform: (() -> Unit)?, lengthy: (() -> Unit)?): Modifier = composed {
    val source = remember { MutableInteractionSource() }
    val an = perform != null
    swiftlyWashFeedback(source, if (an) SwiftlyWashKind.Dim else SwiftlyWashKind.Still)
        .combinedClickable(source, null, enabled = an || lengthy != null, onLongClick = lengthy, onClick = { perform?.invoke() })
}

/** Downloaded episodes in play order: the core rule (`KernRules.downloadEpisodeOrder`), not a sort of our own. */
internal fun inPlayOrder(own: List<DownloadItem>): List<DownloadItem> {
    if (own.size < 2) return own
    val order = JSONArray(KernRules.downloadEpisodeOrder(DownloadItem.list(own))).let { a -> List(a.length()) { a.getString(it) } }
    return own.sortedBy { order.indexOf(it.id) }
}

/**
 * Mirrors `DownloadSeriesView`: the series on the device, as a detail page. Big picture on top with
 * name and "N episodes · X GB", a play button, below it the episodes by season. Built from the
 * series page blocks (`Hero`, `PlayButton`, `DetailHeader`), no design of its own.
 *
 * Everything comes from disk, since there may be no network: the picture is the saved header
 * image of the series, else the landscape image of the next episode, else the poster. If an
 * older download lacks the header image, it is fetched once when online.
 *
 * Three ways to remove: swipe left, long press ("Remove download"), or Edit at the top with
 * selection circles and the button at the bottom, as in the list. When the last episode is gone
 * the page goes back.
 */
@Composable
fun DownloadSeriesPage(app: SwiftlyApplication, target: Destination, back: () -> Unit) {
    val v = app.downloads
    // Play order is the core rule (`KernRules.downloadEpisodeOrder`), not a sort of our own.
    val episodes = inPlayOrder(v.entries.value.filter { it.seriesIdentifier == target.id })
    LaunchedEffect(episodes.isEmpty()) { if (episodes.isEmpty()) back() }
    var edit by remember { mutableStateOf(false) }
    var selected by remember { mutableStateOf(emptySet<String>()) }
    var caughtUp by remember { mutableStateOf<File?>(null) }

    // `DownloadRules.nextEpisode`: the first unwatched finished one, otherwise from the start.
    val next = remember(episodes) { JSONObject(KernRules.downloadNextEpisode(DownloadItem.list(episodes))) }
    val nextEpisode = episodes.firstOrNull { it.id == next.fieldText("id") }
    // Read here, so the header looks again when an image comes in after the page was drawn.
    v.imagesArrived.intValue
    val headerImage = caughtUp ?: v.headerImage(target.id)
        ?: (nextEpisode ?: episodes.firstOrNull())?.let { p -> v.imageFile(p.id).takeIf { it.exists() } }
        ?: v.imageFile(target.id).takeIf { it.exists() }
    val detail = translated("%lld Folgen", episodes.size) + " · " + size(episodes.sumOf { it.bytes })

    LaunchedEffect(target.id) {
        if (v.headerImage(target.id) != null) return@LaunchedEffect
        val address = runCatching { app.rk.downloadHeaderImage(target.id, app.headerImageWidth()).await() }.getOrNull()
        if (!address.isNullOrEmpty()) caughtUp = v.headerImageCatchUp(target.id, address)
    }

    fun remove(ids: Collection<String>) { v.remove(ids) }
    fun toggle(id: String) { selected = if (id in selected) selected - id else selected + id }

    val list = rememberLazyListState()
    val density = LocalDensity.current
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        LazyColumn(Modifier.fillMaxSize(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list,
                   contentPadding = PaddingValues(bottom = if (edit) 84.dp else 32.dp)) {
            item(key = "held") {
                Hero(headerImage?.let { Uri.fromFile(it).toString() }, target.name, detail)
            }
            item(key = "knopf") {
                Box(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 14.dp, bottom = 22.dp)) {
                    PlayButton(Glyph.Play, next.fieldText("knopftext") ?: translated("Abspielen"),
                               an = nextEpisode != null, main = true) {
                        // At the saved position, the same with and without network.
                        nextEpisode?.let { app.play.value = PlayRequest(it.id, it.resumeFrom) }
                    }
                }
            }
            episodes.groupBy { it.season }.forEach { (number, season) ->
                if (number != null) item(key = "s-$number") {
                    GroupsTitle(translated("Staffel %lld", number), Modifier.padding(top = 6.dp))   // token-lint: allow six-dp gap above the season title, as before the merge
                }
                items(season, key = { it.id }) { p ->
                    Box(rowMoves()) {
                        SwipeRow(Glyph.Papierkorb, translated("Entfernen"), color = Theme.error, perform = { remove(listOf(p.id)) }) {
                            DownloadRow(app, p, v.imageFile(p.id), true, edit, p.id in selected,
                                perform = when {
                                    edit -> { { toggle(p.id) } }
                                    p.state == "fertig" -> { { app.play.value = PlayRequest(p.id, p.resumeFrom) } }
                                    else -> null
                                },
                                lengthy = {
                                    app.sheet.value = SheetRequest(p.title, listOf(Choice("weg", translated("Download entfernen"))), null,
                                                                  mapOf("weg" to Glyph.Papierkorb), cautionary = setOf("weg")) { remove(listOf(p.id)) }
                                })
                        }
                    }
                }
                item(key = "e-$number") { Spacer(Modifier.height(16.dp)) }
            }
            item(key = "fuss") { Spacer(Modifier.navigationBarsPadding()) }
        }
        DetailHeader(target.name, {
            if (list.firstVisibleItemIndex > 0) 1f
            else ((list.firstVisibleItemScrollOffset / density.density - 150f) / 70f).coerceIn(0f, 1f)
        }, back, right = { EditButton(edit, glass = true) { edit = it; if (!it) selected = emptySet() } })
        if (edit) {
            DeleteBar(app, selected, Modifier.align(Alignment.BottomCenter).navigationBarsPadding()) {
                remove(selected)
                selected = emptySet()
                edit = false
            }
        }
    }
}

/** The settings page "Downloads" (iOS `SettingsView(page: .downloads)`): the "Offline" group on a page of its own. */
@Composable
fun DownloadSettingsPage(app: SwiftlyApplication, back: () -> Unit, open: ((Destination) -> Unit)? = null) =
    SettingPage(translated("Downloads"), back, trimFirstGroup = true) {
        // The switch lives on the profile's "Funktionen"; this page keeps what only makes sense while Downloads are on
        // (core `settings_vm.rs` "Offline" section, iOS `SettingsView` page .downloads), then the version line (SettingsView.swift:120).
        OfflineGroup(app, open, withSwitch = false)
        // The engine that really plays here (Media3), as on the server page: iOS names its own (AetherEngine) the same way.
        de.paulherter.swiftly.support.VersionLine(app, SwiftlyApplication.VersionRow,
             Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.pageWide.dp))
    }

/** What the profile row "Downloads" shows at its right end: the size of what is stored (iOS `DownloadRules.allocation(entries).bytes`). */
fun downloadsStoredSize(app: SwiftlyApplication): String = size(app.downloads.entries.value.sumOf { it.bytes })

/**
 * Mirrors the "Offline" group in `SettingsView`: off until someone wants it. Turning it off
 * with titles on the device asks instead of silently deleting.
 */
@Composable
fun OfflineGroup(app: SwiftlyApplication, open: ((Destination) -> Unit)? = null, withSwitch: Boolean = true) {
    val e = app.settings
    val v = app.downloads
    if (!withSwitch && !e.downloadsAn) return
    SettingGroup(translated("Offline")) {
        if (withSwitch) ChoiceRow(Glyph.LoadCircle, translated("Downloads"), null, e.downloadsAn) { an ->
            val count = v.entries.value.size
            if (!an && count > 0) {
                app.sheet.value = SheetRequest(translated("%lld Titel bleiben auf dem Gerät", count) + " · " + downloadsStoredSize(app),
                    listOf(Choice("behalten", translated("Behalten")), Choice("weg", translated("Alles entfernen"))), null,
                    mapOf("behalten" to Glyph.TrayArrowDown, "weg" to Glyph.Papierkorb), cautionary = setOf("weg")) { choice ->
                    if (choice == "weg") v.allRemove()
                    e.downloadsAn = false
                }
            } else e.downloadsAn = an
        }
        if (e.downloadsAn) {
            if (withSwitch) SeparatorLine()
            ChoiceRow(Glyph.Wlan, translated("Nur über WLAN"), null, e.onlyOverWLAN) {
                e.onlyOverWLAN = it
                v.tick()
            }
            SeparatorLine()
            // iOS `naechsteFolgeLaden` -> "play.square.stack" -> icon.queue (IconMap.swift:126).
            ChoiceRow(Glyph.Queue, translated("Nächste Folge vorab laden"), null, e.loadNextEpisode) {
                e.loadNextEpisode = it
                v.tick()
            }
            SeparatorLine()
            val done = v.entries.value.filter { it.state == "fertig" }
            // An info row as on iOS (`coreRow` .value, no chevron): the number is in the row, not behind it.
            ValueRow(Glyph.Drive, translated("Speicher"), translated("%lld Titel auf diesem Gerät", done.size),
                      value = size(done.sumOf { it.bytes }))
        }
    }
}
