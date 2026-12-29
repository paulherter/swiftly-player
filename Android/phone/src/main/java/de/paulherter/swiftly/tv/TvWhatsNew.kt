package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.BuildConfig
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.LookTileView
import de.paulherter.swiftly.support.localized
import de.paulherter.swiftly.support.whatsNewGlyph
import kotlinx.coroutines.delay
import org.json.JSONObject

/**
 * **"What's new" on Android TV**, after the Apple TV page (`TVWhatsNew` in `TVLooks.swift`): once
 * after an update, from the version's JSON in the package. The phone shows the same entry as a
 * sheet (`whatsNewShow`); a television gets one plain full page: the version line, the title, three
 * to five entries, the gift when there is one, and the buttons, focus on the first. Every tvOS
 * point halved. The rules (once per version, only after an update, a draft never) are the
 * package's (`WhatsNew.decide`); this file is only the surface and the moment.
 *
 * The gift on its own page and its pick-up are in `TvGift.kt`.
 */

/**
 * Tells [Looks.pickerOpen] whether "Wer schaut?" is up. `open` is read while composing, not only in the effect: read there alone,
 * nothing ran when the choice closed, and "What's new" and the gift waited for ever.
 */
@Composable
internal fun TvPickerMark(app: SwiftlyApplication, open: () -> Boolean) {
    val asking = open()
    SideEffect { app.looks.pickerOpen.value = asking }
}

/**
 * **Asks once, calmly:** a few seconds after the home page is up (`LookGift.quietAfterHome`),
 * never during playback, never on top of another page, and only while Start is bare (Start in
 * view, nothing opened above it). Leaving Start or opening a page restarts the quiet seconds.
 * Stores the version when it shows or when there is nothing to show, so a fresh install stays quiet.
 */
@Composable
internal fun TvWhatsNewWatcher(app: SwiftlyApplication, startBare: Boolean) {
    val context = LocalContext.current
    val idle = app.play.value == null && app.support.tvPanel.value == null && !app.looks.tvPage.value && app.looks.tvGift.value == null && !app.looks.pickerOpen.value && startBare
    LaunchedEffect(idle) {
        if (!idle) return@LaunchedEffect
        delay(3_000)
        val looks = app.looks
        if (app.play.value != null || app.support.tvPanel.value != null || looks.tvPage.value ||
            looks.tvWhatsNew.value != null || looks.pickerOpen.value || looks.askedThisSession) return@LaunchedEffect
        val version = BuildConfig.VERSION_NAME
        val entry = looks.whatsNewEntry(context, version)
        when (looks.whatsNewDecision(version, entry != null)) {
            "show" -> {
                looks.whatsNewSeen(version)
                if (entry != null) {
                    val gift = entry.optJSONObject("module")?.optString("lookId").orEmpty()
                    if (gift.isNotEmpty() && looks.giftAvailable(gift)) looks.markOffered(gift)
                    looks.askedThisSession = true
                    looks.tvWhatsNew.value = entry
                    return@LaunchedEffect
                }
            }
            "markSeen" -> looks.whatsNewSeen(version)
        }
        // Nothing new to tell: the gift, once in its season.
        val gift = looks.giftDue(playing = false, secondsOnHome = 3.0) ?: return@LaunchedEffect
        looks.markOffered(gift.id)
        looks.askedThisSession = true
        looks.tvGift.value = de.paulherter.swiftly.support.Looks.TvGiftStage(gift.id, claiming = false)
    }
}

/** "What's new" or the gift covers the main screen: the page below is out of reach of focus (`LocalFocusLocked` in `TvActivity`). */
internal fun tvWindowOpen(app: SwiftlyApplication): Boolean = app.looks.tvWhatsNew.value != null || app.looks.tvGift.value != null

/**
 * These windows stand inside the locked main screen, so they lift its lock for their own buttons, except under what lies above
 * them ("Wer schaut?", the crash notice).
 */
@Composable
internal fun TvWindowContent(app: SwiftlyApplication, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalWithinPanel provides true) { TvFocusLock(app.looks.pickerOpen.value || crashNoticeShown.value, content) }

/**
 * **Asks for the focus until it is inside the window**, and again whenever it leaves, as `TvProfilePicker` does: a single request
 * that is refused or lost leaves the window without a lit button. Call it inside [TvWindowContent].
 */
@Composable
internal fun TvHoldFocus(first: FocusRequester, inside: () -> Boolean) {
    val held = inside()
    val locked = LocalFocusLocked.current
    LaunchedEffect(first, held, locked) {
        if (held || locked) return@LaunchedEffect
        delay(TvTheme.focusDeadline)
        var tries = 0
        while (!inside() && tries++ < 200) {
            runCatching { first.requestFocus() }
            withFrameNanos { }
            if (inside()) break
            delay(TvTheme.focusDeadline)
        }
    }
}

/**
 * The page below can take the focus only once the window is gone and its lock with it, so it is handed back here and not before
 * closing. Start asks for its own tile then (`TvStartPage`) and wins; this serves whoever came from elsewhere, such as a tab.
 */
