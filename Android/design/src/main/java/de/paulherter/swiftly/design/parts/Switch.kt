// Twin of Parts/Switch.swift: the app's own switch, flat, the knob springs with the select motion (no overshoot, as the system
// switch does). Model-free: a value, the on colour (follows the user's look), a label for TalkBack, an optional tick for the haptic.
// Alone it is a toggle; in a row the row is the toggle and shows [SwiftlySwitchGlyph].
//
// iOS -> Android: `SwiftlyRowSize` (Row.swift) is passed as [SwiftlyDevice] (Desktop = the Mac's pointer set); the SwiftUI
// environment values `isEnabled`, `swiftlyRowsActive` and `isFocused` are the parameters [enabled], [rowsActive], [focused].
// The knob shadow uses the elevation shadow (Compose cannot offset it by `y`).
package de.paulherter.swiftly.design.parts

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.ColorToken
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion

/** The switch's size: touch (phone, pad), the pointer's, the TV set. */
class SwiftlySwitchMetrics(private val size: SwiftlyDevice) {
    val track: Size
        get() = when (size) {
            SwiftlyDevice.Phone, SwiftlyDevice.Pad -> Size(SwiftlyTokens.Size.switchWidth, SwiftlyTokens.Size.switchHeight)
            SwiftlyDevice.Desktop -> SwiftlyPartsTheme.switchMac
            SwiftlyDevice.Tv -> SwiftlyPartsTheme.switchTV
        }
    val knob: Float
        get() = when (size) {
            SwiftlyDevice.Phone, SwiftlyDevice.Pad -> SwiftlyTokens.Size.switchKnob
            SwiftlyDevice.Desktop -> SwiftlyPartsTheme.switchKnobMac
            SwiftlyDevice.Tv -> SwiftlyPartsTheme.switchKnobTV
        }
    /** Gap between knob and track edge. */
    val inset: Float
        get() = when (size) {
            SwiftlyDevice.Phone, SwiftlyDevice.Pad -> (track.height - knob) / 2
            SwiftlyDevice.Desktop -> SwiftlyPartsTheme.switchInsetMac
            SwiftlyDevice.Tv -> SwiftlyPartsTheme.switchInsetTV
        }
}

object SwiftlySwitch {
    // Pure rules (the touch switch).
    val trackWidth = SwiftlyTokens.Size.switchWidth
    val trackHeight = SwiftlyTokens.Size.switchHeight
    val knob = SwiftlyTokens.Size.switchKnob
    /** Gap between knob and track edge. */
    val inset: Float get() = (trackHeight - knob) / 2
    /** Distance the knob travels between off and on. */
    val travel: Float get() = trackWidth - knob - 2 * inset
    /** `null` = the on colour the caller passes. */
    fun trackFill(isOn: Boolean, enabled: Boolean): ColorToken? =
        if (isOn) (if (enabled) null else SwiftlyTokens.Colors.surfaceControl) else SwiftlyTokens.Colors.controlSwitchOff
}

/** The picture of a switch: track and knob, no tap of its own. A row is what is pressed; it shows its state with this. */
@Composable
fun SwiftlySwitchGlyph(
    isOn: Boolean,
    onFill: Color,
    modifier: Modifier = Modifier,
    size: SwiftlyDevice = SwiftlyDevice.current,
    enabled: Boolean = true,
    rowsActive: Boolean = true,
    focused: Boolean = false,
) {
    val m = SwiftlySwitchMetrics(size)
    val tv = size == SwiftlyDevice.Tv
    // Locked, as opposed to a column that is only not entered yet (TV).
    val locked = !enabled && rowsActive
    fun track(on: Boolean): Color = if (tv) {
        when {
            locked -> if (on) onFill.times(SwiftlyPartsTheme.switchLockedOn) else SwiftlyTokens.Colors.controlSwitchOff.color
            on -> onFill
            focused -> SwiftlyTokens.Colors.textOnAccent.color.times(SwiftlyPartsTheme.switchOffOnFocusTV)
            else -> SwiftlyTokens.Colors.controlSwitchOff.color
        }
    } else SwiftlySwitch.trackFill(on, enabled)?.color ?: onFill
    val knob = if (locked) SwiftlyPartsTheme.knobFill.times(if (tv) SwiftlyPartsTheme.switchLockedKnob else 1f) else SwiftlyPartsTheme.knobFill
    val knobColor = if (!tv && locked) SwiftlyTokens.Colors.textTertiary.color else knob
    // The knob settles without overshoot, as the system switch does (a bounce read as playful). The track's colour goes with it.
    val at by animateAlphaAsState(if (isOn) 1f else 0f, motion(SwiftlyMotion.Role.Select), LocalReduceMotion.current, label = "switchKnob")
    val travel = m.track.width - m.knob - 2 * m.inset
    val shadow = SwiftlyTokens.Shadows.knob
    Box(
        modifier.size(m.track.width.dp, m.track.height.dp).background(lerp(track(false), track(true), at), CircleShape).clearAndSetSemantics { },
        contentAlignment = Alignment.CenterStart,
    ) {
        Box(
            Modifier.offset(x = (m.inset + travel * at).dp).size(m.knob.dp)
                .then(if (tv) Modifier else Modifier.shadow((shadow.blur / 2).dp, CircleShape, clip = false,
                    ambientColor = shadow.colorToken.color, spotColor = shadow.colorToken.color))
                .background(knobColor, CircleShape),
        )
    }
}

/**
 * Own switch instead of Material's: flat, the knob moves with the select motion. [tick] is the haptic hook (the app passes
 * `haptics.select`). Alone it is a toggle; in a row the row is the toggle and shows [SwiftlySwitchGlyph].
 */
@Composable
fun SwiftlySwitch(
    isOn: Boolean,
    onChange: (Boolean) -> Unit,
    onFill: Color,
    label: String,
    modifier: Modifier = Modifier,
    size: SwiftlyDevice = SwiftlyDevice.current,
    enabled: Boolean = true,
    tick: (() -> Unit)? = null,
) {
    Box(
        modifier
            // The hit area takes the height of the row instead of inflating it.
            .fillMaxHeight()
            .semantics { contentDescription = label }
            .toggleable(
                value = isOn, enabled = enabled, role = Role.Switch,
                interactionSource = null, indication = null,
            ) { tick?.invoke(); onChange(it) },
        contentAlignment = Alignment.Center,
    ) {
        SwiftlySwitchGlyph(isOn, onFill, size = size, enabled = enabled)
    }
}
