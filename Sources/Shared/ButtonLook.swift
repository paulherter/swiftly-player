import SwiftUI
import SwiftlyDesign

/// The app's side of the one button family (`SwiftlyButtonStyle` in the design package): the colours that follow the
/// chosen look and the app's typeface, passed in once here. Shape, sizes, press, hover, focus, disabled and loading
/// all live in the package.
extension SwiftlyButtonLook {
    /// `area` is the grey surface: one step up (`Theme.raised`) on a panel that is itself `Theme.area`.
    static func app(area: Color = Theme.area, locked: Color? = nil) -> SwiftlyButtonLook {
        SwiftlyButtonLook(labelOnFill: Theme.onAccent, accent: Theme.accent, lockedFill: locked ?? area,
                          surface: area, pressedSurface: Theme.pressedArea)
    }
}

extension SwiftlyTypeface {
    /// The parts draw in the app's current typeface (`Font.app`: Onest on iPhone, else Inter).
    static let app = SwiftlyTypeface(font: { Font.app(size: $0.size, weight: $0.weight.fontWeight) },
                                     tracking: { AppFont.onest ? $0.tracking : 0 })
}

extension ButtonStyle where Self == SwiftlyButtonStyle {
    /// The one main action: white fill. `lockedArea` is what the disabled button sits on; `progress` draws the watched share.
    static func primary(stretches: Bool = true, lockedArea: Color = Theme.area, progress: Double? = nil,
                        size: SwiftlyButtonSize? = nil, loading: Bool = false) -> SwiftlyButtonStyle {
        SwiftlyButtonStyle(.primary, size: size, stretches: stretches, loading: loading, progress: progress,
                           look: .app(area: lockedArea), typeface: .app)
    }

    /// The start button: white fill and the play glyph (or `glyph`) in front of the label.
    static func play(stretches: Bool = true, lockedArea: Color = Theme.area, progress: Double? = nil,
                     size: SwiftlyButtonSize? = nil, glyph: Image? = nil, loading: Bool = false) -> SwiftlyButtonStyle {
        #if os(tvOS)
        // Apple TV: a 76 pt capsule, frosted at rest and white in focus (the label carries its own play glyph).
        return SwiftlyButtonStyle(.secondary, stretches: false, progress: progress,
                                  tv: SwiftlyButtonTV(height: SwiftlyTokens.TV.Size.primaryHeight))
        #else
        return SwiftlyButtonStyle(.play, size: size, stretches: stretches, loading: loading, progress: progress, glyph: glyph,
                           look: .app(area: lockedArea), typeface: .app)
        #endif
    }

    /// A second action on a grey surface. `accent` puts the label in the accent (the second route to the same goal).
    static func secondary(stretches: Bool = true, accent: Bool = false, area: Color = Theme.area,
                          size: SwiftlyButtonSize? = nil, loading: Bool = false) -> SwiftlyButtonStyle {
        SwiftlyButtonStyle(.secondary, size: size, stretches: stretches, loading: loading, tinted: accent,
                           look: .app(area: area), typeface: .app)
    }

    /// A glyph without a word. `on` puts the glyph in the accent; `filled: false` draws no surface (bars, headers).
    static func icon(stretches: Bool = false, filled: Bool = true, on: Bool = false, open: Bool = false,
                     width: CGFloat? = nil, area: Color = Theme.area, size: SwiftlyButtonSize? = nil,
                     loading: Bool = false) -> SwiftlyButtonStyle {
        SwiftlyButtonStyle(.icon, size: size, stretches: stretches, loading: loading, tinted: on, filled: filled,
                           open: open, width: width, look: .app(area: area), typeface: .app)
    }

    /// One field of the action row under the play button (glyph over a small word). `on` turns the glyph to the accent.
    static func iconColumn(on: Bool = false, open: Bool = false) -> SwiftlyButtonStyle {
        SwiftlyButtonStyle(.iconColumn, stretches: true, tinted: on, open: open, look: .app(), typeface: .app)
    }

    /// A text link in the flow.
    static var quiet: SwiftlyButtonStyle {
        SwiftlyButtonStyle(.quiet, stretches: false, look: .app(), typeface: .app)
    }
}

extension SwiftlyButton {
    /// A button with a word and an optional glyph by icon name; the style picks the mode.
    init(_ title: LocalizedStringKey, symbol: String? = nil, symbolSize: CGFloat? = nil, abbreviation: String? = nil,
         caption: LocalizedStringKey? = nil, selected: Bool = false,
         style: SwiftlyButtonStyle = .primary(), action: @escaping () -> Void) {
        self.init(title, glyph: symbol.map { Image(icon: $0, size: symbolSize) },
                  trailing: abbreviation.map { Text(verbatim: $0).foregroundStyle(Theme.onAccent.opacity(0.45)) },
                  caption: caption, selected: selected, style: style, action: action)
    }
}

extension SwiftlyLoginLook {
    /// The sign-in parts in the user's look and the app's typeface (cards are the control grey, cells one step up).
    static var app: SwiftlyLoginLook {
        SwiftlyLoginLook(card: Theme.area, cell: Theme.raised, text: Theme.font, quiet: Theme.fontQuiet, line: Theme.line,
                         accent: Theme.accent, warning: Theme.warning, typeface: .app)
    }
}

extension ButtonStyle where Self == SwiftlyButtonStyle {
    /// A text link in the flow; `accent` puts it in the accent colour ("Adresse ändern").
    static func quietLink(accent: Bool) -> SwiftlyButtonStyle {
        SwiftlyButtonStyle(.quiet, stretches: false, tinted: accent, look: .app(), typeface: .app)
    }
}
