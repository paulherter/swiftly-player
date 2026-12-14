package de.paulherter.swiftly

import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import de.paulherter.swiftly.rustcore.CrashNoticeModel
import de.paulherter.swiftly.rustcore.crashReportCompose
import de.paulherter.swiftly.rustcore.crashReportFileName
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

/** The phone's notice after a crash: the dialog of the other confirmations, shown once per pending report. */
@Composable
fun CrashNotice() {
    val context = LocalContext.current
    var notice by remember { mutableStateOf<CrashNoticeModel?>(null) }
    var report by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        val found = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { CrashReport.read(context) }.getOrNull() }
        notice = found; report = found?.report()
    }
    val text = report ?: return
    val answer = { notice?.let { CrashReport.close(context, it) }; report = null }
    AlertDialog(
        // Tapping outside must not throw the report away; only the two buttons answer.
        onDismissRequest = {},
        properties = androidx.compose.ui.window.DialogProperties(dismissOnClickOutside = false),
        title = { Text(translated("Swiftly ist beim letzten Mal abgestürzt")) },
        text = { Text(translated("Den Bericht kannst du teilen. Er enthält Version, System und Fehlerort, keine Zugangsdaten.")) },
        confirmButton = { TextButton(onClick = { answer(); CrashReport.share(context, text) }) { Text(translated("Bericht teilen")) } },
        dismissButton = { TextButton(onClick = answer) { Text(translated("Nicht teilen")) } })
}
