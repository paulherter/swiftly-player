package de.paulherter.swiftly.support

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.pressText
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.AppLogin
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyPlanCard
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.translated
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.semantics.clearAndSetSemantics
import de.paulherter.swiftly.Jerk
import de.paulherter.swiftly.rememberJerk
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyPlanMetric
import android.os.Handler
import android.os.Looper

// MARK: - "Hilf Swiftly zu wachsen"

private const val TERMS_URL = "https://play.google.com/about/play-terms/"
internal const val PRIVACY_URL = "https://swiftlyplayer.com/privacy.html"

/** Android's sheet handle takes 13 dp; iOS lays its grabber over the content. */
internal val Handle = 13.dp

/**
 * **"Help Swiftly grow"**, the sheet of the Play build (`SupportGrowSheet` on iPhone): a full
 * sheet in the look's glow, the X at the top, the hero with three small phones, the two plans
 * side by side, the three tips as chips; the purchase and the terms stay at the bottom while the
 * rest scrolls. **Nothing is preselected.** The sheet stays open while the store's dialog is up and
 * gives way to the thanks when the purchase went through (`SupportPromptWatcher`).
 *
 * The Apple renewal sentence ("… in den Einstellungen deines Apple Accounts …") is not shown: the
 * catalog has no text for Play, so the sheet shows the links only (see PORT-ANDROID.md).
 */
