package de.paulherter.swiftly

import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook
import de.paulherter.swiftly.design.parts.SwiftlySheetCancel
import de.paulherter.swiftly.design.parts.SwiftlySheetCarrier
import de.paulherter.swiftly.design.parts.SwiftlySheetLine
import de.paulherter.swiftly.design.parts.SwiftlySheetTitle
import de.paulherter.swiftly.rustcore.CrashNoticeModel
import de.paulherter.swiftly.rustcore.crashReportCompose
import de.paulherter.swiftly.rustcore.crashReportFileName
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import java.io.File

/**
 * "Share crash report" (SP-045). An uncaught error writes version, system, time and stack to one file; the next start offers to
 * share it. What the text holds and when the file goes is the core (`crash_report`); this object owns the handler and the file.
 */
object CrashReport {
    private fun pendingFile(context: Context) = File(context.filesDir, runCatching { crashReportFileName() }.getOrDefault("Swiftly-Absturz.txt"))

    /** Before anything else runs: remembers the crash, then lets the system do what it did before. */
    fun install(context: Context) {
        val app = context.applicationContext
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            runCatching {
                val stack = android.util.Log.getStackTraceString(error)
                val version = "Swiftly ${BuildConfig.VERSION_NAME} (Build ${BuildConfig.BUILD_NUMBER})"
                val system = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}) · ${Build.MANUFACTURER} ${Build.MODEL}"
                pendingFile(app).writeText(crashReportCompose(version, system, System.currentTimeMillis() / 1000.0, thread.name, stack))
            }
            previous?.uncaughtException(thread, error)
        }
    }

    /** The pending report as a core notice, or null when there is none. */
    fun read(context: Context): CrashNoticeModel? {
        val file = pendingFile(context)
        if (!file.isFile) return null
        val notice = CrashNoticeModel(runCatching { file.readText() }.getOrNull())
        if (notice.report() == null) { runCatching { file.delete() }; return null }
        return notice
    }

    /** The notice was answered (shared or dismissed): the file goes. */
    fun close(context: Context, notice: CrashNoticeModel) {
        if (notice.answered()) runCatching { pendingFile(context).delete() }
    }

    /** The system share sheet with the report as a text file, like "Share log". */
    fun share(context: Context, text: String) {
        val folder = File(context.cacheDir, "protokoll").apply { mkdirs() }
        val file = File(folder, runCatching { crashReportFileName() }.getOrDefault("Swiftly-Absturz.txt"))
        runCatching { file.writeText(text) }.onFailure { return }
        val address = FileProvider.getUriForFile(context, "${context.packageName}.protokoll", file)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_STREAM, address)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(intent, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}

/**
 * The phone's question after a crash, in the shared sheet like the other questions. Only the two rows answer: closed any other way
 * (the scrim, a swipe, back) the report stays and the next start asks again.
 */
@Composable
fun CrashNotice() {
    val context = LocalContext.current
    var notice by remember { mutableStateOf<CrashNoticeModel?>(null) }
    var open by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        notice = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { CrashReport.read(context) }.getOrNull() }
        open = notice != null
    }
    val asked = notice ?: return
    CompositionLocalProvider(LocalSwiftlySheetLook provides appSheetLook()) {
        SwiftlySheetCarrier(open, { open = it }) {
            SwiftlySheetTitle(translated("Swiftly ist beim letzten Mal abgestürzt"), lines = 4)
            Text(translated("Den Bericht kannst du teilen. Er enthält Version, System und Fehlerort, keine Zugangsdaten."), style = Theme.small,
                 color = Theme.fontQuiet, modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.md.dp))
            SwiftlySheetLine()
            Box(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow {
                    if (!open) return@pressRow
                    open = false
                    val text = asked.report()
                    CrashReport.close(context, asked)
                    text?.let { CrashReport.share(context, it) }
                }.semantics { contentDescription = "crash-share" }, contentAlignment = Alignment.Center) {
                Text(translated("Bericht teilen"), style = Theme.buttonText, color = Theme.font)
            }
            SwiftlySheetLine()
            SwiftlySheetCancel(text = translated("Nicht teilen")) { if (open) { open = false; CrashReport.close(context, asked) } }
        }
    }
}
