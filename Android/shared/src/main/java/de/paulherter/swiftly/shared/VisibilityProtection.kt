package de.paulherter.swiftly.shared

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.view.Window
import android.view.WindowManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext
import java.util.WeakHashMap

/**
 * Screen protection while a secret field is visible (password, header value).
 *
 * Sets `FLAG_SECURE` on the activity window: the app switcher thumbnail stays blank, and
 * screenshots and recordings do not show the mask. Only while the field is attached; the player
 * is in its own activity and untouched, as is picture-in-picture. Several fields on one page
 * count; only the last one clears the flag. Mirrors the sign-in protection on iOS.
 */
@Composable
fun VisibilityProtection() {
    val context = LocalContext.current
    val window = context.activityWindow() ?: return
    // Debug builds opened with the `page` launch extra (render runs, see `DebugOpen`) are not protected:
    // the protection made every screenshot of the sign-in pages solid black. Release builds never skip it.
    val forRender = (context.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0 &&
        ((context as? ContextWrapper)?.let { var c: Context = it; while (c is ContextWrapper && c !is Activity) c = c.baseContext; (c as? Activity)?.intent?.let { i -> i?.hasExtra("page") == true || i?.hasExtra("allowScreenshots") == true } } == true)
    if (forRender) return
    DisposableEffect(window) {
        val n = (lockOut[window] ?: 0) + 1
        lockOut[window] = n
        if (n == 1) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        onDispose {
            val rest = (lockOut[window] ?: 1) - 1
            if (rest <= 0) {
                lockOut.remove(window)
                window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            } else lockOut[window] = rest
        }
    }
}

private val lockOut = WeakHashMap<Window, Int>()

private tailrec fun Context.activityWindow(): Window? = when (this) {
    is Activity -> window
    is ContextWrapper -> baseContext.activityWindow()
    else -> null
}