@Composable
fun GrowSheetBody(app: SwiftlyApplication, close: () -> Unit) {
    val support = app.support
    val activity = LocalContext.current.findActivity()
    val uri = LocalUriHandler.current
    DisposableEffect(support) { support.channel.areaShown(true); onDispose { support.channel.areaShown(false) } }
    val plans = support.channel.plans.value
    val offers = support.channel.offers.value
    var chosen by remember { mutableStateOf<String?>(null) }
    var buying by remember { mutableStateOf(false) }
    val price = (plans.map { it.productId to it.price } + offers.map { it.productId to it.price }).toMap()
    val monthly = plans.firstOrNull { it.plan == "monthly" }
    val lifetime = plans.firstOrNull { it.plan == "lifetime" }
    // Until the store answers the tiles stand with bars in place of the prices (`pricesShown`), so nothing jumps in.
    val pricesShown = plans.isNotEmpty() || offers.isNotEmpty()
    val jerk = rememberJerk()
    fun choose(id: String?) { if (id != null && !buying) { jerk(Jerk.Lightweight); chosen = id } }

    Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
                LooksHero(app, Modifier.padding(top = SwiftlyPlanMetric.offerHeroTop.dp - Handle)) {
                    // The sheet goes first; the panel opens on the home page once it is down.
                    app.looks.supportOpening = false
                    close()
                    Handler(Looper.getMainLooper()).postDelayed({ openLooksOnHome(app) }, 450)
                }
                // The calmer sheet (iOS `SupportGrowSheet`): 22 bold title, one quiet line.
                Column(Modifier.padding(horizontal = SwiftlyTokens.Spacing.page.dp).padding(top = SwiftlyPlanMetric.offerTitleTop.dp),
                       verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.offerTitleGap.dp)) {
                    Text(translated("Hilf Swiftly zu wachsen"), style = giftFont(22f, FontWeight.Bold).copy(letterSpacing = (-0.44).sp),
                         color = Theme.font, modifier = Modifier.semantics { heading() })
                    Text(translated("Dein Beitrag hält Swiftly am Laufen."), style = giftFont(15f), color = Theme.fontQuiet)
                }

                if (support.channel.pricesUnavailable.value) {
                    PricesUnavailableCard(onRetry = { support.channel.askAgain() })
                }
                if (monthly != null || lifetime != null || !pricesShown) {
                    Row(Modifier.padding(horizontal = SwiftlyTokens.Spacing.lg.dp).padding(top = SwiftlyPlanMetric.offerPlansTop.dp).height(IntrinsicSize.Max),
                        horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.plansGap.dp)) {
                        if (monthly != null || !pricesShown)
                            PlanTile(translated("Beliebt"), translated("Monatlich"), monthly?.price, translated("im Monat"),
                                     chosen != null && chosen == monthly?.productId, Modifier.weight(1f)) { choose(monthly?.productId) }
                        if (lifetime != null || !pricesShown)
                            PlanTile(null, translated("Für immer"), lifetime?.price, translated("einmalig"),
                                     chosen != null && chosen == lifetime?.productId, Modifier.weight(1f)) { choose(lifetime?.productId) }
                    }
                }
                if (offers.isNotEmpty() || !pricesShown) {
                    Row(Modifier.padding(horizontal = SwiftlyTokens.Spacing.lg.dp).padding(top = SwiftlyPlanMetric.offerTipsTop.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.tipsGap.dp)) {
                        Text(translated("Danke ☕"), style = giftFont(13f), color = Theme.fontVeryQuiet, maxLines = 1,
                             modifier = Modifier.padding(start = SwiftlyPlanMetric.tipsLeadLabel.dp, end = SwiftlyTokens.Spacing.xs.dp))
                        support.tips.forEach { tip ->
                            val offer = offers.firstOrNull { it.productId == tip.productId }
                            if (offer == null && pricesShown) return@forEach
                            TipChip(offer?.price, chosen == tip.productId, offer?.owned == true, Modifier.weight(1f)) { choose(offer?.productId) }
                        }
                    }
                }
                de.paulherter.swiftly.share.Share.ReceiveRow(app, close)
                Spacer(Modifier.height(SwiftlyPlanMetric.offerBottom.dp))
            }

            // The footer stays: the purchase and the terms.
            val label = when (chosen) {
                null -> translated("Wähl eine Option")
                monthly?.productId -> translated("Für %@ im Monat unterstützen", price[chosen].orEmpty())
                lifetime?.productId -> translated("Mit %@ unterstützen", price[chosen].orEmpty())
                else -> translated("Mit %@ Danke sagen", price[chosen].orEmpty())
            }
            Column(Modifier.fillMaxWidth().padding(horizontal = SwiftlyTokens.Spacing.lg.dp)
                       .padding(top = SwiftlyPlanMetric.footerTop.dp, bottom = SwiftlyPlanMetric.footerBottom.dp),
                   verticalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.footerGap.dp)) {
                SwiftlyButton(label, SwiftlyButtonStyle(SwiftlyButtonMode.Primary, look = AppLogin.buttons.copy(lockedFill = Theme.raised)),
                              onClick = onBuy@{
                    val id = chosen ?: return@onBuy
                    jerk(Jerk.Medium)
                    buying = true
                    activity?.let { support.channel.buy(it, id) }
                    // The sheet stays up; a purchase that was cancelled lets the person choose again.
                    buying = false
                }, modifier = Modifier.fillMaxWidth(), enabled = chosen != null && !buying && activity != null)
                Row(Modifier.fillMaxWidth().padding(top = SwiftlyPlanMetric.legalTop.dp),
                    horizontalArrangement = Arrangement.spacedBy(SwiftlyPlanMetric.legalGap.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically) {
                    LegalLink(translated("Wiederherstellen")) { support.channel.refresh() }
                    Text("·", style = giftFont(11f, FontWeight.Medium), color = Theme.fontVeryQuiet)
                    LegalLink(translated("Bedingungen"), translated("Nutzungsbedingungen")) { uri.openUri(TERMS_URL) }
                    Text("·", style = giftFont(11f, FontWeight.Medium), color = Theme.fontVeryQuiet)
                    LegalLink(translated("Datenschutz")) { uri.openUri(PRIVACY_URL) }
                }
            }
        }
        LookCloseButton(Modifier.align(Alignment.TopEnd).offset(y = 4.dp - Handle).padding(end = 8.dp), dark = true, action = close)
    }
}

