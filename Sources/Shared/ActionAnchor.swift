import SwiftUI

/// Where the More button is. The panel hangs on it.
///
/// Via an anchor preference and not fixed coordinates: on movie and series pages
/// the button sits in button rows ending at different distances to the right, and
/// the row shifts with the label length ("Resume from 1:42:10" vs. "Play").
struct ActionAnchor: PreferenceKey {
    static let defaultValue: Anchor<CGRect>? = nil
    static func reduce(value: inout Anchor<CGRect>?,
                       nextValue: () -> Anchor<CGRect>?) {
        value = nextValue() ?? value
    }
}

extension View {
    /// Remembers this button as the attachment point for the action panel.
    func asActionAnchor() -> some View {
        anchorPreference(key: ActionAnchor.self, value: .bounds) { $0 }
    }
}
