package de.paulherter.swiftly.share

import android.content.Intent
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import de.paulherter.swiftly.BuildConfig
import de.paulherter.swiftly.CardView
import de.paulherter.swiftly.Destination
import de.paulherter.swiftly.KernRules
import de.paulherter.swiftly.ProfileRow
import de.paulherter.swiftly.SettingGroup
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.receivedSupportHeld
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.StorePurchase
import de.paulherter.swiftly.support.Support
import de.paulherter.swiftly.support.TvSupportPanel
import de.paulherter.swiftly.support.supportSheetShow
import de.paulherter.swiftly.tv.SeparatorLine as TvSeparatorLine
import de.paulherter.swiftly.tv.TvAction
import kotlinx.coroutines.delay

/**
 * **One support on all of a person's own devices**, phone and TV. Only in builds made with `-Pshare=true` (`src/noshare` stands in
 * otherwise). Whoever bought in the store of this device connects others ("Verbundene Geräte"); whoever has the support on another
 * device gets it here ("Ich bin schon Unterstützer"). Rules, states and problem texts are the core's (`ShareModel`, `ReceiveModel`);
 * [GiveRun] and [ReceiveRun] hold them, the pages are `SharePages` and `TvSharePages`. No price, no link, no other way to buy.
 */
object Share {
    const val BUILT = true
    private const val DEVICES = "VerbundeneGeraete"
    private const val CONNECT = "GeraetVerbinden"
    private const val RECEIVE = "UnterstuetzungHolen"
    /** The page types this feature brings into `Subpage` and the TV's pages. */
    val pages: Set<String> = setOf(DEVICES, CONNECT, RECEIVE)

    /** Says whether the support of this device comes from another one, and since when its licence is missing. Written and read by the core (`hold.rs`). */
    private const val HELD = "support.received"
    private const val LINK_LIFE = 5 * 60_000L
    private const val THANKS_AFTER = 800L

    private var giving: GiveRun? = null
    private var receiving: ReceiveRun? = null
    internal fun giveRun(app: SwiftlyApplication): GiveRun = giving ?: GiveRun(app).also { giving = it }
    internal fun receiveRun(app: SwiftlyApplication): ReceiveRun = receiving ?: ReceiveRun(app).also { receiving = it }

    /** Debug proof runs: a test purchase in place of the store's. */
    internal var testPurchase: StorePurchase? = null
        private set
    internal var testKey: String? = null
        private set

    /**
     * Debug builds only: the service on this device and a test purchase of its test chain
     * (`--es testPassService http://127.0.0.1:8791 --es testPassProof <base64 of the purchase JSON>.<signature>`,
     * or a test key of it as `testPassProof`, for the direct build).
     */
    fun launched(app: SwiftlyApplication, intent: Intent?) {
        if (!BuildConfig.DEBUG) return
        intent?.getStringExtra("testPassService")?.let {
            runCatching { android.system.Os.setenv("SWIFTLY_PASS_SERVICE", it, true) }
            // The app's start already made one with the real address.
            giving = null; receiving = null
            start(app)
        }
        val proof = intent?.getStringExtra("testPassProof") ?: return
        de.paulherter.swiftly.support.PassedOn.probe(app)
        if (proof.startsWith("SS")) {
            testKey = proof
            app.support.becameSupporter(KernRules.supportStoreStatus(System.currentTimeMillis()), fresh = false, plan = "lifetime")
            return
        }
        runCatching {
            val json = String(android.util.Base64.decode(proof.substringBefore('.'), android.util.Base64.DEFAULT))
            testPurchase = StorePurchase(json, proof.substringAfter('.'))
            app.support.becameSupporter(KernRules.supportStoreStatus(System.currentTimeMillis()), fresh = false, plan = "lifetime")
        }.onFailure { Support.log("Testkauf nicht lesbar") }
    }

    /** At start: asks whether a received support still counts. Nothing happens on a device that was never connected. */
    fun start(app: SwiftlyApplication) = receiveRun(app).check()

