package de.paulherter.swiftly

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.*

/**
 * Profile -> Open-source licenses (phone). Mirrors iPhone `LicensesView`.
 *
 * Top: the player notice. Below: the playback parts with the written offer, then the other components
 * bundled in the Android app, each tappable for the full text. Data comes from `LICENSES/` (`LicenseState`).
 */
@Composable
fun LicensesPage(open: (Destination) -> Unit, back: () -> Unit, app: SwiftlyApplication) {
    val context = LocalContext.current
    val inventory = remember { LicenseState.load(context) }
    SettingPage(translated("Open-Source-Lizenzen"), back, readAt = Alignment.Start) {
        Text(licenseInLine(), style = Theme.body, color = Theme.fontQuiet,
             modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.xl.dp))
        if (inventory == null) {
            Text(translated("Die Lizenzliste fehlt in dieser Fassung. Du findest sie auf GitHub in THIRD-PARTY-NOTICES.md."),
                 style = Theme.body, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
            return@SettingPage
        }
        GroupsTitle(translated("Wiedergabe"))
        CardView {
            inventory.group("player").forEach { b -> LicenseRow(b.name, b.subline) { open(Destination(b.id, b.name, "Lizenz")) } }
            LicenseRow(translated("Quelltext und schriftliches Angebot"),
                       translated("Woher die Player-Bausteine kommen und wie du sie ersetzt"), last = true) {
                open(Destination("angebot", translated("Quelltext und schriftliches Angebot"), "Lizenzangebot"))
            }
        }
        Text(licenseEarlierLine(), style = Theme.body, color = Theme.fontQuiet,
             modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.sm.dp))
        Spacer(Modifier.height(22.dp))
        val others = inventory.group("app")
        if (others.isNotEmpty()) {
            GroupsTitle(translated("Weitere Bausteine"))
            CardView {
                others.forEachIndexed { i, b -> LicenseRow(b.name, b.subline, last = i == others.lastIndex) { open(Destination(b.id, b.name, "Lizenz")) } }
            }
        }
    }
}

private val LicenseComponent.subline get() = "$spdx · $version"

/** A row of the list (iOS `LicenseRow`): no icon, and its own line below unless it is the card's last. */
@Composable
private fun LicenseRow(title: String, under: String, last: Boolean = false, perform: () -> Unit) {
    Column(Modifier.tapOn(perform)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing, vertical = Theme.rowPadV),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            Column(Modifier.weight(1f)) {
                Text(title, style = Theme.listTitle, color = Theme.font)
                Text(under, style = Theme.small, color = Theme.fontVeryQuiet)
            }
            Symbol(Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
        }
        if (!last) SheetLine()
    }
}

/** One component: details, a tappable source link and the full license text. */
@Composable
fun LicenseScreen(target: Destination, back: () -> Unit, app: SwiftlyApplication) {
    val context = LocalContext.current
    val b = remember { LicenseState.load(context)?.components?.firstOrNull { it.id == target.id } }
    SettingPage(target.name, back, readAt = Alignment.Start) {
        if (b == null) {
            Text(translated("Der Text fehlt in dieser Fassung."), style = Theme.body, color = Theme.fontQuiet,
                 modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
            return@SettingPage
        }
        CardView {
            Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing, vertical = Theme.rowPadV),
                   verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                Detail(translated("Fassung"), b.version)
                Detail(translated("Lizenz"), b.spdx)
                Detail(translated("Urheber"), b.author)
                Detail(translated("Quelle"), b.source, Modifier.tapOn { app.addressOpen(context, b.source) }, leadsOut = true)
                b.note?.let { Text(it, style = Theme.small, color = Theme.fontQuiet) }
            }
        }
        for (file in b.texts) {
            Spacer(Modifier.height(22.dp))
            GroupsTitle(translated("Lizenztext"))
            val paragraphs = remember(file) { LicenseState.text(context, file)?.let(::licenseParagraphs) }
            TextCard(SwiftlyTokens.Spacing.sm) {
                if (paragraphs == null) Text(translated("Der Text fehlt in dieser Fassung."), style = Theme.small, color = Theme.fontQuiet)
                else paragraphs.forEach { Text(it, style = Theme.footnote, color = Theme.fontQuiet) }
            }
        }
    }
}

/** Running text in a card, selectable: the full license text and the sections of the written offer. */
@Composable
private fun TextCard(gap: Float, content: @Composable ColumnScope.() -> Unit) {
    CardView {
        SelectionContainer {
            Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing, vertical = Theme.rowPadV),
                   verticalArrangement = Arrangement.spacedBy(gap.dp), content = content)
        }
    }
}

@Composable
private fun Detail(name: String, value: String, modifier: Modifier = Modifier, leadsOut: Boolean = false) {
    Column(modifier.fillMaxWidth()) {
        Text(name, style = Theme.small, color = Theme.fontVeryQuiet)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            Text(value, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f, fill = false))
            if (leadsOut) Symbol(Glyph.External, 13.dp, color = Theme.font)
        }
    }
}

/** Source code and written offer: wording from `components.json`, kept in English. */
@Composable
fun LicenseOfferingPage(back: () -> Unit) {
    val context = LocalContext.current
    val inventory = remember { LicenseState.load(context) }
    SettingPage(translated("Quelltext und Angebot"), back, readAt = Alignment.Start) {
        if (inventory == null) {
            Text(translated("Der Text fehlt in dieser Fassung."), style = Theme.body, color = Theme.fontQuiet,
                 modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
            return@SettingPage
        }
        for (section in inventory.offering) {
            GroupsTitle(section.title)
            TextCard(SwiftlyTokens.Spacing.md) {
                section.paragraphs.forEach { Text(it, style = Theme.small, color = Theme.fontQuiet) }
            }
            Spacer(Modifier.height(22.dp))
        }
    }
}
