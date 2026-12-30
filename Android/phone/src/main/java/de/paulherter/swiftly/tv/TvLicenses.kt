package de.paulherter.swiftly.tv

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.*
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.delay

/** The row of the written offer; every other row is a component by its id. */
private const val OFFERING = "angebot"

/** One paragraph of the right column. */
internal class LicenseBlock(val text: String, val title: Boolean = false)

/** What stands on the right for the row [choice]: details, note and full text of a component, or the written offer. [text] reads a license file. */
internal fun licenseBlocks(inventory: LicenseState?, choice: String, text: (String) -> String?): List<LicenseBlock> {
    if (inventory == null) return listOf(LicenseBlock(translated("Die Lizenzliste fehlt in dieser Fassung. Du findest sie auf GitHub in THIRD-PARTY-NOTICES.md.")))
    val b = inventory.components.firstOrNull { it.id == choice }
    return buildList {
        if (b == null) {
            add(LicenseBlock(inventory.offeringTitle, title = true))
            for (section in inventory.offering) {
                add(LicenseBlock(section.title, title = true))
                section.paragraphs.forEach { add(LicenseBlock(it)) }
            }
            // The page's own sentence and the addresses to type in: a TV usually has no browser.
            add(LicenseBlock(licenseInLine()))
            add(LicenseBlock(licenseSources(inventory).joinToString("\n")))
            return@buildList
        }
        add(LicenseBlock(b.name, title = true))
        add(LicenseBlock(listOf("Fassung" to b.version, "Lizenz" to b.spdx, "Urheber" to b.author, "Quelle" to b.source)
            .joinToString("\n") { (name, value) -> "${translated(name)}: $value" }))
        b.note?.let { add(LicenseBlock(it)) }
        for (file in b.texts) {
            val full = text(file)
            if (full == null) { add(LicenseBlock(translated("Der Text fehlt in dieser Fassung."))); continue }
            add(LicenseBlock(translated("Lizenztext"), title = true))
            licenseParagraphs(full).forEach { add(LicenseBlock(it)) }
        }
    }
}

/**
 * Profile → Swiftly → Open-source licences. Mirrors `TVLicensesView`: **left the components, right what belongs to the focused one**, details,
 * source and full text. Every paragraph on the right takes focus, so the remote scrolls by moving on. OK goes to the text, Back from the text
 * to its row, a second Back leaves the page.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TvLicenses(app: SwiftlyApplication, close: () -> Unit) {
    val context: Context = LocalContext.current
    val inventory = remember { LicenseState.load(context) }
    val players = inventory?.group("player").orEmpty()
    val others = inventory?.group("app").orEmpty()
    var choice by remember { mutableStateOf(OFFERING) }
    var reading by remember { mutableStateOf(false) }
    val rows = remember { HashMap<String, FocusRequester>() }
    fun row(id: String) = rows.getOrPut(id) { FocusRequester() }
    val text = remember { FocusRequester() }
    BackHandler { if (reading) runCatching { row(choice).requestFocus() } else close() }
    LaunchedEffect(Unit) { delay(2 * TvTheme.focusDeadline); runCatching { row(OFFERING).requestFocus() } }
    val space = SwiftlyTokens.TV.Spacing
    val entry: @Composable (String, String) -> Unit = { id, name ->
        TvSettingsRow(Modifier.focusRequester(row(id)), focusChanged = { if (it) choice = id }, perform = { runCatching { text.requestFocus() } }) { focus ->
            Text(name, style = SettingsLook.rowText, color = if (focus) Theme.reason else Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 modifier = Modifier.weight(1f))
        }
    }
    val offer = translated("Quelltext und schriftliches Angebot")
    Row(Modifier.fillMaxSize().background(Theme.reason).padding(horizontal = TvTheme.edgePage),
        horizontalArrangement = Arrangement.spacedBy(tvDp(space.xl + space.md))) {
        Column(Modifier.width(tvDp(560f)).fillMaxHeight().padding(top = TvTheme.edgeTop)
                   .focusProperties { enter = { row(choice) } }.focusGroup()) {
            Text(translated("Open-Source-Lizenzen"), style = TvTheme.titleLarge, color = Theme.fontText, modifier = Modifier.padding(start = tvDp(space.md)))
            // The list starts below the title and fades out in that strip, so a scrolled row never runs over it.
            Column(Modifier.weight(1f).tvFadeUnderBar(tvDp(24f), tvDp(24f)).verticalScroll(rememberScrollState())
                       .padding(start = 13.dp, end = 13.dp, top = tvDp(24f), bottom = TvTheme.edgeTop)) {
                if (inventory != null) LicenseGroup(translated("Wiedergabe"))
                players.forEach { entry(it.id, it.name) }
                entry(OFFERING, offer)
                if (inventory != null) Text(licenseEarlierLine(), style = TvTheme.body, color = Theme.fontQuiet, modifier = Modifier.padding(top = tvDp(space.xs)))
                if (others.isNotEmpty()) {
                    Spacer(Modifier.height(tvDp(space.lg)))
                    LicenseGroup(translated("Weitere Bausteine"))
                    others.forEach { entry(it.id, it.name) }
                }
            }
        }
        Box(Modifier.weight(1f).fillMaxHeight().onFocusChanged { reading = it.hasFocus }.focusGroup()) {
            // Another row starts its text at the top again.
            key(choice) {
                val blocks = remember { licenseBlocks(inventory, choice) { LicenseState.text(context, it) } }
                LazyColumn(Modifier.fillMaxSize(), state = rememberLazyListState(), verticalArrangement = Arrangement.spacedBy(tvDp(space.xs)),
                           contentPadding = PaddingValues(vertical = TvTheme.edgeTop)) {
                    itemsIndexed(blocks) { i, block ->
                        FocusArea((if (i == 0) Modifier.focusRequester(text) else Modifier).fillMaxWidth(), magnifier = 1f, perform = {}) { focus ->
                            Text(block.text, style = if (block.title) TvTheme.rail else TvTheme.body.copy(lineHeight = 20.5.sp),
                                 color = if (block.title || focus) Theme.fontText else Theme.fontQuiet,
                                 modifier = Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerRow)).background(if (focus) TvTheme.focusArea else Color.Transparent)
                                     .padding(horizontal = tvDp(space.md), vertical = tvDp(space.sm)))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LicenseGroup(title: String) {
    Text(title, style = TvTheme.groupTitle, color = Theme.fontText, modifier = Modifier.padding(bottom = tvDp(SwiftlyTokens.TV.Spacing.sm)))
}
