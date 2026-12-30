package de.paulherter.swiftly.tv

import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.foundation.Canvas
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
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
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.AppLog
import de.paulherter.swiftly.LogFile
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.LogLinkModel
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import java.net.Inet4Address
import java.net.NetworkInterface
import java.net.ServerSocket
import java.security.SecureRandom
import kotlin.concurrent.thread

/**
 * "Protokoll teilen" on Android TV (SP-044), mirrors `TVLogLink` on tvOS: the TV has no share sheet, so it serves the log of
 * the last hour on the local network for as long as the page is open and shows the address as a QR code. What the file
 * holds, the secret in the path and what a request gets back is the core (`LogLinkModel`); this class owns only the socket
 * and the address of the TV.
 */
class TvLogServer {
    private var socket: ServerSocket? = null

    /** The address for the QR code, or null when the TV has no network address or the socket did not open. */
    fun start(body: String = LogFile.text()): String? {
        val host = localAddress() ?: return null
        val model = LogLinkModel(SecureRandom().generateSeed(16), body)
        val server = runCatching { ServerSocket(0) }.getOrNull() ?: return null
        socket = server
        val limit = model.maxRequest().toInt()
        thread(name = "TvLogServer", isDaemon = true) {
            while (!server.isClosed) {
                val client = runCatching { server.accept() }.getOrNull() ?: break
                // A request is short; a silent client must not hold the loop.
                runCatching {
                    client.soTimeout = 3000
                    client.use {
                        val head = java.io.ByteArrayOutputStream()
                        val buffer = ByteArray(2048)
                        while (head.size() < limit && !head.toString(Charsets.ISO_8859_1).contains("\r\n\r\n")) {
                            val n = it.getInputStream().read(buffer)
                            if (n < 0) break
                            head.write(buffer, 0, n)
                        }
                        it.getOutputStream().write(model.answer(head.toByteArray()).bytes)
                        it.getOutputStream().flush()
                    }
                }
            }
        }
        AppLog.writeOut("[Protokoll] liegt im Netz bereit (Port ${server.localPort})")
        return model.url(host, server.localPort.toUShort())
    }

    fun stop() {
        runCatching { socket?.close() }
        socket = null
    }

    private fun localAddress(): String? = runCatching {
        NetworkInterface.getNetworkInterfaces().toList()
            .filter { it.isUp && !it.isLoopback && !it.isVirtual }
            .flatMap { it.inetAddresses.toList() }
            .firstOrNull { it is Inet4Address && it.isSiteLocalAddress }?.hostAddress
    }.getOrNull()
}

private val gaps = SwiftlyTokens.TV.Spacing
/** The code page's measures (tvOS `CodeHost`: text 1100 pt wide, code 360 pt with 24 pt of white around it). */
private val codeTextWidth = 550.dp
private val codeSize = 180.dp
private val codeFrame = tvDp(2 * gaps.md)

/** Mirrors `TVLogLinkHost`: the code while the log is on the network, a line when it could not be put there. */
@Composable
fun TvLogLinkPage(app: SwiftlyApplication, back: () -> Unit, body: String? = null, done: (() -> Unit)? = null) {
    val server = remember { TvLogServer() }
    var address by remember { mutableStateOf<String?>(null) }
    var failed by remember { mutableStateOf(false) }
    // The socket opens off the main thread; stop() runs when the page goes.
    LaunchedEffect(Unit) {
        address = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { if (body != null) server.start(body) else server.start() }
        failed = address == null
    }
    DisposableEffect(Unit) { onDispose { server.stop() } }
    BackHandler(onBack = back)
    val focus = firstFocus()
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        Column(Modifier.fillMaxSize().padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.page), vertical = 30.dp),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            Text(translated("Protokoll teilen"), style = TvTheme.titleLarge, color = Theme.fontText)
            Text(if (failed) translated("Das Protokoll ließ sich nicht bereitstellen. Prüf, ob der Fernseher im WLAN ist.")
                 else translated("Scann den Code mit dem Handy, im selben WLAN wie der Fernseher. Er gilt nur, solange dieses Fenster offen ist."),
                 style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center,
                 modifier = Modifier.width(codeTextWidth).padding(top = tvDp(gaps.sm)))
            // The place of the code is reserved while the address is not there, so nothing jumps when it arrives.
            // At 260 the page with two buttons ran past the 540 dp of a TV screen and cut title and buttons.
            Box(Modifier.padding(top = tvDp(gaps.xl + gaps.xs)).size(codeSize + codeFrame), contentAlignment = Alignment.Center) {
                androidx.compose.animation.AnimatedVisibility(address != null, enter = androidx.compose.animation.fadeIn(tvTween(TV_SELECT_MS)),
                                                              exit = androidx.compose.animation.ExitTransition.None) {
                    address?.let { QrCode(it, codeSize, translated("QR-Code zum Protokoll"), codeFrame) }
                }
            }
            TvButton(translated("Zurück"), modifier = Modifier.padding(top = tvDp(gaps.xl)).focusRequester(focus)) { back() }
            // After a crash the page also answers the notice: the report was handed over, so it is done.
            done?.let { TvButton(translated("Fertig"), modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.md))) { it() } }
        }
    }
}

