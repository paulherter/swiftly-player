package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyLookMetric
import de.paulherter.swiftly.design.parts.SwiftlyLookStack
import de.paulherter.swiftly.design.parts.SwiftlySupportActions
import de.paulherter.swiftly.design.parts.SwiftlySupportTvButton
import de.paulherter.swiftly.design.parts.SwiftlySupportTvOffer
import de.paulherter.swiftly.design.parts.SwiftlySupportTvStage
import de.paulherter.swiftly.design.parts.SwiftlySupportTvThanks
import de.paulherter.swiftly.design.parts.SwiftlyTvPress
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.AppIcons
import de.paulherter.swiftly.support.AppLook
import de.paulherter.swiftly.support.FlavorSupport
import de.paulherter.swiftly.support.GrowPageState
import de.paulherter.swiftly.support.LookTileView
import de.paulherter.swiftly.support.Support
import de.paulherter.swiftly.support.SupportLooks
import de.paulherter.swiftly.support.SupportPromptWatcher
import de.paulherter.swiftly.support.TvSupportPanel
import de.paulherter.swiftly.support.findActivity
import de.paulherter.swiftly.support.supportPlans
import de.paulherter.swiftly.support.supportTicket
import de.paulherter.swiftly.support.supportTips
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlinx.coroutines.delay

/**
 * **The support row in "Hilfe"** (tvOS `TVSupportEntry`): the look icons, "Swiftly unterstützen" with its quiet line below,
 * "Danke" on the right for supporters. Opens the ask, or the thanks.
 */
@Composable
fun TvSupportEntryRow(app: SwiftlyApplication, modifier: Modifier = Modifier) {
    val keyEntry = app.support.keyEntry
    TvSettingsRow(modifier.semantics(mergeDescendants = true) { role = Role.Button },
                  spacing = SettingsLook.rowGap, perform = { tvSupportOpen(app) }) { focus ->
        val ink = if (focus) Theme.reason else Theme.fontQuiet
        if (keyEntry == null) TvSupportMark(app)
        else Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) {
            Symbol(Glyph.Keys, SettingsLook.rowSymbol, color = if (focus) Theme.reason else Theme.fontText, strength = Strength.Medium)
        }
        RowTitle(keyEntry ?: translated("Swiftly unterstützen"),
                 if (app.support.byCode) translated("Looks als Dankeschön") else if (keyEntry == null) translated("Mit einem Kaffee Danke sagen. Alles bleibt für alle kostenlos.") else null, focus, Modifier.weight(1f))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.valueGap)) {
            if (app.support.isSupporter) Text(translated("Danke"), style = SettingsLook.rowText, color = ink, maxLines = 1)
            Symbol(Glyph.AngleRight, SettingsLook.rowArrow, color = ink, strength = Strength.Semibold)
        }
    }
}

/** A supporter's line above the support row (tvOS `TVSupportStatusEntry`): the kind of support and since when. Nothing to press, so no focus. */
@Composable
internal fun TvSupportStatusRow(app: SwiftlyApplication) {
    Row(Modifier.fillMaxWidth().height(TvTheme.rowsHeight + 5.dp).semantics(mergeDescendants = true) { },
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SettingsLook.rowGap)) {
        Box(Modifier.width(TvSpec.rowSymbolColumn), contentAlignment = Alignment.Center) { Symbol(Glyph.HeartFilled, SettingsLook.rowSymbol, color = Theme.accent) }
        Column {
            Text(translated(tvSupportWord(app.store.rememberValue(Support.PLAN))), style = SettingsLook.rowText, color = Theme.fontText, maxLines = 1)
            app.support.sinceMillis?.let { Text(tvSupportSince(it, Texts.language), style = TvTheme.small, color = Theme.fontQuiet, maxLines = 1) }
        }
    }
}

/** The kind of support as the profile names it; a tip has no plan. */
internal fun tvSupportWord(plan: String?): String = when (plan) { "monthly" -> "Monatlich"; "yearly" -> "Jährlich"; "lifetime" -> "Für immer"; else -> "Einfach Danke ☕" }

/** Day, month in full and year, in the app's language. */
internal fun tvSupportSince(millis: Long, language: String, zone: ZoneId = ZoneId.systemDefault()): String =
    Instant.ofEpochMilli(millis).atZone(zone).toLocalDate().format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG).withLocale(Locale.forLanguageTag(language)))

/** The picture of a support row (tvOS `TVSupportMark`): the overlapping app icons, for a supporter the icon of their look. */
@Composable
internal fun TvSupportMark(app: SwiftlyApplication) {
    val screen = androidx.compose.ui.platform.LocalDensity.current
    // The package draws the stack in phone points; on the TV one of them is half a dp.
    CompositionLocalProvider(androidx.compose.ui.platform.LocalDensity provides
        androidx.compose.ui.unit.Density(screen.density / SwiftlyTokens.TV.factor, screen.fontScale)) {
        if (app.support.isSupporter) LookTileView(app.looks.tileIcon(app.looks.info(app.looks.palette.value.look)), SwiftlyLookMetric.stackMiddle.dp)
        else SwiftlyLookStack(listOf("LookSunset", "Standard", "LookNeonNight").map { name ->
            { m: Modifier -> AppLook.picture(AppIcons.forAlias(name))(m) }
        })
    }
}

/** The settings row in the "Swiftly" section: opens the ask, or the thanks for supporters. */
fun tvSupportOpen(app: SwiftlyApplication) {
    app.looks.tvFromLooks = false
    app.support.tvPanel.value = if (app.support.isSupporter) TvSupportPanel.Thanks else TvSupportPanel.Ask
}

/** Column of the key field and of the code, the support pages that are not the drawing. */
internal val GrowColumn = 520.dp