@Composable
private fun TvWindowReturn(app: SwiftlyApplication) {
    val open = tvWindowOpen(app)
    val wasOpen = remember { booleanArrayOf(false) }
    LaunchedEffect(open) {
        if (open) { wasOpen[0] = true; return@LaunchedEffect }
        if (!wasOpen[0]) return@LaunchedEffect
        wasOpen[0] = false
        // The looks page or a support panel took over: the focus is theirs.
        if (!app.looks.tvPage.value && app.support.tvPanel.value == null) FocusRemember.reclaim()
    }
}

/** The watcher and the page, once at the root next to `TvLooksLayer`. `startBare`: Start is the section in view with no page above it. */
@Composable
fun TvWhatsNewLayer(app: SwiftlyApplication, startBare: Boolean) {
    TvWhatsNewWatcher(app, startBare)
    TvWindowReturn(app)
    TvGiftLayer(app)
    val entry = app.looks.tvWhatsNew.value ?: return
    TvWhatsNewPage(app, entry)
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun TvWhatsNewPage(app: SwiftlyApplication, entry: JSONObject) {
    val looks = app.looks
    val context = LocalContext.current
    // As in the looks page: focus stays inside until it closes; `TvWindowReturn` hands it back.
    val origin = remember { FocusRemember.lastOne }
    val sharing = remember { booleanArrayOf(false) }
    val close = {
        sharing[0] = true
        FocusRemember.lastOne = origin
        looks.tvWhatsNew.value = null
    }
    BackHandler(onBack = close)
    val calm = de.paulherter.swiftly.shared.motionReduced()
    val first = remember { FocusRequester() }
    var inside by remember { mutableStateOf(false) }

    val giftId = entry.optJSONObject("module")?.takeIf { it.optString("type") == "gift" }?.optString("lookId").orEmpty()
    val gift = if (giftId.isNotEmpty() && looks.giftAvailable(giftId) && giftId !in looks.owned.value) looks.info(giftId) else null
    val label = entry.optJSONObject("primary")?.optString("label").orEmpty()
    val action = entry.optJSONObject("primary")?.optString("action").orEmpty()
    val grab = gift != null && label == "grab"
    // Without a gift to pick up, "grab" reads like a plain "continue" (`primaryTitle`).
    val text = when {
        grab -> translated("Hol ihn dir")
        label == "try" -> translated("Ausprobieren")
        label == "tryLook" -> translated("Look ausprobieren")
        else -> translated("Verstanden")
    }
    val items = entry.optJSONArray("items")

    Box(Modifier.fillMaxSize().background(Theme.reason).onFocusChanged { inside = it.hasFocus }
            .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
        TvGlow(app, strength = tvSoftGlow(app))
        TvWindowContent(app) {
            TvHoldFocus(first) { inside }
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                       .padding(horizontal = TvTheme.edgePage, vertical = TvTheme.edgeTop)) {
                Text(translated("Neu in Version %@", entry.optString("version")), style = TvTheme.small, color = Theme.fontVeryQuiet)
                Text(entry.localized("title"), style = TvTheme.titleLarge, color = Theme.fontText,
                     modifier = Modifier.padding(top = 4.dp).semantics { heading() })

                Column(Modifier.padding(top = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    for (i in 0 until (items?.length() ?: 0)) {
                        val item = items!!.getJSONObject(i)
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(26.dp), contentAlignment = Alignment.Center) {
                                Symbol(whatsNewGlyph(item.optString("symbol")), 17.dp, color = Theme.fontQuiet)
                            }
                            Column(Modifier.widthIn(max = 550.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(item.localized("title"), style = TvTheme.button, color = Theme.fontText)
                                val detail = item.localized("detail")
                                if (detail.isNotEmpty()) Text(detail, style = TvTheme.small, color = Theme.fontQuiet)
                            }
                        }
                    }
                }

                if (gift != null) {
                    Row(Modifier.padding(top = 16.dp).widthIn(max = 550.dp).fillMaxWidth()
                            .clip(smoothRoundedShape(TvTheme.cornerArea)).background(TvTheme.groupsArea).padding(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                        LookTileView(looks.tileIcon(gift), 44.dp)
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(gift.name, style = TvTheme.button, color = Theme.fontText)
                            Text(looks.seasonNotice(gift) ?: translated("Geschenk, bleibt für immer in deiner Sammlung"), style = TvTheme.small, color = Theme.fontQuiet)
                        }
                    }
                }

                Row(Modifier.padding(top = 24.dp).focusGroup(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TvButton(text, modifier = Modifier.focusRequester(first)) {
                        close()
                        when {
                            grab -> tvGiftGrab(app, gift!!.id, context, calm)
                            action == "open:looks" || label == "try" || label == "tryLook" -> tvLooksOpen(app)
                        }
                    }
                    if (gift != null) TvButton(translated("Nicht jetzt"), perform = close)
                }
            }
        }
    }
}
