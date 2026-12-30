package de.paulherter.swiftly.share

import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.SharePurchase
import de.paulherter.swiftly.support.FlavorSupport

/** The key stored on this device while it counts: with it this device connects others like a store purchase does. */
internal fun webPurchase(app: SwiftlyApplication): SharePurchase? =
    (Share.testKey ?: FlavorSupport.countingKey(app))?.let { SharePurchase.Web(it) }

/** There is no store to wait for. */
internal const val ASKS_STORE = false

/** Over the code in "Swiftly unterstützen". Only here and in `src/shareDirect/assets`: it may not be in the build for Google Play. */
internal const val CODE_LINE = "Unterstützer wirst du in Swiftly aus Google Play oder dem App Store. Dann scann hier den Code."
