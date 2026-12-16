package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.HubSectionKind
import de.paulherter.swiftly.rustcore.ProfileEntry
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

/**
 * **Profile > "Verwaltung" / "Meine Anfragen"**: the one page behind the one Profile row (`ManagementHubView` on iPhone).
 * The core decides the sections ([ManagementEntry]); a tab row over them, and one section alone shows no tab row.
 * Nothing is decided here: each section draws its own content.
 */
@Composable
fun ManagementHubPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    // Opened from Start's "Wartet auf dich": the same page as the profile's "Verwaltung" row, one set of tabs (iOS `SeerrAdminRoute` ->
    // `AdminEntryPage`, MainView.swift:980); only when the core names no section, the admin queue page of its own.
    val fromStart = remember { ManagementEntry.takeQueue() }
    // The last answer is there in the first frame (the Profile page asked just before); a fresh one replaces it.
    var entry by remember { mutableStateOf<ProfileEntry?>(ManagementEntry.last(app)) }
    var loaded by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { entry = ManagementEntry.load(app); loaded = true }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    val e = entry
    val sections = e?.let { ManagementEntry.drawn(it) }.orEmpty()
    if (fromStart && loaded && sections.isEmpty()) { SeerrAdminPage(app, open, back); return }
    val section = sections.getOrNull(selected) ?: sections.firstOrNull()
    SettingPage(e?.title ?: translated("Verwaltung"), back) {
        // One section alone shows no tab bar; with several, the package's page tabs (iOS `PageTab`).
        if (sections.size > 1) AppPageTabs(sections.map { ManagementEntry.tabLabel(it) }, sections.indexOf(section).coerceAtLeast(0)) { selected = it }
        when (section?.kind) {
            HubSectionKind.REQUESTS -> if (section.manage) AdminQueueContent(app, open) else SeerrRequestsContent(app, open)
            HubSectionKind.ISSUES -> AdminIssuesContent(app, open)
            HubSectionKind.SERVER -> ServerAdminContent(app)
            else -> {}
        }
    }
}

/**
 * **"Verwaltung" opened from Start's line "Wartet auf dich"** (iOS `AdminQueueView`, not embedded): the admin screen's own tabs
 * ("Anfragen 3", "Probleme 1", each only with its right) over the queue or the problems. Title and words are the core's.
 */
@Composable
private fun SeerrAdminPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    var tabs by remember { mutableStateOf<List<de.paulherter.swiftly.rustcore.SeerrTabInfo>>(emptyList()) }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    val current = tabs.getOrNull(selected)?.tab ?: tabs.firstOrNull()?.tab ?: de.paulherter.swiftly.rustcore.AdminTab.REQUESTS
    SettingPage(translated("Verwaltung"), back) {
        // iOS: `PageTab(title: flow.tabs.map { "\($0.title) \($0.count)" })` only with more than one tab.
        if (tabs.size > 1) AppPageTabs(tabs.map { "${it.title} ${it.count}" }, tabs.indexOfFirst { it.tab == current }.coerceAtLeast(0)) { selected = it }
        when (current) {
            de.paulherter.swiftly.rustcore.AdminTab.REQUESTS -> AdminQueueContent(app, open) { tabs = it }
            de.paulherter.swiftly.rustcore.AdminTab.ISSUES -> AdminIssuesContent(app, open)
        }
    }
}
