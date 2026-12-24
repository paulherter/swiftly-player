package de.paulherter.swiftly.share

import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.SharePurchase
import de.paulherter.swiftly.support.FlavorSupport

/** The key stored on this device while it counts: with it this device connects others like a store purchase does. */
internal fun webPurchase(app: SwiftlyApplication): SharePurchase? =
    (Share.testKey ?: FlavorSupport.countingKey(app))?.let { SharePurchase.Web(it) }

/** There is no store to wait for. */
internal const val ASKS_STORE = false