/** A support page of one centred column that scrolls: the key field, the code. */
@Composable
internal fun TvSupportColumn(content: @Composable ColumnScope.() -> Unit) = Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
    Column(Modifier.widthIn(max = 820.dp).verticalScroll(rememberScrollState()).padding(horizontal = TvTheme.edgePage, vertical = TvTheme.edgeTop - 12.dp),
           horizontalAlignment = Alignment.CenterHorizontally, content = content)
}

/** The remote's surface under every button of the support page. */
internal val supportPress: SwiftlyTvPress = { modifier, perform, content -> FocusArea(modifier, magnifier = 1f, press = true, perform = perform) { content(it) } }

/** Around the ticket of the thanks: it shows the remote itself, and a press turns it instead of giving way. */
private val ticketPress: SwiftlyTvPress = { modifier, perform, content -> FocusArea(modifier, magnifier = 1f, perform = perform) { content(it) } }

/** Above everything in `TvMain`, below the player. It opens from the support row and the looks page only; nothing asks by itself. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun TvSupportLayer(app: SwiftlyApplication) {
    val support = app.support
    SupportPromptWatcher(app, ask = {}, thanks = { support.tvPanel.value = TvSupportPanel.Thanks })
    val panel = support.tvPanel.value ?: return
    val looks = app.looks
    val context = LocalContext.current
    val thanks = panel == TvSupportPanel.Thanks
    // As in `TvPanel`: focus stays inside until it closes; for handing it back the exit opens.
    val sharing = remember(panel) { booleanArrayOf(false) }
    val close = {
        sharing[0] = true
        // Closing the buy page that the looks page led to, without a purchase, ends the preview (`LookTryOn`).
        if (looks.tvFromLooks) {
            looks.tvFromLooks = false
            if (panel == TvSupportPanel.Ask) looks.supportClosed(context)
            else looks.tvPage.value = false
        }
        FocusRemember.backGive()
        support.tvPanel.value = null
    }
    BackHandler(onBack = close)
    val firstAsk = remember { FocusRequester() }
    val firstThanks = remember { FocusRequester() }
    LaunchedEffect(panel) { delay(2 * TvTheme.focusDeadline); (if (thanks) firstThanks else firstAsk).findsTarget() }
    val state = remember { GrowPageState(app, thanks) }
    Box(Modifier.fillMaxSize().focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup()) {
        CompositionLocalProvider(LocalWithinPanel provides true) {
            SwiftlySupportTvStage(thanks, state.looks, state.wheel.chosen, state.ticket, offer = {
                de.paulherter.swiftly.share.Share.TvAsk(app, firstAsk) { extra -> FlavorSupport.TvAskBody(app, close, firstAsk, extra) }
            }, thanks = {
                // The purchase went through: the looks page below has nothing left to ask.
                val done = {
                    looks.tvFromLooks = false
                    looks.tvPage.value = false
                    close()
                }
                val name = app.username().takeIf { it != "?" }.orEmpty()
                SwiftlySupportTvThanks(state.looks, state.ticket, remember { supportTicket(app, name) }, if (name.isEmpty()) translated("Danke") else translated("Danke, %@", name),
                                       if (support.isSupporter) translated("Looks und Icons gehören jetzt dir.") else translated("Dein Beitrag hält Swiftly am Laufen."), ticketPress) {
                    SwiftlySupportTvButton(translated("Zeig mir meine Startseite"), supportPress, Modifier.focusRequester(firstThanks)) { looks.goHome(); done() }
                    SwiftlySupportTvButton(translated("Fertig"), supportPress, perform = done)
                }
            })
        }
    }
}

/** What a build adds stands in the drawn page's last row, measured in its points, not in dp: it takes the page's own parts. */
internal val LocalBesideRestore = compositionLocalOf { false }

/**
 * **"Hilf Swiftly zu wachsen"** of the Play build (tvOS `TVSupportGrowView`). Nothing is preselected; a press on a plan or a tip asks
 * Google Play, whose dialog is the confirmation. The thanks takes the page's place when the purchase went through.
 */
@Composable
fun TvGrowBody(app: SwiftlyApplication, close: () -> Unit, first: FocusRequester, extra: @Composable () -> Unit) {
    val support = app.support
    val activity = LocalContext.current.findActivity()
    DisposableEffect(support) { support.channel.areaShown(true); onDispose { support.channel.areaShown(false) } }
    val sold = support.channel.plans.value
    val missing = support.channel.pricesUnavailable.value
    val plans = supportPlans(support.channel)
    val tips = supportTips(support)
    val state = remember { GrowPageState(app, false) }
    // The remote's target can go with the store's answer (the retry button, a plan that is not sold): then the first one left takes it.
    var inside by remember { mutableStateOf(false) }
    LaunchedEffect(missing, plans.map { it.id }, tips.map { it.id }) {
        delay(3 * TvTheme.focusDeadline)
        if (!inside) first.findsTarget()
    }
    Box(Modifier.onFocusChanged { inside = it.hasFocus }) {
        SwiftlySupportTvOffer(SupportLooks.fan(app.looks), state.looks[state.wheel.chosen], remember { SupportLooks.words() }, plans, tips, missing, SwiftlySupportActions(
            tryLook = { close(); tvLooksOpen(app) }, leafed = {},
            pick = { id -> activity?.let { support.channel.buy(it, sold.firstOrNull { p -> p.plan == id }?.productId ?: id) } },
            retry = { support.channel.askAgain() }, restore = { support.channel.refresh() }, terms = {}, privacy = {}), first, supportPress) {
            CompositionLocalProvider(LocalBesideRestore provides true, content = extra)
        }
    }
}
