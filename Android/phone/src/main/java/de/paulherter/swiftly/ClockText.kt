package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.clockTextInLanguage

/** A clock time in the hour style of the app's language: the core's one rule, not the device's 12/24-hour setting. */
fun clockText(epochMs: Long): String =
    clockTextInLanguage(
        epochMs / 1000.0,
        java.util.TimeZone.getDefault().getOffset(epochMs) / 1000L,
        de.paulherter.swiftly.shared.Texts.language,
    )
