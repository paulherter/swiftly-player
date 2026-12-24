package de.paulherter.swiftly

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonLook
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyField
import de.paulherter.swiftly.design.parts.SwiftlyFieldKind
import de.paulherter.swiftly.design.parts.SwiftlyGlyphSlot
import de.paulherter.swiftly.design.parts.SwiftlyLoginLook
import de.paulherter.swiftly.design.parts.SwiftlyServerMark
import de.paulherter.swiftly.design.parts.SwiftlyStatusLook
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.autofillAs
import de.paulherter.swiftly.shared.translated

/**
 * What the app adds to the package's sign-in family, twin of `ButtonLook.swift` (`SwiftlyLoginLook.app`, `SwiftlyButtonLook.app`),
 * `StatusLook.swift`, `loginField` / `LoginDock` in `LoginPages.swift` and `AppParts.kindPill`: the user's colours, the app's
 * icons and words, passed in once here. No part of its own: the field, the buttons, the card, the pill are package parts.
 */
object AppLogin {
    /** The sign-in parts in the user's look (cards are the control grey, cells one step up). */
    val look: SwiftlyLoginLook
        @Composable get() = SwiftlyLoginLook(card = Theme.area, cell = Theme.raised, text = Theme.font, quiet = Theme.fontQuiet, line = Theme.line,
                                              accent = Theme.accent, warning = Theme.warning)

    /** The one button family in the user's look; `area` is the grey surface. */
    val buttons: SwiftlyButtonLook
        @Composable get() = SwiftlyButtonLook(labelOnFill = Theme.onAccent, accent = Theme.accent, lockedFill = Theme.area, surface = Theme.area,
                                               pressedSurface = Theme.pressedArea)

    /** The status card in the user's look. */
    val status: SwiftlyStatusLook
        @Composable get() = SwiftlyStatusLook(title = Theme.font, text = Theme.fontQuiet, textQuiet = Theme.fontVeryQuiet, symbol = Theme.font,
                                               symbolQuiet = Theme.fontQuiet, disc = Theme.area, plate = Theme.raised, card = Theme.groupsArea,
                                               accent = Theme.accent, button = buttons)

    /** An icon of the app at [size] in the tone of the place it stands in (the field's text colour, the button's label). */
    fun glyph(glyph: Glyph, size: Float? = null, strength: Strength = Strength.Normal): SwiftlyGlyphSlot =
        { Symbol(glyph, (size ?: LocalSwiftlyGlyphSize.current).dp, color = LocalContentColor.current, strength = strength) }
}

/** The height the brand's mark has on the pill and the card (iOS `ServerKind.pillHeight`). */
internal val ServerKind.pillHeight: Float get() = when (this) { ServerKind.Jellyfin -> 26f; ServerKind.Plex -> 20f; ServerKind.Emby -> 18f }

internal fun ServerKind.brand(): Int = when (this) {
    ServerKind.Jellyfin -> R.drawable.brand_jellyfin
    ServerKind.Plex -> R.drawable.brand_plex
    ServerKind.Emby -> R.drawable.brand_emby
}

/** The brand's own mark as the card and the pill show it: its file at the kind's height, Emby's name beside it (`SwiftlyServerMark`). */
@Composable
fun ServerKindLogo(kind: ServerKind, modifier: Modifier = Modifier) {
    SwiftlyServerMark(
        logo = { m -> Image(painterResource(kind.brand()), null, m) }, height = kind.pillHeight, modifier = modifier,
        word = if (kind == ServerKind.Emby) kind.displayName else null, look = AppLogin.look,
    )
}

/**
 * The chosen kind above the step's title: its whole logo as its tile on „Welchen Server hast du?“ shows it, no pill around a small
 * mark (iOS `AppParts.kindPill`, LoginPages.swift:583). In the middle above the centred title (the sign-in steps
 * stay centred).
 */