/** Play delivered no prices: say so (`SwiftlyPlanCard.Problem`), nothing fake, and let the person ask again. */
@Composable
private fun PricesUnavailableCard(onRetry: () -> Unit) {
    Box(Modifier.padding(horizontal = SwiftlyTokens.Spacing.lg.dp).padding(top = SwiftlyPlanMetric.offerProblemTop.dp)) {
        SwiftlyPlanCard.Problem(translated("Preise sind gerade nicht verfügbar"),
            translated("Google Play hat nicht geantwortet. Das passiert ohne Internet oder wenn Käufe auf deinem Konto eingeschränkt sind. Nichts geht verloren, und Swiftly läuft wie immer."),
            AppLook.glyph(Glyph.CloudSlash), translated("Google Play erneut fragen"), translated("Google Play erneut fragen"), AppLook.colors, onRetry)
    }
}

@Composable
private fun LegalLink(text: String, label: String = text, action: () -> Unit) {
    Box(Modifier.heightIn(min = SwiftlyPlanMetric.legalHeight.dp).pressText(action), contentAlignment = Alignment.Center) {
        Text(text, style = giftFont(11f, FontWeight.Medium).copy(textDecoration = TextDecoration.Underline), color = Theme.fontQuiet,
             maxLines = 1, modifier = Modifier.clearAndSetSemantics { contentDescription = label })
    }
}

/** One plan (`SwiftlyPlanCard.Plan`): label, price, terms, a badge, the indicator top right; choosing is state. */
@Composable
private fun PlanTile(badge: String?, title: String, price: String?, detail: String, chosen: Boolean,
                     modifier: Modifier, choose: () -> Unit) {
    SwiftlyPlanCard.Plan(title, detail, price, chosen, AppLook.glyph(Glyph.Checkmark, Strength.Bold), AppLook.colors, choose, modifier, badge = badge)
}

/** One tip as a chip (`SwiftlyPlanCard.Tip`); a tip bought before reads "Danke". */
@Composable
private fun TipChip(price: String?, chosen: Boolean, owned: Boolean, modifier: Modifier, choose: () -> Unit) {
    SwiftlyPlanCard.Tip(if (owned) translated("Danke") else price, translated("Einfach Danke ☕"), chosen, AppLook.colors, { if (!owned) choose() }, modifier)
}

// MARK: - Thanks

/**
 * The thanks, `SupportGrowThanks`, as a full sheet in the glow: the look's tile, "Danke, Name 🫶",
 * what happened, and at the bottom "Zeig mir meine Startseite" and "Fertig".
 */
