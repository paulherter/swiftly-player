package de.paulherter.swiftly.share

import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.rustcore.SharePurchase

/** The Play build knows purchases of Google Play only. */
@Suppress("UNUSED_PARAMETER")
internal fun webPurchase(app: SwiftlyApplication): SharePurchase? = null

/** Google Play names the purchases some time after the start. */
internal const val ASKS_STORE = true

/** The page with the plans stands there instead. */
internal const val CODE_LINE = ""
