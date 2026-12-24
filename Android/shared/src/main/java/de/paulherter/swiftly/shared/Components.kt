package de.paulherter.swiftly.shared

import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonLook
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyField
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.unit.dp

/** The button family's colours in the user's look; [locked] is the surface of a disabled main action. */
@Composable
private fun buttonLook(locked: Color = Theme.area) = SwiftlyButtonLook(
    labelOnFill = Theme.onAccent, accent = Theme.accent, lockedFill = locked, surface = Theme.area, pressedSurface = Theme.pressedArea)

/**
 * **The one filled surface of the page** (`PrimaryButtonStyle` in `Sources/Shared/Style.swift`): the family's main button. White, never
 * the accent, which carries state.
 */
@Composable
fun PrimaryButton(text: String, released: Boolean = true, stretches: Boolean = true,
               modifier: Modifier = Modifier,
               /** Disabled on a sheet: `erhoeht`, since `area` would be invisible there (`PrimaryButtonStyle(lockedArea:)`). */
               lockedArea: Color = Theme.area, action: () -> Unit) =
    SwiftlyButton(text, SwiftlyButtonStyle(SwiftlyButtonMode.Primary, stretches = stretches, look = buttonLook(lockedArea)), action,
                  if (stretches) modifier.fillMaxWidth() else modifier, enabled = released)

/** The family's second button (`SecondaryButtonStyle`): grey surface, white text. */
@Composable
fun SecondaryButton(text: String, modifier: Modifier = Modifier, action: () -> Unit) =
    SwiftlyButton(text, SwiftlyButtonStyle(SwiftlyButtonMode.Secondary, look = buttonLook()), action, modifier.fillMaxWidth())

/** What a sign-in field holds, for the system's autofill and the password manager (`InputField.Content` on iOS). */
enum class FieldContent { Plain, Username, Password }

/**
 * Registers the field with Android's autofill: a password manager sees a username or password and can
 * offer to fill it. Compose 1.7 (the BOM of this project) has no `semantics { contentType }` yet, so this
 * uses the autofill tree. [Plain] adds nothing. Not for the Plex profile PIN, which is a fixed PIN and
 * must neither be filled nor saved. The look of the field does not change.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun Modifier.autofillAs(content: FieldContent, fill: (String) -> Unit): Modifier {
    if (content == FieldContent.Plain) return this
    val autofill = androidx.compose.ui.platform.LocalAutofill.current
    val tree = androidx.compose.ui.platform.LocalAutofillTree.current
    val fillNow = androidx.compose.runtime.rememberUpdatedState(fill)
    val node = remember(content) {
        androidx.compose.ui.autofill.AutofillNode(
            autofillTypes = listOf(
                if (content == FieldContent.Password) androidx.compose.ui.autofill.AutofillType.Password
                else androidx.compose.ui.autofill.AutofillType.Username),
            onFill = { fillNow.value(it) })
    }
    androidx.compose.runtime.DisposableEffect(node) {
        tree.children[node.id] = node
        onDispose { tree.children.remove(node.id) }
    }
    return this
        .onGloballyPositioned { node.boundingBox = it.boundsInWindow() }
        .onFocusChanged { state ->
            if (state.isFocused) autofill?.requestAutofillForNode(node) else autofill?.cancelAutofillForNode(node)
        }
}

/**
 * The app's input field (iOS `SwiftlyField.app`): the package's `SwiftlyField` with the app's icons, words and accent. A [secret] one
 * keeps the window out of screenshots while it is on screen; [content] offers it to the password manager.
 */
@Composable
fun InputField(
    text: String, change: (String) -> Unit, symbol: Glyph?, placeholder: String, modifier: Modifier = Modifier,
    secret: Boolean = false, address: Boolean = false, content: FieldContent = FieldContent.Plain,
    eye: Boolean = true, completion: () -> Unit = {}
) {
    if (secret) VisibilityProtection()
    fun icon(glyph: Glyph): @Composable () -> Unit = { Symbol(glyph, 17.dp, color = LocalContentColor.current) }
    SwiftlyField(
        text, change, placeholder, modifier, icon = symbol?.let { icon(it) }, secret = secret, reveal = eye,
        eye = icon(Glyph.EyeOpen), eyeOff = icon(Glyph.EyeSlash),
        showLabel = translated("Passwort zeigen"), hideLabel = translated("Passwort verbergen"),
        address = address, cursor = Theme.accent, entryModifier = Modifier.autofillAs(content, change), onSubmit = completion,
    )
}