@Composable
fun GrowThanksBody(app: SwiftlyApplication, close: () -> Unit, home: () -> Unit) {
    val looks = app.looks
    val look = looks.info(looks.palette.value.look)
    val name = app.username().takeIf { it != "?" }.orEmpty()
    val calm = motionReduced()
    // A tip is a thank-you only: nothing is unlocked, so nothing is promised.
    val tipOnly = !app.support.isSupporter
    val bobbing = remember { Animatable(0f) }
    val jerk = rememberJerk()
    LaunchedEffect(Unit) { jerk(Jerk.Medium) }
    LaunchedEffect(calm) {
        if (calm) return@LaunchedEffect
        bobbing.animateTo(1f, SwiftlyPlanMetric.hugAnimation())
    }
    Box(Modifier.fillMaxSize()) {
        if (!calm) RisingHearts()
        Column(Modifier.fillMaxSize()) {
            Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).padding(horizontal = 26.dp).padding(top = 100.dp - Handle),
                   horizontalAlignment = Alignment.CenterHorizontally) {
                LookTileView(looks.tileIcon(look), SwiftlyPlanMetric.thanksIcon.dp,
                             Modifier.graphicsLayer { translationY = -SwiftlyPlanMetric.thanksHug * bobbing.value * density })
                Text(if (name.isNotEmpty()) translated("Danke, %@ 🫶", name) else translated("Danke 🫶"),
                     style = giftFont(30f, FontWeight.Bold).copy(letterSpacing = (-0.6).sp, textAlign = TextAlign.Center), color = Theme.font,
                     modifier = Modifier.padding(top = 26.dp, bottom = 8.dp).semantics { heading() })
                Text(if (tipOnly) translated("Du hast Swiftly gerade beim Weitermachen geholfen. Freigeschaltet wird dafür nichts, es ist einfach nur Danke.")
                     else if (look.id != "original") translated("Du hast Swiftly gerade beim Weitermachen geholfen. %@ ist an, dein Icon und Logo auch. Schau dich um.", look.name)
                     else translated("Du hast Swiftly gerade beim Weitermachen geholfen. Looks und Icons gehören jetzt dir. Schau dich um."),
                     style = giftFont(15f).copy(lineHeight = 21.sp, textAlign = TextAlign.Center), color = Theme.fontQuiet)
                if (!tipOnly) Text(translated("Looks kannst du jederzeit im Profil wechseln."), style = giftFont(13f).copy(textAlign = TextAlign.Center),
                     color = Theme.fontVeryQuiet, modifier = Modifier.padding(top = 18.dp, start = 4.dp, end = 4.dp))
            }
            Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 12.dp, bottom = 12.dp),
                   verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (!tipOnly) GiftButton(translated("Zeig mir meine Startseite"), primary = true) { close(); home() }
                GiftButton(translated("Fertig"), primary = tipOnly, action = close)
            }
        }
    }
}

/** One heart of the thanks at a time: how far it has grown and risen (0…1, `easeOut` cubic) and how visible it is. */
internal data class RisingHeart(val rise: Float, val alpha: Float) {
    companion object {
        private const val ROUND = 4.6f

        fun at(elapsed: Float, delay: Float): RisingHeart {
            val local = elapsed - delay
            if (local < 0f) return RisingHeart(0f, 0f)
            val phase = (local / ROUND) % 1f
            val left = 1f - phase
            return RisingHeart(1f - left * left * left, if (phase < 0.2f) phase / 0.2f * 0.9f else 0.9f * (1f - (phase - 0.2f) / 0.8f))
        }
    }
}

/** The hearts' places on a 390 wide sheet, their size and when they start (`RisingHearts`). */
private val hearts = listOf(Triple(92f, 22f, 0f), Triple(272f, 26f, 1.2f), Triple(150f, 16f, 2.4f), Triple(236f, 18f, 3.3f))

/** Hearts rising behind the thanks (`RisingHearts`). The caller leaves them out where motion is reduced. */
@Composable
private fun RisingHearts() {
    val elapsed = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(Unit) {
        val start = withFrameNanos { it }
        while (true) withFrameNanos { elapsed.floatValue = ((it - start) / 1e9).toFloat() }
    }
    BoxWithConstraints(Modifier.fillMaxSize().clearAndSetSemantics { }) {
        val scale = maxWidth.value / 390f
        hearts.forEach { (x, size, delay) ->
            Symbol(Glyph.HeartFilled, size.dp, color = Theme.font, modifier = Modifier.graphicsLayer {
                val heart = RisingHeart.at(elapsed.floatValue, delay)
                val grown = 0.6f + 0.4f * heart.rise
                scaleX = grown; scaleY = grown; alpha = heart.alpha
                translationX = x * scale * density
                translationY = (290f - Handle.value - 170f * heart.rise) * density
            })
        }
    }
}

/** What the person's support reads as in a settings row: monthly, for life, or just thanks. */
fun supportPlanText(app: SwiftlyApplication): String = when (app.store.rememberValue(Support.PLAN)) {
    "monthly" -> translated("Monatlich dabei")
    "lifetime" -> translated("Unterstützer für immer")
    else -> translated("Danke")
}
