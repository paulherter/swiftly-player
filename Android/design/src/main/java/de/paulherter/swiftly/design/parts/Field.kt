// Twin of Parts/Field.swift: the input field and the search field. Chrome shared by both: filled surface, token corner, focus line.
// Height is a minimum so a larger system font grows the field instead of clipping its row.
//
// iOS -> Android: `TextField`/`SecureField` is one `BasicTextField` whose visual transformation switches (Android keeps the one
// field mounted, so autofill does not see a swap); AutoFill hints come from `ContentType`; keyboard type, capitalization and ime
// action are `KeyboardOptions`. The FocusState bindings are `focused` + `onFocusedChange`.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.motion

object SwiftlyFieldRules {
    /** The focus line shows only while focused and operable (a disabled field has no focus). */
    fun focusOpacity(focused: Boolean, enabled: Boolean): Float = if (focused && enabled) 1f else 0f
    /** Whether the eye is on: only a secret field with text in it, and not for fields that opt out. */
    fun showsEye(secret: Boolean, reveal: Boolean, hasText: Boolean): Boolean = secret && reveal && hasText
    fun scale(pressed: Boolean): Float = if (pressed) SwiftlyTokens.State.pressedScale else 1f
}

/** Chrome shared by the input field and the search field: filled surface, token corner, focus line. */
@Composable
internal fun SwiftlyFieldChrome(
    minHeight: Float, focused: Boolean, enabled: Boolean, modifier: Modifier = Modifier,
    endPadding: Float = SwiftlyTokens.Spacing.lg, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit,
) {
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.field.dp)
    val line by animateFloatAsState(SwiftlyFieldRules.focusOpacity(focused, enabled), motion(SwiftlyMotion.Role.Toggle), label = "fieldFocus")
    val edge = SwiftlyTokens.Colors.borderEdge.color
    Row(
        modifier.fillMaxWidth().heightIn(min = minHeight.dp).clip(shape).background(SwiftlyTokens.Colors.surfaceControl.color)
            .then(if (line > 0f) Modifier.border(SwiftlyPartsTheme.fieldFocusLine.dp, edge.copy(alpha = edge.alpha * line), shape) else Modifier)
            .padding(start = SwiftlyTokens.Spacing.lg.dp, end = endPadding.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) { content() }
}

/**
 * A small trailing icon button (eye, clear): the glyph stays small, the touch target reaches 44 pt, and the press goes through
 * the Reduce Motion fallback like the other parts.
 */
