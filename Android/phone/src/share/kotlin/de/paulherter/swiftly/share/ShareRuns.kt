package de.paulherter.swiftly.share

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.ReceiveModel
import de.paulherter.swiftly.rustcore.ReceiveStep
import de.paulherter.swiftly.rustcore.ReceivedNow
import de.paulherter.swiftly.rustcore.ReceivedSupport
import de.paulherter.swiftly.rustcore.ShareAgain
import de.paulherter.swiftly.rustcore.ShareDevice
import de.paulherter.swiftly.rustcore.ShareModel
import de.paulherter.swiftly.rustcore.SharePurchase
import de.paulherter.swiftly.rustcore.ShareStep
import de.paulherter.swiftly.rustcore.ShareText
import de.paulherter.swiftly.rustcore.SharedDevice
import de.paulherter.swiftly.rustcore.SharedDevices
import de.paulherter.swiftly.rustcore.receivedSupportStatus
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.Support
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** Letters and digits of a code. */
internal const val CODE_LENGTH = 8

/** The app's one holder over the core's `ShareModel`: connecting, listing, removing. Lives as long as the app, so "connected" arrives also when the page is gone. */
internal class GiveRun(private val app: SwiftlyApplication) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    var step by mutableStateOf<ShareStep>(ShareStep.Idle)
        private set
    /** The core's list, read again after every call: which of two answers counts is its business. */
    var devices by mutableStateOf<SharedDevices>(SharedDevices.Loading)
        private set
    /** Raised when the page closes: a late answer does not come back onto it. */
    private var turn = 0
    @Volatile private var held: Pair<String, ShareModel>? = null

    /** The store has named its purchases once since the start. */
    private val named = CompletableDeferred<Unit>()

    private fun purchases(): List<SharePurchase> =
        (Share.testPurchase?.let { listOf(it) } ?: app.support.channel.planPurchases).map { SharePurchase.Play(it.json, it.signature) } +
            listOfNotNull(webPurchase(app))

    /**
     * The purchases for a step someone waits for. Right after a cold start (a scanned link) the store may still be asked. Without any,
     * the core says that this device has no purchase of its own.
     */
    private suspend fun bought(): List<SharePurchase> {
        if (ASKS_STORE && purchases().isEmpty()) {
            withTimeoutOrNull(5_000) { named.await() }
            // A store that never answers is waited for once.
            named.complete(Unit)
        }
        val bought = purchases()
        if (bought.isEmpty() && Share.gives(app)) error("the store named no purchase")
        return bought
    }

    private suspend fun <T> ask(call: suspend (ShareModel) -> T): Result<T> = withContext(Dispatchers.IO) {
        runCatching {
            val language = Texts.language
            val model = held?.takeIf { it.first == language }?.second ?: app.rk.core().shareModel(language).also { held = language to it }
            call(model)
        }.onFailure { Support.log("Verbinden: ${it.javaClass.simpleName}") }
    }

    /** A running subscription, a second purchase, or a key (it may have replaced a monthly one) reaches the connected devices. The core sends nothing when there are none, and at most once a day. */
    fun renew() {
        named.complete(Unit)
        val bought = purchases()
        if (bought.isEmpty() || (bought.size == 1 && webPurchase(app) == null && app.store.rememberValue(Support.PLAN) !in setOf("monthly", "yearly"))) return
        scope.launch { ask { it.renew(bought) } }
    }

    /** Looks at a typed or scanned code; also "Erneut versuchen". A device being connected right now is not left for another one. */
    fun look(code: String) {
        if (step is ShareStep.Connecting) return
        val mine = ++turn
        step = ShareStep.Looking
        scope.launch {
            val answer = ask { it.look(code, bought()) }.getOrNull()
            if (mine == turn) step = answer ?: broken()
        }
    }

    /** [replace]: the id of the device that leaves for the new one, chosen by the person when both places are taken. */
    fun confirm(replace: String? = null) {
        val now = step as? ShareStep.Confirm ?: return
        val mine = turn
        step = ShareStep.Connecting(now.device, now.name)
        scope.launch {
            val answer = ask { it.confirm(replace) }.getOrNull()
            if (mine == turn) step = answer ?: broken()
            // Connected is connected, also when the page was closed meanwhile: the list shows it.
            if (answer is ShareStep.Done || mine != turn) load()
        }
    }

    fun close() {
        turn++
        held?.second?.closePage()
        step = ShareStep.Idle
    }

    fun load() {
        // "Erneut versuchen" shows at once that something happens; a list on screen stays.
        held?.second?.let { devices = it.loading() }
        scope.launch {
            val answer = ask { it.load(bought()) }.getOrNull()
            devices = held?.second?.takeIf { answer != null }?.devices()
                ?: if (devices is SharedDevices.Found) devices else SharedDevices.Failed(failure())
        }
    }

    /** This device's store has named no purchase. */
    suspend fun boughtNothing(): Boolean = runCatching { bought() }.getOrNull()?.isEmpty() == true

    /** The device with this code waits half an hour while its owner buys. Nobody waits for the answer. */
    fun hold(code: String) { scope.launch { ask { it.hold(code) } } }


    /** [failed] gets what went wrong. [going] is called right before the row goes, while it and its neighbours still stand. */
    fun remove(device: SharedDevice, failed: (String) -> Unit, going: () -> Unit = {}) {
        scope.launch {
            val bought = runCatching { bought() }.getOrElse { failed(failure().shown()); return@launch }
            val model = held?.second ?: return@launch
            if (!model.removing(device.id)) return@launch
            devices = model.devices()
            val why = ask { it.remove(device.id, bought) }.getOrElse { failure() }
            if (why == null) going() else failed(why.shown())
            devices = model.devices()
        }
    }

    private fun broken(): ShareStep = ShareStep.Failed(failure(), ShareAgain.SAME_CODE)
}