@Composable
fun KindPill(kind: ServerKind) {
    KindMark(kind.displayName) {
        Image(painterResource(kind.brand()), null, Modifier.height((kind.pillHeight * KIND_MARK_SCALE).dp), contentScale = ContentScale.Fit)
        if (kind == ServerKind.Emby) androidx.compose.material3.Text(kind.displayName, color = Theme.font,
            style = Theme.body.copy(fontSize = de.paulherter.swiftly.design.SwiftlyTokens.TypeScale.headingCategory.size.sp, fontWeight = FontWeight.SemiBold))
    }
}

/** The same for the Swiftly Engine: the Engine tile's whole mark, 42 high (iOS `Image("EngineTileMark")…frame(height: 42)`). */
@Composable
fun EnginePill() {
    KindMark("Swiftly") { Image(painterResource(R.drawable.brand_engine), null, Modifier.height(42.dp), contentScale = ContentScale.Fit) }
}

@Composable
private fun KindMark(label: String, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    androidx.compose.foundation.layout.Column(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) { contentDescription = label },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(de.paulherter.swiftly.design.SwiftlyTokens.Spacing.sm.dp),
        content = content,
    )
}

/** The welcome tile's mark against the pill's height (iOS `AppParts.tileMarkScale`). */
internal const val KIND_MARK_SCALE = 1.4f

/** The two inputs of the sign-in: the package field with the app's icons and words (`loginField`). */
@Composable
fun LoginField(
    text: String, change: (String) -> Unit, glyph: Glyph, placeholder: String, kind: SwiftlyFieldKind = SwiftlyFieldKind.Plain,
    secret: Boolean = false, address: Boolean = false, focus: Int = 0, enabled: Boolean = true, modifier: Modifier = Modifier, submit: () -> Unit = {},
) {
    SwiftlyField(
        text, change, placeholder, modifier, icon = AppLogin.glyph(glyph, 17f), secret = secret,
        eye = AppLogin.glyph(Glyph.EyeOpen, 17f), eyeOff = AppLogin.glyph(Glyph.EyeSlash, 17f),
        showLabel = translated("Passwort zeigen"), hideLabel = translated("Passwort verbergen"),
        kind = kind, address = address, focusRequest = focus, enabled = enabled, cursor = Theme.accent,
        entryModifier = Modifier.autofillAs(when (kind) {
            SwiftlyFieldKind.Username -> FieldContent.Username
            SwiftlyFieldKind.Password -> FieldContent.Password
            SwiftlyFieldKind.Plain -> FieldContent.Plain
        }, change), onSubmit = submit,
    )
}

/** The buttons of a step, each in the one button family (`LoginDock`). */
object LoginDock {
    /** The one main action: white fill; [busy] shows the ring and stops taking taps. */
    @Composable
    fun Primary(title: String, busy: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) =
        SwiftlyButton(title, SwiftlyButtonStyle(SwiftlyButtonMode.Primary, loading = busy, look = AppLogin.buttons), onClick,
                      Modifier.fillMaxWidth(), enabled = enabled)

    /** A text link in the flow; [accent] puts it in the accent colour ("Adresse ändern"). */
    @Composable
    fun Quiet(title: String, accent: Boolean = false, onClick: () -> Unit) =
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            SwiftlyButton(title, SwiftlyButtonStyle(SwiftlyButtonMode.Quiet, stretches = false, tinted = accent, look = AppLogin.buttons), onClick)
        }

    /** A second action on a grey surface, with an optional icon in front of the word. */
    @Composable
    fun Secondary(title: String, glyph: Glyph? = null, accent: Boolean = false, onClick: () -> Unit) =
        SwiftlyButton(title, SwiftlyButtonStyle(SwiftlyButtonMode.Secondary, tinted = accent, look = AppLogin.buttons), onClick,
                      Modifier.fillMaxWidth(), glyph = glyph?.let { AppLogin.glyph(it, 18f) })
}
