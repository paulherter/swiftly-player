#if os(iOS)
import SwiftUI
import UIKit

/// **The page behind the player stands still.** Apple's zoom shrinks the whole page behind to 91 % through its layer's
/// `sublayerTransform`: title, profile picture, glow and tab bar went along, and the safe area jumped with them. Only the page's
/// content may step back (`swiftlyRecedesForPlayer`), so the shrinking is taken back in the moment UIKit sets it. With the page
/// at its full size UIKit also measures the way back from where the mini player is really seen.
struct PlayerCoverEdges: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> Keeper { Keeper() }
    func updateUIViewController(_ keeper: Keeper, context: Context) {}

    final class Keeper: UIViewController {
        private weak var watched: CALayer?
        private var watch: NSKeyValueObservation?

        override func loadView() {
            view = UIView()
            view.isUserInteractionEnabled = false
            view.accessibilityElementsHidden = true
        }

        override func viewDidLayoutSubviews() {
            super.viewDidLayoutSubviews()
            if let layer = parent?.viewIfLoaded?.layer { follow(layer) }
        }

        func follow(_ layer: CALayer) {
            guard watched !== layer else { return }
            watched = layer
            watch = layer.observe(\.sublayerTransform) { [weak self] _, _ in
                MainActor.assumeIsolated { self?.hold() }
            }
        }

        private func hold() {
            guard let layer = watched, !CATransform3DIsIdentity(layer.sublayerTransform) else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.sublayerTransform = CATransform3DIdentity
            layer.removeAnimation(forKey: "sublayerTransform")
            CATransaction.commit()
            // UIKit's own animation is added after the value is set, still in this pass and before it is drawn.
            RunLoop.main.perform(inModes: [.common]) { [weak self] in
                MainActor.assumeIsolated { self?.watched?.removeAnimation(forKey: "sublayerTransform") }
            }
        }
    }
}
#endif
