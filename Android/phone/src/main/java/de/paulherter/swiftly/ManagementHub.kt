package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import de.paulherter.swiftly.design.parts.SwiftlySpinner
import androidx.compose.ui.Alignment
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.HubSectionKind
import de.paulherter.swiftly.rustcore.ProfileEntry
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
    // It then follows the core, so the numbers on the tabs move with every verdict and withdrawal below them.
    LaunchedEffect(Unit) { ManagementEntry.follow(app) { entry = it; loaded = true } }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    val e = entry
    val sections = e?.let { ManagementEntry.drawn(it) }.orEmpty()
    if (fromStart && loaded && sections.isEmpty()) { SeerrAdminPage(app, open, back); return }
    val section = sections.getOrNull(selected) ?: sections.firstOrNull()
    // The core names no section any more: back out instead of an empty page (iOS `ManagementHubView.task`).
    LaunchedEffect(loaded && sections.isEmpty()) { if (loaded && sections.isEmpty()) back() }
    SettingPage(e?.title ?: translated("Verwaltung"), back, readAt = Alignment.Start) {
        // One section alone shows no tab bar; with several, the package's page tabs (iOS `PageTab`).
        if (sections.size > 1) AppPageTabs(sections.map { ManagementEntry.tabLabel(it) }, sections.indexOf(section).coerceAtLeast(0)) { selected = it }
        if (section == null) Box(Modifier.fillMaxWidth().heightIn(min = 120.dp), contentAlignment = Alignment.Center) { SwiftlySpinner() }
        when (section?.kind) {
            HubSectionKind.REQUESTS -> if (section.manage) AdminQueueContent(app, open) else SeerrRequestsContent(app, open, embedded = true)
            HubSectionKind.ISSUES -> AdminIssuesContent(app, open)
            HubSectionKind.SERVER -> ServerAdminContent(app) { open(Destination("protokolle", "", "Serverprotokolle")) }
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
    val queue = rememberAdminQueueModel(app)
    val issues = rememberAdminIssuesModel(app)
    // Pulled down it asks again for what it shows and for the counts in its tabs (`.swiftlyRefreshable { await flow.load(model) }`).
    val refresh: suspend () -> Unit = {
        val counts = queue.load()
        if (current == de.paulherter.swiftly.rustcore.AdminTab.ISSUES) issues.load().join()
        counts.join()
    }
    SettingPage(translated("Verwaltung"), back, onRefresh = refresh) {
        // iOS: `PageTab(title: flow.tabs.map { "\($0.title) \($0.count)" })` only with more than one tab.
        if (tabs.size > 1) ReadColumn(Alignment.Start) { AppPageTabs(tabs.map { "${it.title} ${it.count}" }, tabs.indexOfFirst { it.tab == current }.coerceAtLeast(0)) { selected = it } }
        when (current) {
            de.paulherter.swiftly.rustcore.AdminTab.REQUESTS -> AdminQueueContent(app, open, queue) { tabs = it }
            de.paulherter.swiftly.rustcore.AdminTab.ISSUES -> ReadColumn(Alignment.Start) { AdminIssuesContent(app, open, issues) }
        }
    }
}