    /** The store has named the purchases: connected devices keep theirs. */
    fun storeAnswered(app: SwiftlyApplication) {
        giveRun(app).renew()
        // A purchase of this device may have ended: a support from another device stands behind it.
        receiveRun(app).check()
    }

    /** Back in front: a TV keeps the app running for weeks, so the start alone would not notice that a support ended. */
    fun toFront(app: SwiftlyApplication) = receiveRun(app).check()

    /** Whether the support of this device comes from another one; a pasted key that ran out does not end it. */
    fun holds(app: SwiftlyApplication): Boolean = receivedSupportHeld(held(app))
    /** A support from another device ended: the line that says so. */
    fun ended(app: SwiftlyApplication): String? = receiveRun(app).ended
    internal fun held(app: SwiftlyApplication): String = app.store.rememberValue(HELD).orEmpty()
    internal fun hold(app: SwiftlyApplication, text: String) { if (text != held(app)) app.store.remember(HELD, text) }

    /** Only a purchase of this device itself ([webPurchase] in the direct build): a tip connects nothing, and neither does a connected device. */
    internal fun gives(app: SwiftlyApplication): Boolean = when (app.support.source.value) {
        "" -> false
        "store" -> !app.store.rememberValue(Support.PLAN).isNullOrEmpty()
        else -> webPurchase(app) != null
    }

    /** The link of a scanned code and when it came, until the page "Gerät verbinden" takes it. */
    private val link = mutableStateOf<Pair<String, Long>?>(null)
    /** "Gerät verbinden" is on screen and takes a link itself. */
    internal var connecting = false

    /** A QR code was scanned with the camera app ([ShareLinkActivity]). */
    internal fun linkCame(text: String) { link.value = text to System.currentTimeMillis() }

    /** Hands the link out once. A code lives five minutes, so an older one (the app asked for a sign-in first) is dropped. */
    internal fun takeLink(): String? = link.value?.let { (text, at) ->
        link.value = null
        text.takeIf { fresh(at) }
    }

    private fun fresh(at: Long): Boolean = System.currentTimeMillis() - at in 0 until LINK_LIFE

    /** Scanned by someone who has nothing to share yet: the code waits at the service while they buy (iOS `ScannedCode.buying`). */
    private val buying = mutableStateOf<String?>(null)

    /**
     * Opens "Gerät verbinden" for a link. The page only looks at the code; connecting stays the person's own tap. Without the support
     * the support page comes first, whatever the service says to the code; after a purchase the question about the scanned device follows, without scanning again.
     */
    @Composable
    fun LinkWatcher(app: SwiftlyApplication, open: (Destination) -> Unit) {
        val came = link.value
        LaunchedEffect(came) {
            when {
                came == null || connecting -> Unit
                !fresh(came.second) -> link.value = null
                else -> {
                    val code = typedCode(came.first)
                    buying.value = null
                    if (!app.support.sells || app.support.isSupporter || !giveRun(app).boughtNothing()) open(connectPage())
                    // Held or not: a code the service did not take is told after the purchase, by the page that looks at it.
                    else { takeLink(); supportSheetShow(app); buying.value = code; giveRun(app).hold(code) }
                }
            }
        }
        val waits = buying.value
        val calm = app.sheet.value == null
        LaunchedEffect(waits, calm) {
            if (waits == null || !calm) return@LaunchedEffect
            // The thanks follow the support page as a sheet of their own.
            delay(THANKS_AFTER)
            buying.value = null
            if (app.support.isSupporter) link.value = waits to System.currentTimeMillis()
        }
    }

    /** On the page: [took] gets the link that led here, or one that comes while it is open. */
    @Composable
    internal fun LinkTaker(took: (String) -> Unit) {
        DisposableEffect(Unit) { connecting = true; onDispose { connecting = false } }
        val came = link.value
        LaunchedEffect(came) { takeLink()?.let(took) }
    }

