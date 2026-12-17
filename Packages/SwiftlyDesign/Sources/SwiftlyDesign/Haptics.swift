import SwiftUI
#if canImport(UIKit) && !os(tvOS)
import UIKit
#endif

/// The one place the app's haptics come from (iPhone and iPad only; nothing on Mac or TV).
///
/// Apple keeps haptics under "Reduce Motion": the setting removes movement, not touch feedback. So nothing here asks for it.
/// Few on purpose: a selection tick for pickers, toggles, menu rows and pull-to-refresh; a light or medium tap for a press
/// that does something. Tab switches have none, as in Apple TV and Apple Music; the system's context menu brings its own.
public enum SwiftlyHaptics {
    public enum Weight: Sendable { case light, medium }

    /// The tick of a changed selection (picker, segment, menu row, switch, refresh).
    @MainActor public static func select() {
        #if canImport(UIKit) && !os(tvOS)
        UISelectionFeedbackGenerator().selectionChanged()
        #endif
    }

    /// The tap of a press that does something.
    @MainActor public static func tap(_ weight: Weight) {
        #if canImport(UIKit) && !os(tvOS)
        UIImpactFeedbackGenerator(style: weight == .light ? .light : .medium).impactOccurred()
        #endif
    }
}

extension View {
    /// Pull to refresh with Apple's tick at the moment the refresh starts.
    public func swiftlyRefreshable(_ action: @escaping @MainActor @Sendable () async -> Void) -> some View {
        refreshable {
            await MainActor.run { SwiftlyHaptics.select() }
            await action()
        }
    }
}