/** True while the crash notice covers Home: the page below is out of reach of focus (`LocalFocusLocked`). */
internal val crashNoticeShown = mutableStateOf(false)

/** After a crash on a TV (SP-045): the notice first, then the same QR page as "Protokoll teilen", serving the crash report. */
@Composable
fun TvCrashNotice() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val app = context.applicationContext as SwiftlyApplication
    var notice by remember { mutableStateOf<de.paulherter.swiftly.rustcore.CrashNoticeModel?>(null) }
    var report by remember { mutableStateOf<String?>(null) }
    var showCode by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        val found = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { de.paulherter.swiftly.CrashReport.read(context) }.getOrNull() }
        notice = found; report = found?.report()
    }
    val text = report ?: return
    val answer = { notice?.let { de.paulherter.swiftly.CrashReport.close(context, it) }; report = null }
    DisposableEffect(Unit) { crashNoticeShown.value = true; onDispose { crashNoticeShown.value = false } }
    // Back on the code page returns to the notice; only "Fertig" answers it.
    if (showCode) { TvLogLinkPage(app, back = { showCode = false }, body = text, done = answer); return }
    BackHandler(onBack = answer)
    val focus = firstFocus()
    Box(Modifier.fillMaxSize().background(Theme.reason), contentAlignment = Alignment.Center) {
        Column(Modifier.padding(horizontal = tvDp(SwiftlyTokens.TV.Spacing.page)), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(translated("Swiftly ist beim letzten Mal abgestürzt"), style = TvTheme.titleLarge, color = Theme.fontText, textAlign = TextAlign.Center)
            Text(translated("Den Bericht kannst du teilen. Er enthält Version, System und Fehlerort, keine Zugangsdaten."),
                 style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center,
                 modifier = Modifier.width(560.dp).padding(top = 10.dp))
            TvButton(translated("Bericht teilen"), modifier = Modifier.padding(top = 28.dp).focusRequester(focus)) { showCode = true }
            TvButton(translated("Nicht teilen"), modifier = Modifier.padding(top = tvDp(SwiftlyTokens.TV.Spacing.md))) { answer() }
        }
    }
}

/** A QR code: dark modules on a white card with the code's own quiet border ([frame], both sides together), drawn without smoothing. */
@Composable
internal fun QrCode(address: String, size: androidx.compose.ui.unit.Dp = 176.dp, description: String,
                    frame: androidx.compose.ui.unit.Dp = TvSpec.plexQrFrame) {
    val matrix = remember(address) {
        runCatching {
            QRCodeWriter().encode(address, BarcodeFormat.QR_CODE, 0, 0,
                mapOf(EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.M, EncodeHintType.MARGIN to 0))
        }.getOrNull()
    } ?: return
    // The description is generic on purpose: a log link holds a secret, so the address is never read out.
    Box(Modifier.size(size + frame).clip(smoothRoundedShape(TvTheme.cornerGrey)).background(SwiftlyTokens.Colors.baseWhite.color)
            .semantics { contentDescription = description; role = androidx.compose.ui.semantics.Role.Image },
        contentAlignment = Alignment.Center) {
        Canvas(Modifier.size(size)) {
            val cell = this.size.width / matrix.width
            for (y in 0 until matrix.height) for (x in 0 until matrix.width) {
                if (matrix[x, y]) drawRect(SwiftlyTokens.Colors.baseBlack.color, Offset(x * cell, y * cell), Size(cell + 0.5f, cell + 0.5f))
            }
        }
    }
}
