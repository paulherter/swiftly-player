package de.paulherter.swiftly.support

import android.os.Handler
import android.os.Looper
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.AppLogin
import de.paulherter.swiftly.Jerk
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyIconPicture
import de.paulherter.swiftly.design.parts.SwiftlyLookWheelState
import de.paulherter.swiftly.design.parts.SwiftlySupportActions
import de.paulherter.swiftly.design.parts.SwiftlySupportLight
import de.paulherter.swiftly.design.parts.SwiftlySupportLook
import de.paulherter.swiftly.design.parts.SwiftlySupportOffer
import de.paulherter.swiftly.design.parts.SwiftlySupportOption
import de.paulherter.swiftly.design.parts.SwiftlySupportPageMetric
import de.paulherter.swiftly.design.parts.SwiftlySupportStage
import de.paulherter.swiftly.design.parts.SwiftlySupportThanks
import de.paulherter.swiftly.design.parts.SwiftlySupportWords
import de.paulherter.swiftly.design.parts.SwiftlyTicket
import de.paulherter.swiftly.design.parts.SwiftlyTicketBrand
import de.paulherter.swiftly.design.parts.SwiftlyTicketState
import de.paulherter.swiftly.rememberJerk
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

// MARK: - "Hilf Swiftly zu wachsen"

private const val TERMS_URL = "https://play.google.com/about/play-terms/"
internal const val PRIVACY_URL = "https://swiftlyplayer.com/privacy.html"

/** Android's sheet handle takes 13 dp; iOS lays its grabber over the content. */
internal val Handle = 13.dp

/** **What the support parts show** (`SupportLooks`): the looks in their order, the five of the fan, the words. */
internal object SupportLooks {
    /** The wheel from left to right, the app's own in the middle. Winter joins in its season; Halloween waits for its new icon. */
    fun page(looks: Looks): List<Looks.LookInfo> =
        (listOf("emerald", "gold", "ember", "sunset", "original", "neonNight", "aurora", "ice", "silver").map(looks::info) +
            looks.info("winter").takeIf(looks::seasonActive)).filterNotNull()

    /** The fan on the home page and in every row "Swiftly unterstützen". */
    fun fan(looks: Looks): List<SwiftlyIconPicture> =
        listOf("ember", "sunset", "original", "neonNight", "aurora").map { AppLook.picture(looks.tileIcon(looks.info(it))) }

    fun part(looks: Looks, look: Looks.LookInfo) = SwiftlySupportLook(look.id, look.name, AppLook.picture(looks.tileIcon(look)),
        look.accent.main, look.accent.on, look.glowColor, look.glowTint ?: look.glowColor)

    fun words() = SwiftlySupportWords(
        title = translated("Hilf Swiftly zu wachsen"), text = translated("Dein Beitrag hält Swiftly am Laufen."), tips = translated("Nur Danke sagen"),
        chooser = translated("Look"), kinds = translated("Arten zu unterstützen"), tryLook = translated("Look ausprobieren"),
        terms = translated("Abos verlängern sich, bis du sie bei Google Play kündigst"), restore = translated("Wiederherstellen"),
        legal = translated("Bedingungen"), legalLong = translated("Nutzungsbedingungen"), privacy = translated("Datenschutz"),
        problem = translated("Google Play antwortet nicht"), problemText = translated("Swiftly läuft wie immer."),
        retry = translated("Erneut"), retryLong = translated("Google Play erneut fragen"))
}

/**
 * What the page keeps while it stands: the looks, where the wheel is, whether it says thanks. Made once per opening ([supportSheetShow],
 * [supportThanksShow]) because the light behind the sheet and the sheet's content both read it.
 */
class GrowPageState(app: SwiftlyApplication, done: Boolean) {
    val looks = SupportLooks.page(app.looks).map { SupportLooks.part(app.looks, it) }
    /** The page opens on the app's own icon, or on the look the person wants to keep. */
    val wheel = SwiftlyLookWheelState(looks.size, app.looks.palette.value.look.let { id -> looks.indexOfFirst { it.id == id } }
        .takeIf { it >= 0 } ?: looks.indexOfFirst { it.id == "original" })
    val done = mutableStateOf(done)
    /** The thank-you page's ticket. It starts in the look that is in the middle when it comes. */
    val ticket by lazy { SwiftlyTicketState(wheel.chosen) }
}

