package de.paulherter.swiftly.share

import android.app.Activity
import android.app.ActivityManager
import android.content.Intent
import android.os.Bundle
import de.paulherter.swiftly.MainActivity
import de.paulherter.swiftly.PlayerActivity
import de.paulherter.swiftly.SwiftlyApplication

/**
 * Takes the link of a scanned QR code and is gone before anything is drawn. The app comes to the front exactly as it was: a film goes
 * on playing, and "Gerät verbinden" opens once the person is back on the app's pages ([Share.LinkWatcher]).
 */
class ShareLinkActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val app = application as SwiftlyApplication
        // A TV gets no link from a camera; whoever opens one there lands in the app.
        if (!app.isTv) intent?.dataString?.let(Share::linkCame)
        // This activity has a task of its own, and so has a player in the small window: neither is the app.
        val apart = setOf(javaClass.name, PlayerActivity::class.java.name)
        val running = getSystemService(ActivityManager::class.java).appTasks
            .firstOrNull { task -> runCatching { task.taskInfo?.baseActivity?.className }.getOrNull().let { it != null && it !in apart } }
        if (runCatching { running?.moveToFront() }.getOrNull() == null)
            startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
        finish()
    }
}