@Composable
fun SwiftlyFieldIconButton(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val source = remember { MutableInteractionSource() }
    Box(
        modifier.size(SwiftlyPartsTheme.minTarget.dp)
            .semantics { contentDescription = label }
            .swiftlyPressable(source, SwiftlyTokens.State.pressedScale, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { content() }
}

/** How a field capitalises what is typed. */
enum class SwiftlyFieldCapitalization { Never, Words, Sentences }

enum class SwiftlyFieldKind { Plain, Username, Password }

/**
 * Input field: one line of text with an optional leading icon, and for secrets an eye that shows the text. Model-free: the value,
 * an icon slot, the placeholder and the two eye labels go in; what the field is for ([kind], [address]) tells the keyboard and
 * AutoFill; the submit action comes out.
 *
 * @param focusRequest the page asks for the cursor (an empty tap on the button): each new value moves it here.
 * @param focused / onFocusedChange an optional outside focus state: the field reports its focus and follows what the caller sets.
 */
@Composable
fun SwiftlyField(
    text: String,
    onTextChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    icon: (@Composable () -> Unit)? = null,
    secret: Boolean = false,
    reveal: Boolean = true,
    eye: (@Composable () -> Unit)? = null,
    eyeOff: (@Composable () -> Unit)? = null,
    showLabel: String = "",
    hideLabel: String = "",
    kind: SwiftlyFieldKind = SwiftlyFieldKind.Plain,
    address: Boolean = false,
    focusRequest: Int = 0,
    focused: Boolean? = null,
    onFocusedChange: ((Boolean) -> Unit)? = null,
    capitalization: SwiftlyFieldCapitalization = SwiftlyFieldCapitalization.Never,
    imeAction: ImeAction = ImeAction.Go,
    enabled: Boolean = true,
    /** The cursor's colour: the app's accent (on iOS the text field takes the app's tint). */
    cursor: Color = SwiftlyTokens.Colors.accentSelection.color,
    /** Goes on the text line itself: the app's autofill registration, which follows that line's focus and frame. */
    entryModifier: Modifier = Modifier,
    onSubmit: () -> Unit = {},
) {
    var shows by remember { mutableStateOf(false) }
    var hasFocus by remember { mutableStateOf(false) }
    val requester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    LaunchedEffect(focusRequest) { if (focusRequest != 0) requester.requestFocus() }
    LaunchedEffect(focused) {
        if (focused == true && !hasFocus) requester.requestFocus()
        if (focused == false && hasFocus) focusManager.clearFocus()
    }
    val eyeOn = SwiftlyFieldRules.showsEye(secret, reveal, text.isNotEmpty())
    val textStyle = partText(SwiftlyTokens.TypeScale.labelField)
        .copy(color = if (enabled) SwiftlyTokens.Colors.textPrimary.color else SwiftlyTokens.Colors.textTertiary.color)
    SwiftlyFieldChrome(
        SwiftlyTokens.Size.field, hasFocus, enabled,
        // The whole field takes the tap, not only the text line inside it; the text line and the eye keep their own taps.
        modifier.then(if (enabled) Modifier.pointerInput(Unit) { detectTapGestures { if (!hasFocus) requester.requestFocus() } } else Modifier),
        // The 44 pt target replaces the field's right inner padding, so the field does not grow.
        endPadding = if (eyeOn) 0f else SwiftlyTokens.Spacing.lg,
    ) {
        Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.fieldIconGap.dp), verticalAlignment = Alignment.CenterVertically) {
            if (icon != null) Box(Modifier.width(SwiftlyPartsTheme.fieldIconColumn.dp).clearAndSetSemantics { }, contentAlignment = Alignment.Center) {
                CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) { icon() }
            }
            BasicTextField(
                text, onTextChange, Modifier.weight(1f).focusRequester(requester)
                    .onFocusChanged { if (hasFocus != it.isFocused) { hasFocus = it.isFocused; onFocusedChange?.invoke(it.isFocused) } }
                    .then(entryModifier),
                enabled = enabled, textStyle = textStyle, singleLine = true,
                cursorBrush = SolidColor(cursor),
                visualTransformation = if (secret && !shows) PasswordVisualTransformation() else VisualTransformation.None,
                keyboardOptions = KeyboardOptions(
                    capitalization = when (capitalization) {
                        SwiftlyFieldCapitalization.Never -> KeyboardCapitalization.None
                        SwiftlyFieldCapitalization.Words -> KeyboardCapitalization.Words
                        SwiftlyFieldCapitalization.Sentences -> KeyboardCapitalization.Sentences
                    },
                    autoCorrectEnabled = false,
                    keyboardType = if (secret) KeyboardType.Password else if (address) KeyboardType.Uri else KeyboardType.Text,
                    imeAction = imeAction,
                ),
                keyboardActions = KeyboardActions(onAny = { onSubmit() }),
                decorationBox = { inner ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (text.isEmpty()) BasicPlaceholder(placeholder, textStyle)
                        inner()
                    }
                },
            )
        }
        if (eyeOn) {
            SwiftlyFieldIconButton(if (shows) hideLabel else showLabel, { shows = !shows }, Modifier.padding(start = SwiftlyPartsTheme.fieldIconGap.dp)) {
                CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) {
                    if (shows) eyeOff?.invoke() else eye?.invoke()
                }
            }
        }
    }
}

@Composable
private fun BasicPlaceholder(text: String, style: androidx.compose.ui.text.TextStyle) {
    androidx.compose.foundation.text.BasicText(text, Modifier, style.copy(color = SwiftlyTokens.Colors.textTertiary.color), maxLines = 1)
}

/** `filled`: the grey field of a header. `floating`: a glass capsule that floats over the page (the Search page's own field). */
enum class SwiftlySearchFieldMode { Filled, Floating }

/**
 * Search field: a filled field with a magnifier and a clear button. The focus is the app's (a Cancel button next to it can dismiss
 * the keyboard), so it comes in as [focused] + [onFocusedChange].
 */