/** Whether the page stands as a window in the middle (a wide tablet) instead of a sheet. */
@Composable
internal fun growWindow(): Boolean = LocalConfiguration.current.let { SwiftlySupportPageMetric.isWindow(it.screenWidthDp.toFloat(), it.screenHeightDp.toFloat()) }

/** The light of the look in the middle, behind the page. */
@Composable
internal fun GrowBackdrop(state: GrowPageState) = SwiftlySupportLight(growWindow(), state.done.value, state.looks, state.wheel) { state.ticket }

/**
 * **"Help Swiftly grow"**, the page of the Play build (`SupportGrowPage` on iPhone): the looks to leaf through, the three plans, the tips;
 * the purchase and the terms stay at the bottom while the rest scrolls. **Nothing is preselected.** The page stays open while the
 * store's dialog is up and turns into the thanks when the purchase went through. The drawing is the package's.
 */
@Composable
fun GrowSheetBody(app: SwiftlyApplication, state: GrowPageState, close: () -> Unit) {
    val support = app.support
    DisposableEffect(support) { support.channel.areaShown(true); onDispose { support.channel.areaShown(false) } }
    val window = growWindow()
    val jerk = rememberJerk()
    // The thanks belong on this page while it stands; without it they come as a page of their own (`SupportPromptWatcher`).
    val bought = support.thanksDue.value
    LaunchedEffect(bought) { if (bought) { state.done.value = true; support.thanksDue.value = false; jerk(Jerk.Medium) } }
    Box(Modifier.fillMaxSize()) {
        SwiftlySupportStage(state.done.value, offer = { GrowOffer(app, state, window, close) }, thanks = { GrowThanks(app, state, window, close) })
        Box(Modifier.align(Alignment.TopEnd).offset(y = if (window) 8.dp else 4.dp - Handle).padding(end = 8.dp)) { LookCloseButton(dark = true, action = close) }
    }
}

/** Whether the store has answered with any price. */
internal fun supportPriced(channel: SupportChannel) = channel.plans.value.isNotEmpty() || channel.offers.value.isNotEmpty()

/** The three plans. Until the store answers every plan keeps its place with a bar for its price; the year is shown only where the store has it. */
internal fun supportPlans(channel: SupportChannel): List<SwiftlySupportOption> {
    val sold = channel.plans.value
    return listOf(Triple("monthly", "Monatlich", "im Monat"), Triple("yearly", "Jährlich", "im Jahr"), Triple("lifetime", "Für immer", "einmalig"))
        .filter { (plan) -> !supportPriced(channel) || sold.any { it.plan == plan } }
        .map { (plan, title, detail) -> SwiftlySupportOption(plan, translated(title), translated(detail), sold.firstOrNull { it.plan == plan }?.price) }
}

internal fun supportTips(support: Support): List<SwiftlySupportOption> = support.tips.mapNotNull { tip ->
    val offer = support.channel.offers.value.firstOrNull { it.productId == tip.productId }
    if (offer == null && supportPriced(support.channel)) null
    else SwiftlySupportOption(tip.productId, "", price = if (offer?.owned == true) translated("Danke") else offer?.price, done = offer?.owned == true)
}

