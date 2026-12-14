import JellyfinKit
import SwiftUI

// The settings rows (switch, value, icon + text layout). Split out of `PlaybackSettingsView.swift`
// unchanged so Swiftly Music reuses the very same rows as the Player.

// MARK: - Zeilen

/// Row with a switch.
struct ChoiceRow: View {
    /// **Locked means dimmed.** `ValueRow` takes `dimmedDown` from outside; here the
    /// lock was hard-coded to `false`, and "Always Direct Play" looked operable even
    /// though `.disabled` was attached. The state comes from the environment so the
    /// call site's `.disabled` is enough and no second value has to sit beside it
    /// that can drift apart.
    @Environment(\.isEnabled) private var operable
    let symbol: String
    /// Deliberately `Text` and not `String` or `LocalizedStringKey`: the rows carry
    /// either a fixed label (`Text("Sprache")`, translated) or a value from the
    /// server such as the server name, which must stay unchanged
    /// (`Text(verbatim:)`). `Text` can do both; two builders per row type would be
    /// the more roundabout way to the same thing.
    let title: Text
    var under: Text?
    @Binding var an: Bool

    var body: some View {
        RowsLayout(symbol: symbol, title: title, under: under,
                     dimmedDown: !operable) {
            ToggleSwitch(an: $an)
        }
        // Not only the capsule: tapping the title toggles too. The capsule stays a
        // button of its own and catches its tap itself.
        .contentShape(Rectangle())
        .onTapGesture {
            Theme.jerk(.lightweight)
            an.toggle()
        }
        // **The whole row is the switch.** VoiceOver used to read the title, the
        // subtitle and then a switch named "On": three stops, and the last lacked what
        // it switches.
        .accessibilityRepresentation { Toggle(isOn: $an) { title } }
        .accessibilityHint(under ?? Text(verbatim: ""))
    }
}

/// Row with a value, optionally tappable.
struct ValueRow: View {
    let symbol: String
    let title: Text
    var under: Text?
    /// The chosen value comes partly from the server (language name), partly from a
    /// list of our own. It therefore stays a string and is translated where it
    /// originates.
    var value: String?
    var dimmedDown = false
    var action: (() -> Void)?
    /// The arrow for a row that is the label of a `NavigationLink` (no action of its own).
    var chevron = false
    /// The action runs on this page, so no arrow promises another one.
    var inPlace = false

    var body: some View {
        let shell = RowsLayout(symbol: symbol, title: title, under: under,
                                 dimmedDown: dimmedDown) {
            HStack(spacing: CGFloat(SwiftlyDesignTokens.Touch.spaceSm)) {
                if let value {
                    Text(value)
                        // The value grows with it like the title beside it, otherwise half the row would
                        // follow the system font and the other half not.
                        .growing(15)
                        .foregroundStyle(dimmedDown ? Theme.fontVeryQuiet : Theme.font)
                        .lineLimit(1)
                }
                if (action != nil && !inPlace) || chevron {
                    Image(icon: "chevron.right", size: Theme.chevronSize)
                        .font(.app(size: Theme.chevronSize, weight: .semibold))
                        // See RootView: 28 percent is 2.50:1.
                        .foregroundStyle(Theme.font)
                        .accessibilityHidden(true)
                }
                if inPlace, action != nil {
                    Image(icon: "arrow.clockwise", size: Theme.chevronSize)
                        .font(.app(size: Theme.chevronSize, weight: .semibold))
                        .foregroundStyle(Theme.font)
                        .accessibilityHidden(true)
                }
            }
        }
        if let action {
            Button(action: action) { shell }.buttonStyle(Theme.PressRow())
        } else {
            // Title and value as one statement ("Server, 10.9.11").
            shell.accessibilityElement(children: .combine)
        }
    }
}

/// Icon, text, something on the right.
struct RowsLayout<Right: View>: View {
    @Environment(\.wide) private var wide
    let symbol: String
    let title: Text
    var under: Text?
    var dimmedDown: Bool
    @ViewBuilder var right: () -> Right

    @Environment(\.dynamicTypeSize) private var typeSize

    /// Side by side normally; at the accessibility sizes the value goes under the text, so a long name keeps the width
    /// instead of breaking inside a word beside "Aktiv".
    private var layout: AnyLayout {
        typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: CGFloat(SwiftlyDesignTokens.Touch.spaceSm)))
            : AnyLayout(HStackLayout(spacing: 14))   // token-lint: allow icon to title gap of a settings row
    }

    var body: some View {
        layout {
            Image(icon: symbol, size: Theme.rowSymbolSize)
                .font(.app(size: Theme.rowSymbolSize))
                .foregroundStyle(dimmedDown ? Theme.fontVeryQuiet : Theme.font)
                .frame(width: Theme.rowIconWidth)
                // Decorative: without it VoiceOver read symbol names such as
                // "externaldrive.connected.to.line.below".
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {   // token-lint: allow title to explanation, 2 pt optical
                // **List row: 15 semibold.** 16 regular was as loud as the explanation below it;
                // the name leads, the value follows.
                title.growing(Theme.rowTitleSize, .medium)
                    // **Dimmed, not translucent**.
                    //
                    // `Theme.font.opacity(0.4)` was on the whole row. Two problems in one value:
                    // computed, that is 3.57:1 on `reason`, below 4.5, and "white 40 %"
                    // is forbidden. And the inner `foregroundStyle` of the subtitle wins over the
                    // outer one, so the subtitle was **not** dimmed and stood at 5.58:1, brighter
                    // than its own title. The ranking flipped exactly in the locked state.
                    .foregroundStyle(dimmedDown ? Theme.fontVeryQuiet : Theme.font)
                if let under {
                    under
                        .growing(12)
                        // When locked, title and subtitle carry the same tone: the distance between them
                        // is kept instead of reversing.
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .multilineTextAlignment(.leading)
                }
            }
            Spacer(minLength: 0)
            right()
        }
        // The symbol on the left and everything `right()` returns follow the row's
        // state; the text column sets its own tone.
        .foregroundStyle(dimmedDown ? Theme.fontVeryQuiet : Theme.font)
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.vertical, Theme.rowPadV)
        .frame(minHeight: Theme.rowHeight)
        // **The row is as tall as its content, never taller.** `ToggleSwitch` takes `maxHeight:
        // .infinity` so that its hit area fills the row; in a column that is shorter than its
        // neighbour (Settings > General on the iPad) the stack re-proposes the taller height at
        // placement and the whole card stretched with it.
        .fixedSize(horizontal: false, vertical: true)
        .contentShape(Rectangle())
    }
}

