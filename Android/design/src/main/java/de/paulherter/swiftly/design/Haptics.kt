// Twin of Haptics.swift: the one place the app's haptics come from, with the same function names.
//
// Few on purpose: a selection tick for pickers, toggles, menu rows and pull-to-refresh; a light or medium tap for a press that
// does something. Tab switches have none. Android: `View.performHapticFeedback` (honours the system's touch-feedback setting);
// like iOS it does not ask for Reduce Motion. Nothing on TV or desktop (`ProvideSwiftlyHaptics(enabled = device.isTouch)` at the app's root, `ProvideSwiftlyDesignEnvironment`). The view comes from the composition, so a part writes
// `LocalSwiftlyHaptics.current.select()`; outside a composition (no view yet) the calls do nothing.
package de.paulherter.swiftly.design

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalView

class SwiftlyHaptics(private val view: View?, private val enabled: Boolean = true) {
    enum class Weight { Light, Medium }

    /** The tick of a changed selection (picker, segment, menu row, switch, refresh). */
    fun select() {
        val v = view ?: return
        if (!enabled) return
        v.performHapticFeedback(if (Build.VERSION.SDK_INT >= 34) HapticFeedbackConstants.SEGMENT_TICK else HapticFeedbackConstants.CLOCK_TICK)
    }

    /** The tap of a press that does something. */
    fun tap(weight: Weight) {
        val v = view ?: return
        if (!enabled) return
        v.performHapticFeedback(if (weight == Weight.Light) HapticFeedbackConstants.KEYBOARD_TAP else HapticFeedbackConstants.VIRTUAL_KEY)
    }

    /** Something finished well (a gift arrived, a hint was accepted): the confirm tap. */
    fun success() {
        val v = view ?: return
        if (!enabled) return
        v.performHapticFeedback(if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.CONTEXT_CLICK)
    }

    /** Pull to refresh: the tick at the moment the refresh starts (`swiftlyRefreshable`), then the work. */
    suspend fun refresh(action: suspend () -> Unit) {
        select()
        action()
    }

    companion object {
        val None = SwiftlyHaptics(null)
    }
}

val LocalSwiftlyHaptics = compositionLocalOf { SwiftlyHaptics.None }

/** Provides haptics for the window's view; [enabled] false on TV and desktop. */
@Composable
fun ProvideSwiftlyHaptics(enabled: Boolean = true, content: @Composable () -> Unit) {
    val view = LocalView.current
    val haptics = remember(view, enabled) { SwiftlyHaptics(view, enabled) }
    CompositionLocalProvider(LocalSwiftlyHaptics provides haptics, content = content)
}