/** The app's one holder over the core's `ReceiveModel`: the code on screen, and the support that came with it. */
internal class ReceiveRun(private val app: SwiftlyApplication) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    var step by mutableStateOf<ReceiveStep>(ReceiveStep.Idle)
        private set
    /** Why a support this device had by being connected ended. */
    var ended by mutableStateOf<String?>(null)
        private set
    private var turn = 0
    @Volatile private var held: Pair<String, ReceiveModel>? = null

    private suspend fun <T> ask(call: suspend (ReceiveModel) -> T): Result<T> = withContext(Dispatchers.IO) {
        runCatching {
            val language = Texts.language
            val model = held?.takeIf { it.first == language }?.second
                ?: app.rk.core().receiveModel(if (app.isTv) ShareDevice.ANDROID_TV else ShareDevice.ANDROID, language).also { held = language to it }
            call(model)
        }.onFailure { Support.log("Holen: ${it.javaClass.simpleName}") }
    }

    private var checking = false

    /** At start, back in front and after the store spoke. Whether the service is asked decides the core. */
    fun check() {
        if (checking) return
        checking = true
        scope.launch {
            try {
                val stored = ask { it.received(Share.held(app)) }.getOrNull() ?: return@launch
                follow(stored)
                if (stored.support is ReceivedSupport.Active || stored.support is ReceivedSupport.Ended)
                    ask { it.check(Share.held(app)) }.getOrNull()?.let(::follow)
            } finally { checking = false }
        }
    }

    /** Asks for a code and waits for the other device; the code before is void. */
    fun open() {
        val mine = ++turn
        step = ReceiveStep.Opening
        scope.launch {
            val first = ask { it.open() }.getOrNull()
            // The page went while the code was on its way: nobody will see it, so nobody waits for it.
            if (mine != turn) { if (step is ReceiveStep.Idle) held?.second?.closePage(); return@launch }
            step = first ?: broken()
            if (first !is ReceiveStep.Showing) return@launch
            val last = ask { it.wait() }.getOrNull()
            // The status follows the licence even when the page was left in the last second.
            ask { it.received(Share.held(app)) }.getOrNull()?.let(::follow)
            if (mine == turn) step = last ?: broken()
        }
    }

    fun close() {
        turn++
        held?.second?.closePage()
        step = ReceiveStep.Idle
    }

    /** Seconds left for the code on screen. */
    fun left(): Int = held?.second?.left()?.toInt() ?: 0

    /** Brings the status every other part of the app reads (looks, icons, cards) in line with the licence. A purchase in this device's own store stays above it. */
    private fun follow(now: ReceivedNow) {
        val held = Share.holds(app)
        Share.hold(app, now.hold)
        when (val support = now.support) {
            is ReceivedSupport.Active -> {
                ended = null
                if (app.support.source.value != "store")
                    app.support.becameSupporter(receivedSupportStatus(support.since), fresh = !held, if (support.monthly) "monthly" else "lifetime")
            }
            is ReceivedSupport.Ended -> {
                ended = support.why.shown()
                if (!held) return
                app.support.keyStatusGone()
                // A purchase or a pasted key that still counts gives it back.
                app.support.channel.refresh()
            }
            ReceivedSupport.None, ReceivedSupport.Unreadable -> Unit
        }
    }

    private fun broken(): ReceiveStep = ReceiveStep.Failed(failure())
}

private fun failure() = ShareText(translated("Das hat nicht geklappt."), null)

/** The sentence with its day written the way the app's language writes days. */
internal fun ShareText.shown(): String = date?.let { text.replace("%@", day(it)) } ?: text

internal fun day(seconds: Double): String =
    java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG, java.util.Locale.forLanguageTag(Texts.language)).format(java.util.Date((seconds * 1000).toLong()))

/** What a field for the code keeps of the typed text. A pasted link carries the code behind its "#". */
internal fun typedCode(text: String): String =
    text.substringAfterLast('#').uppercase(java.util.Locale.ROOT).filter { it in 'A'..'Z' || it in '0'..'9' }.take(CODE_LENGTH)

/** The line under "Dieses Gerät verbinden?": which device, and whether one has to leave for it. */
internal fun question(name: String, replaces: Boolean): String =
    if (replaces) translated("%@. Zwei solche Geräte sind schon verbunden. Welches soll es ersetzen?", name) else name

/** "Warte auf Freigabe · noch 4:32". */
internal fun waitLine(left: Int): String = translated("Warte auf Freigabe · noch %lld:%@", left / 60, (left % 60).toString().padStart(2, '0'))

internal val ShareDevice.glyph: Glyph
    get() = when (this) {
        ShareDevice.IPHONE, ShareDevice.ANDROID -> Glyph.Phone
        ShareDevice.IPAD -> Glyph.Tablet
        ShareDevice.APPLE_TV, ShareDevice.ANDROID_TV -> Glyph.Tv
        ShareDevice.MAC, ShareDevice.LINUX, ShareDevice.WINDOWS -> Glyph.Laptop
        ShareDevice.ENGINE -> Glyph.Server
    }
