import SwiftUI
import SwiftlyDesign

// **The few things the shared supporter views take from the iOS style, in Mac form.**
// `SupportGrowSheet` and `SupportProfileParts` are the same files as on iPhone; the Mac
// has its own `Style.swift`, so what they call and it lacks is defined here (no haptics,
// no Dynamic Type, buttons in the Mac look).

extension View {
    /// The Mac has no Dynamic Type: a fixed size.
    func growing(_ size: CGFloat, _ weight: Font.Weight = .regular) -> some View {
        font(.app(size: size, weight: weight))
    }
}

/// The shared views read the window's width class (`\.wide`); a Mac window is always the wide layout.
private struct WideKey: EnvironmentKey { static let defaultValue = true }
extension EnvironmentValues {
    var wide: Bool {
        get { self[WideKey.self] }
        set { self[WideKey.self] = newValue }
    }
}

extension Theme {
    /// The shared views ask for a side margin per width class; the Mac has one.
    static func margin(wide: Bool) -> CGFloat { edgeSpacing }
    /// No Dynamic Type on the Mac: the page title keeps its size.
    static var titleLargeScaled: Font { titleLarge }

    enum JerkKind { case lightweight, medium }

    /// No haptics on the Mac.
    @MainActor
    static func jerk(_ art: JerkKind) {}
}

extension Theme {
    /// Press via opacity only, as on iPhone.
    // lint-components: allow Mac press/hover look; shared-name shim for Sources/Shared, DimPressStyle.mac differs
    struct PressText: ButtonStyle {
        var active = true
        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .background(Theme.font.opacity(!active && configuration.isPressed ? 0.06 : 0))
                .opacity(active && configuration.isPressed ? 0.6 : 1)
        }
    }
}

// MARK: - Sheet parts for the shared sheets
