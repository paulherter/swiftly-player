package de.paulherter.swiftly

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import de.paulherter.swiftly.rustcore.networkChanged

/**
 * Tells the core about every change of network: a Plex server on http at home has to prove itself again before it gets the
 * token. For the whole run of the app; the callback of [DownloadManager] exists only once downloads were used.
 */
internal object NetworkMoves {
    fun listen(context: Context) {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        runCatching { manager.registerDefaultNetworkCallback(Callback(::report)) }
    }

    fun report() {
        runCatching { networkChanged() }
    }

    /** [moved] for another network and for none; the network the app started in is no change. */
    class Callback(private val moved: () -> Unit) : ConnectivityManager.NetworkCallback() {
        private var first = true

        override fun onAvailable(network: Network) {
            if (!first) moved()
            first = false
        }

        override fun onLost(network: Network) {
            first = false
            moved()
        }
    }
}
