import SwiftUI
#if os(iOS)
import UIKit

// VoiceOver focus return for everything that opens over a page (the press menu, the hosted pick list and action list, the
// sheet card). The element VoiceOver sits on when the layer opens is remembered; when the layer is gone the focus is
// handed back to it, so it does not jump to the top of the page. One place, so no page needs its own copy.

/// The VoiceOver element that opened a layer. Empty (and silent) when VoiceOver is off.
@MainActor final class SwiftlyFocusMemory {
    private var element: Any?

    /// Call just before the layer takes the screen.
    func remember() {
        guard UIAccessibility.isVoiceOverRunning else { element = nil; return }
        element = UIAccessibility.focusedElement(using: .notificationVoiceOver)
    }

    /// Call once the layer is gone; the layout notice carries the remembered element as the new focus.
    func restore() {
        guard let target = element, UIAccessibility.isVoiceOverRunning else { element = nil; return }
        element = nil
        DispatchQueue.main.async {
            UIAccessibility.post(notification: .layoutChanged, argument: target)
        }
    }
}
#endif
