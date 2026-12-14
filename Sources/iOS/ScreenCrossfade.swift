#if os(iOS)
import SwiftUI
import UIKit

/// **A change that is no navigation shows as a fade in place** (Prüfer #19: after "Hallo, <Name>" the pushed page was
/// removed in one frame, a hard cut, and the new shell stood at full strength before its content). Apple's way for a swap
/// of content is a cross-dissolve of the window: a still of what is on screen lies over everything (tab bar, sidebar, sheets)
/// while the change is made underneath, then it fades away.
@MainActor
enum ScreenCrossfade {
    /// Puts a still of the key window on top at once and lets it dissolve after `hold` seconds, over `duration`.
    static func cover(hold: TimeInterval = 0.6, duration: TimeInterval = 0.35) {
        guard !UIAccessibility.isReduceMotionEnabled,
              let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first,
              let still = window.snapshotView(afterScreenUpdates: false) else { return }
        still.isUserInteractionEnabled = false
        window.addSubview(still)
        UIView.animate(withDuration: duration, delay: hold, options: [.curveEaseOut, .allowUserInteraction],
                       animations: { still.alpha = 0 }, completion: { _ in still.removeFromSuperview() })
    }
}
#endif
