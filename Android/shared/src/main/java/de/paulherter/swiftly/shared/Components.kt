package de.paulherter.swiftly.shared

import androidx.compose.animation.core.animateFloatAsState
import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp

/**
 * Mirrors `PrimaryButtonStyle` in `Sources/Shared/Style.swift`.
 *
 * **The one filled surface of the page**: white, text in `aufAkzent`, 17 Semibold, 48 high,
 * corner 10, **no border**. Never in the accent, which carries state, never the base color of a
 * button.
 *
 * The size used to be 16, and **16 is in no scale**; 17 is the sheet heading step, and a primary
 * button is at least as loud. The text was `Color.Black` instead of `aufAkzent` (#061212), the same
 * idea but a tone that exists nowhere else.
 *
 * Pressed: white at 75 percent **and** scale 0.97. Disabled: surface `area`, text
 * `schriftSehrLeise`: dimmed, not translucent.
 */
@Composable
fun PrimaryButton(text: String, released: Boolean = true, stretches: Boolean = true,
               modifier: Modifier = Modifier,
               /** Disabled on a sheet: `erhoeht`, since `area` would be invisible there (`PrimaryButtonStyle(lockedArea:)`). */
               lockedArea: Color = Theme.area, action: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val area = if (!released) lockedArea else Color.White.copy(alpha = if (pressed) 0.75f else 1f)
    val mass = pressMass(pressed)
    Box(
        modifier
            .then(if (stretches) Modifier.fillMaxWidth() else Modifier)
            .heightIn(min = Theme.buttonHeight)
            .graphicsLayer { scaleX = mass; scaleY = mass }
            .background(area, smoothRoundedShape(Theme.corner))
            .clickable(enabled = released, interactionSource = source, indication = null, onClick = action)
            .padding(horizontal = if (stretches) 0.dp else 28.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(text, style = Theme.categoryLarge,
             color = if (released) Theme.onAccent else Theme.fontVeryQuiet)
    }
}

/**
 * Mirrors `SecondaryButtonStyle`: secondary, `area`, white text, **no border**, same height as the
 * primary button (48), 15 Medium.
 *
 * `accent = true` gives the **text** the accent, not the surface, for the second way to the same
 * goal (Quick Connect under the sign-in button). Computed: `accent` on `area` gives 8.55:1.
 *
 * Pressed: surface `pressedArea` and scale 0.97. Disabled: `schriftSehrLeise`.
 */
@Composable
fun SecondaryButton(text: String, released: Boolean = true, stretches: Boolean = true, accent: Boolean = false,
               modifier: Modifier = Modifier, action: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val mass = pressMass(pressed)
    Box(
        modifier
            .then(if (stretches) Modifier.fillMaxWidth() else Modifier)
            .heightIn(min = Theme.buttonHeight)
            .graphicsLayer { scaleX = mass; scaleY = mass }
            .background(if (pressed) Theme.pressedArea else Theme.area, smoothRoundedShape(Theme.corner))
            .clickable(enabled = released, interactionSource = source, indication = null, onClick = action)
            .padding(horizontal = if (stretches) 0.dp else 22.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(text, style = Theme.buttonText,
             color = when { !released -> Theme.fontVeryQuiet; accent -> Theme.accent; else -> Theme.font })
    }
}

/**
 * The **quiet** button: no surface, text in the accent, 15 Medium, hit area 44 high. The second
 * action of an empty state or an error notice.
 */
@Composable
fun QuietButton(text: String, modifier: Modifier = Modifier, action: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val mass = pressMass(pressed)
    Box(
        modifier.heightIn(min = Theme.stillHeight)
            .graphicsLayer { scaleX = mass; scaleY = mass; alpha = 1f - (1f - Motion.PressOpacity) * (1f - mass) / (1f - Motion.PressMetric) }
            .clickable(interactionSource = source, indication = null, onClick = action)
            .padding(horizontal = 16.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(text, style = Theme.buttonText, color = Theme.accent)
    }
}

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
 * Mirrors `Eingabefeld` in `Sources/Shared/Components.swift`: icon 17 in a 20 wide column, 48 high,
 * surface, corner `eckeFeld`, text 15, placeholder `schriftSehrLeise`. **No border:** a field is a
 * filled capsule, not a drawn outline.
 *
 * Text and placeholder used to be 16, and **16 is in no scale**; the line in a field is body text,
 * so 15. The icon used `Color.White.copy(alpha = 0.42f)` (3.9:1 on `area`); `schriftSehrLeise`
 * has the same rank as the full value, 5.25:1.
 */
@Composable
fun InputField(
    text: String, change: (String) -> Unit, symbol: Glyph?, placeholder: String,
    secret: Boolean = false, address: Boolean = false, content: FieldContent = FieldContent.Plain,
    eye: Boolean = true, completion: () -> Unit = {}
) {
    // **The whole surface takes the tap**, not just the text line, as on iPhone. Before, a tap beside
    // the line did not place a cursor.
    val focus = remember { FocusRequester() }
    if (secret) VisibilityProtection()
    // The eye only switches the mask on and off (login contract); the label comes from the shared catalog.
    var shown by remember { androidx.compose.runtime.mutableStateOf(false) }
    Row(
        Modifier.fillMaxWidth().height(Theme.buttonHeight).background(Theme.area, smoothRoundedShape(Theme.cornerField))
            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { focus.requestFocus() }
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        // Icon 17 in a 20 wide column, so fields with differently wide icons line up.
        if (symbol != null) Box(Modifier.width(Theme.characterColumn), contentAlignment = Alignment.Center) {
            Symbol(symbol, 17.dp, color = Theme.fontVeryQuiet)
        }
        Box(Modifier.padding(start = if (symbol != null) 10.dp else 0.dp).weight(1f)) {
            if (text.isEmpty()) Text(placeholder, style = Theme.body, color = Theme.fontVeryQuiet)
            BasicTextField(
                value = text, onValueChange = change, singleLine = true,
                textStyle = Theme.body.copy(color = Theme.font),
                cursorBrush = SolidColor(Theme.accent),
                visualTransformation = if (secret && !shown) PasswordVisualTransformation() else VisualTransformation.None,
                keyboardOptions = KeyboardOptions(
                    keyboardType = when { secret -> KeyboardType.Password; address -> KeyboardType.Uri; else -> KeyboardType.Text },
                    autoCorrectEnabled = false, imeAction = ImeAction.Go),
                keyboardActions = KeyboardActions(onGo = { completion() }),
                modifier = Modifier.fillMaxWidth().focusRequester(focus).autofillAs(content, change)
            )
        }
        if (secret && eye) {
            Box(Modifier.size(44.dp).clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) { shown = !shown },
                contentAlignment = Alignment.Center) {
                Symbol(if (shown) Glyph.EyeSlash else Glyph.EyeOpen, 17.dp, color = Theme.fontVeryQuiet,
                    description = translated(if (shown) "Passwort verbergen" else "Passwort zeigen"))
            }
        }
    }
}

/**
 * The press scale of a button: **at once** on touch down, 0.12 s `easeOut` on release (`Theme.pressCurve`).
 * A fade-in on the finger reads as delay.
 */
@Composable
fun pressMass(pressed: Boolean): Float {
    val mass = remember { androidx.compose.animation.core.Animatable(1f) }
    androidx.compose.runtime.LaunchedEffect(pressed) {
        if (pressed) mass.snapTo(Motion.PressMetric) else mass.animateTo(1f, Motion.release())
    }
    return mass.value
}