@Composable
fun SwiftlySearchField(
    text: String,
    onTextChange: (String) -> Unit,
    placeholder: String,
    clearLabel: String,
    icon: @Composable () -> Unit,
    clearIcon: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    mode: SwiftlySearchFieldMode = SwiftlySearchFieldMode.Filled,
    focused: Boolean = false,
    onFocusedChange: (Boolean) -> Unit = {},
    onSubmit: () -> Unit = {},
) {
    var hasFocus by remember { mutableStateOf(false) }
    val requester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    // A field that takes over from another page's field (its first letter typed there) has the focus in the same frame it appears in: an
    // effect that starts a moment later left the next letter without a field, and it was lost (F-308).
    DisposableEffect(Unit) {
        if (focused) runCatching { requester.requestFocus() }
        onDispose { }
    }
    LaunchedEffect(focused) {
        if (focused && !hasFocus) requester.requestFocus()
        if (!focused && hasFocus) focusManager.clearFocus()
    }
    // On the glass pill (floating) the typed word and the symbols are pure white (`text.on-glass`), the prompt one step down (text.secondary).
    val floating = mode == SwiftlySearchFieldMode.Floating
    // The whole field takes the tap, not only its line of text: a tap above or below the prompt did nothing.
    val takesTap = Modifier.pointerInput(Unit) { detectTapGestures { if (!hasFocus) requester.requestFocus() } }
    val textStyle = partText(SwiftlyTokens.TypeScale.labelField).copy(color = (if (floating) SwiftlyTokens.Colors.textOnGlass else SwiftlyTokens.Colors.textPrimary).color)
    val promptStyle = if (floating) textStyle.copy(color = SwiftlyTokens.Colors.textSecondary.color) else textStyle
    // The cursor belongs to the field: a field that starts with a text (the first letter carried over from another page) puts it
    // behind that text, and a text that changes from outside moves it to the end; typing keeps the field's own selection.
    var field by remember { mutableStateOf(TextFieldValue(text, TextRange(text.length))) }
    if (field.text != text) field = TextFieldValue(text, TextRange(text.length))
    val entry: @Composable (Modifier) -> Unit = { m ->
        BasicTextField(
            field, { v -> field = v; if (v.text != text) onTextChange(v.text) }, m.focusRequester(requester).onFocusChanged {
                if (hasFocus != it.isFocused) { hasFocus = it.isFocused; onFocusedChange(it.isFocused) }
            },
            textStyle = textStyle, singleLine = true, cursorBrush = SolidColor(SwiftlyTokens.Colors.accentSelection.color),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onAny = { onSubmit() }),
            decorationBox = { inner ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (text.isEmpty()) BasicPlaceholder(placeholder, promptStyle)
                    inner()
                }
            },
        )
    }
    if (mode == SwiftlySearchFieldMode.Floating) {
        Row(
            modifier.fillMaxWidth().height(SwiftlyTokens.Size.searchField.dp).swiftlyGlass(SwiftlyGlass.Level.Chip, CircleShape).then(takesTap)
                .padding(start = SwiftlyTokens.Spacing.lg.dp, end = (if (text.isEmpty()) SwiftlyTokens.Spacing.lg else SwiftlyTokens.Spacing.xs).dp)
                .semantics(mergeDescendants = false) { },
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        ) {
            CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textOnGlass.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) {
                Box(Modifier.clearAndSetSemantics { }) { icon() }
            }
            entry(Modifier.weight(1f))
            if (text.isNotEmpty()) {
                // A bare glyph with the wash press.
                Box(
                    Modifier.size(SwiftlyTokens.Size.controlHeight.dp).semantics { contentDescription = clearLabel }
                        .swiftlyWashPress(onClick = { onTextChange("") }),
                    contentAlignment = Alignment.Center,
                ) {
                    CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textOnGlass.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) { clearIcon() }
                }
            }
        }
    } else {
        // The search field has its own height token, 48; the focus line is the keyboard's job here, as before.
        SwiftlyFieldChrome(SwiftlyTokens.Size.searchField, false, false, modifier.then(takesTap), endPadding = if (text.isNotEmpty()) 0f else SwiftlyTokens.Spacing.lg) {
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(SwiftlyPartsTheme.fieldIconGap.dp), verticalAlignment = Alignment.CenterVertically) {
                CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textPrimary.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) {
                    Box(Modifier.clearAndSetSemantics { }) { icon() }
                }
                entry(Modifier.weight(1f))
            }
            if (text.isNotEmpty()) {
                // A filled disc: in a field that holds text, a clear icon must read as a button, not as a character.
                SwiftlyFieldIconButton(clearLabel, { onTextChange("") }, Modifier.padding(start = SwiftlyPartsTheme.fieldIconGap.dp)) {
                    CompositionLocalProvider(LocalContentColor provides SwiftlyTokens.Colors.textTertiary.color, LocalTextStyle provides partFont(SwiftlyTokens.TypeScale.labelField)) { clearIcon() }
                }
            }
        }
    }
}