    internal fun connectPage() = Destination("geraetverbinden", translated("Gerät verbinden"), CONNECT)
    private fun devicesPage() = Destination("verbundenegeraete", translated("Verbundene Geräte"), DEVICES)

    @Composable
    fun Page(app: SwiftlyApplication, type: String, open: (Destination) -> Unit, back: () -> Unit) {
        when (type) {
            DEVICES -> if (app.isTv) TvDevicesPage(app, open, back) else DevicesPage(app, open, back)
            CONNECT -> if (app.isTv) TvConnectPage(app, back) else ConnectPage(app, back)
            // On TV the code stands in the support page itself ([TvAsk]).
            RECEIVE -> if (!app.isTv) ReceivePage(app, back) else LaunchedEffect(Unit) { back(); app.support.tvPanel.value = TvSupportPanel.Ask }
            else -> Unit
        }
    }

    /** A supporter's second row in the profile's look card. */
    @Composable
    fun DevicesRow(app: SwiftlyApplication, open: (Destination) -> Unit) {
        if (gives(app)) ProfileRow(Glyph.Laptop, translated("Verbundene Geräte"), shows = DEVICES) { open(devicesPage()) }
    }

    /** The profile's card under the look card, without a support. */
    @Composable
    fun ReceiveCard(app: SwiftlyApplication, open: (Destination) -> Unit) {
        if (!receivesAlone(app)) return
        Spacer(Modifier.height(Theme.cardGap))
        CardView { ProfileRow(Glyph.HeartFilled, translated("Ich bin schon Unterstützer"), receiveUnder(app), shows = RECEIVE) { open(receivePage()) } }
    }

    /** A store that sells nothing here hides "Swiftly unterstützen", and with it the way to the support of another device. That way needs no store. */
    private fun receivesAlone(app: SwiftlyApplication): Boolean = !app.support.available && !app.support.isSupporter

    private fun receivePage() = Destination("unterstuetzungholen", translated("Ich bin schon Unterstützer"), RECEIVE)
    @Composable
    private fun receiveUnder(app: SwiftlyApplication): String =
        receiveRun(app).ended ?: translated("Hol dir deine Looks und Icons von einem Gerät, auf dem du sie schon hast.")

    /** The support sheet of a build that sells nothing ([Support.byCode]): the code, and small under it the way to its own field [key]. */
    @Composable
    fun CodeBody(app: SwiftlyApplication, close: () -> Unit, key: @Composable () -> Unit) = CodeSheetBody(app, close, key)

    /** In the support sheet: the way for someone who has the support on another device. */
    @Composable
    fun ReceiveRow(app: SwiftlyApplication, close: () -> Unit) {
        SettingGroup("") {
            ProfileRow(Glyph.HeartFilled, translated("Ich bin schon Unterstützer"), receiveUnder(app)) {
                close()
                app.support.openPage(receivePage())
            }
        }
    }

    /** A supporter's second row in the look card of the TV's profile. */
    @Composable
    fun TvDevicesRow(app: SwiftlyApplication, modifier: Modifier, open: (Destination) -> Unit) {
        if (!gives(app)) return
        TvSeparatorLine()
        TvAction(translated("Verbundene Geräte"), Glyph.Laptop, navigation = true, modifier = modifier) { open(devicesPage()) }
    }

    /** The TV's row under "Swiftly unterstützen", without a support. */
    @Composable
    fun TvReceiveRow(app: SwiftlyApplication) {
        if (!receivesAlone(app)) return
        TvAction(translated("Ich bin schon Unterstützer"), Glyph.HeartFilled, navigation = true) { app.support.tvPanel.value = TvSupportPanel.Ask }
        TvSeparatorLine()
    }

    /** The TV's support page [ask] with "Ich bin schon Unterstützer" under it; chosen, the code takes its place. */
    @Composable
    fun TvAsk(app: SwiftlyApplication, first: FocusRequester, ask: @Composable (extra: @Composable () -> Unit) -> Unit) = TvAskOrReceive(app, first, ask)
}
