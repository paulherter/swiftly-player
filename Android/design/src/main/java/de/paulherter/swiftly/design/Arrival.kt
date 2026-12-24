// Twin of `arrivesStill()` and `arrivalFades` (NetworkImage.swift): whether what arrives late on a page may fade in.
package de.paulherter.swiftly.design

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf

/**
 * On by default. A detail page turns it off for everything inside it ([SwiftlyArrivesStill]): the page comes in as a whole and nothing
 * in it may animate in afterwards. Colour, logo and rows read it; a picture does not, it always dissolves once over its stand-in.
 */
val LocalArrivalFades = staticCompositionLocalOf { true }

/** Everything in [content] appears in place, without a fade, when its data arrives. */
@Composable
fun SwiftlyArrivesStill(content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalArrivalFades provides false, content = content)
}
