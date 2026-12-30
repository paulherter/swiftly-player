package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.delay

/**
 * tvOS `pinEntry`: four boxes, a dot per digit, the next one to fill has the edge. The field behind them takes the digits from the
 * remote's keyboard or its number keys; every digit goes to the core, which checks at the fourth and words the line below.
 */
@Composable
internal fun TvPinEntry(pin: de.paulherter.swiftly.rustcore.ProfilePinPart, send: (LoginFlowIntent) -> Unit) {
    val filled = pin.filled.toInt()
    var text by remember { mutableStateOf("") }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { delay(2 * TvTheme.focusDeadline); runCatching { focus.requestFocus() }; keyboard?.show() }
    LaunchedEffect(filled) { if (text.length > filled) text = text.take(filled) }
    // The field is disabled during the check and the shake, which takes its focus and the keyboard; for the next try both come back.
    val shaking = pin.wrong && filled > 0  // the core's `wrong` stays until the next digit, the boxes are emptied after the shake
    LaunchedEffect(shaking, pin.checking) {
        if (pin.shake > 0u && !shaking && !pin.checking) { delay(TvTheme.focusDeadline); runCatching { focus.requestFocus() }; keyboard?.show() }
    }
    // The shake, then the core empties the boxes; with Reduce Motion the red line alone says it, for the same time.
    val shakeX = remember { androidx.compose.animation.core.Animatable(0f) }
    val still = de.paulherter.swiftly.shared.motionReduced()
    LaunchedEffect(pin.shake) {
        if (pin.shake == 0u) return@LaunchedEffect
        if (still) delay(450)
        else for (target in floatArrayOf(-10f, 10f, -8f, 8f, -4f, 0f)) shakeX.animateTo(target, androidx.compose.animation.core.tween(75, easing = androidx.compose.animation.core.FastOutSlowInEasing))
        send(LoginFlowIntent.PlexPinSettled)
    }
    Box(Modifier.padding(top = 10.dp).graphicsLayer { translationX = shakeX.value * density }) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            repeat(4) { i ->
                val shape = smoothRoundedShape(TvTheme.cornerCover)
                Box(Modifier.size(60.dp, 80.dp).clip(shape).background(Theme.raised)
                        .then(if (i == filled && !pin.checking) Modifier.border(2.dp, Theme.font, shape) else Modifier),
                    contentAlignment = Alignment.Center) {
                    if (i < filled) Box(Modifier.size(14.dp).background(Theme.font, CircleShape))
                }
            }
        }
        // autofill-ok: a profile PIN is neither a password to save nor a one-time code to fill.
        BasicTextField(text, { new ->
            val digits = new.filter(Char::isDigit).take(4)
            val have = text.length
            text = digits
            if (digits.length > have) digits.drop(have).forEach { send(LoginFlowIntent.PlexPinDigit(it.toString())) }
            else repeat(have - digits.length) { send(LoginFlowIntent.PlexPinDelete) }
        }, enabled = !pin.checking && !shaking, singleLine = true,
            textStyle = TvTheme.body.copy(color = Color.Transparent), cursorBrush = SolidColor(Color.Transparent),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
            keyboardActions = KeyboardActions(onDone = { keyboard?.hide() }),
            modifier = Modifier.matchParentSize().alpha(TvSpec.hiddenFieldOpacity).focusRequester(focus).remoteBarField())
    }
    Box(Modifier.height(20.dp), contentAlignment = Alignment.Center) {
        if (tvPinError(pin) == null) Text(pin.hint, style = TvTheme.small, color = Theme.fontQuiet)
    }
}

/** What went wrong with the last PIN, or null; the page shows it above the boxes, where the keyboard does not cover it. */
internal fun tvPinError(pin: de.paulherter.swiftly.rustcore.ProfilePinPart): String? =
    pin.locked ?: pin.hint.takeIf { pin.wrong && it.isNotEmpty() }