@Composable
private fun GrowOffer(app: SwiftlyApplication, state: GrowPageState, window: Boolean, close: () -> Unit) {
    val support = app.support
    val activity = LocalContext.current.findActivity()
    val uri = LocalUriHandler.current
    val jerk = rememberJerk()
    val sold = support.channel.plans.value
    val offers = support.channel.offers.value
    var chosen by remember { mutableStateOf<String?>(null) }
    val pricesShown = supportPriced(support.channel)
    val plans = supportPlans(support.channel)
    val tips = supportTips(support)
    val price = chosen?.let { id -> sold.firstOrNull { it.plan == id }?.price ?: offers.firstOrNull { it.productId == id }?.price }
    SwiftlySupportOffer(
        window, state.looks, state.wheel, remember { SupportLooks.words() }, plans, tips, chosen, locked = false,
        failed = support.channel.pricesUnavailable.value, check = AppLook.glyph(Glyph.Checkmark, Strength.Bold), cloud = AppLook.glyph(Glyph.CloudSlash),
        colors = AppLook.colors,
        act = SwiftlySupportActions(
            tryLook = { id ->
                // The page goes first; the panel opens on the home page once it is down.
                app.looks.supportOpening = false
                close()
                Handler(Looper.getMainLooper()).postDelayed({ openLooksOnHome(app, id) }, 450)
            },
            leafed = { jerk(Jerk.Lightweight) },
            pick = { id -> if (pricesShown) { jerk(Jerk.Lightweight); chosen = id } },
            retry = { support.channel.askAgain() }, restore = { support.channel.refresh() },
            terms = { uri.openUri(TERMS_URL) }, privacy = { uri.openUri(PRIVACY_URL) }),
        extra = { de.paulherter.swiftly.share.Share.ReceiveRow(app, close) },
    ) {
        val label = when {
            price == null -> translated("Wähl eine Option")
            chosen == "monthly" -> translated("Für %@ im Monat unterstützen", price)
            chosen == "yearly" -> translated("Für %@ im Jahr unterstützen", price)
            chosen == "lifetime" -> translated("Mit %@ unterstützen", price)
            else -> translated("Mit %@ Danke sagen", price)
        }
        SwiftlyButton(label, SwiftlyButtonStyle(SwiftlyButtonMode.Primary, look = AppLogin.buttons.copy(lockedFill = Theme.raised)), onClick = {
            // The page stays up; a purchase that was cancelled lets the person choose again.
            (sold.firstOrNull { it.plan == chosen }?.productId ?: chosen)?.let { id -> jerk(Jerk.Medium); activity?.let { support.channel.buy(it, id) } }
        }, modifier = Modifier.fillMaxWidth(), enabled = price != null && activity != null)
    }
}

// MARK: - Thanks

/** The thanks as a page of their own, where no offer stands (a key was accepted, the store confirmed later). */
@Composable
fun GrowThanksBody(app: SwiftlyApplication, state: GrowPageState, close: () -> Unit) {
    val window = growWindow()
    val jerk = rememberJerk()
    LaunchedEffect(Unit) { jerk(Jerk.Medium) }
    Box(Modifier.fillMaxSize()) {
        GrowThanks(app, state, window, close)
        Box(Modifier.align(Alignment.TopEnd).offset(y = if (window) 8.dp else 4.dp - Handle).padding(end = 8.dp)) { LookCloseButton(dark = true, action = close) }
    }
}

/** The three plans' names; a tip has none. */
private fun planTitle(plan: String?): String? = when (plan) { "monthly" -> "Monatlich"; "yearly" -> "Jährlich"; "lifetime" -> "Für immer"; else -> null }?.let { translated(it) }

/** The cinema ticket of the thank-you page. A tip says nothing about a plan; without a name "Danke" stands there. */
internal fun supportTicket(app: SwiftlyApplication, name: String): SwiftlyTicket {
    val support = app.support
    val since = support.sinceMillis?.takeIf { support.isSupporter } ?: System.currentTimeMillis()
    val order = android.text.format.DateFormat.getBestDateTimePattern(java.util.Locale.getDefault(), "yMd")
    return SwiftlyTicket(SwiftlyTicketBrand.Player, name.ifEmpty { translated("Danke") },
                         if (support.isSupporter) planTitle(app.store.rememberValue(Support.PLAN)) else null,
                         java.text.SimpleDateFormat(order, java.util.Locale.getDefault()).format(java.util.Date(since)))
}

/** "Danke, Name" with the ticket. A tip unlocks nothing, so nothing is promised. */
@Composable
private fun GrowThanks(app: SwiftlyApplication, state: GrowPageState, window: Boolean, close: () -> Unit) {
    val name = app.username().takeIf { it != "?" }.orEmpty()
    SwiftlySupportThanks(window, state.looks, state.ticket, remember { supportTicket(app, name) }, if (name.isEmpty()) translated("Danke") else translated("Danke, %@", name),
                         if (app.support.isSupporter) translated("Looks und Icons gehören jetzt dir.") else translated("Dein Beitrag hält Swiftly am Laufen.")) {
        GiftButton(translated("Zeig mir meine Startseite"), primary = true) { close(); app.looks.goHome() }
        GiftButton(translated("Fertig"), primary = false, action = close)
    }
}
