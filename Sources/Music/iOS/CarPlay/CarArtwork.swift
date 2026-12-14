import SwiftUI
import UIKit

/// **Covers for the car's lists.** The app's own picture memory fetches, decodes (at most `px` pixels on the long
/// side, as the core asked) and keeps them on disk, so a cover also shows without network; this turns the result into
/// the `UIImage` CarPlay wants, at the car screen's scale.
@MainActor
final class CarArtwork {
    private let memory = NSCache<NSString, UIImage>()
    /// The scale of the car's screen (`CPInterfaceController.carTraitCollection`), so points are what the car draws.
    var scale: CGFloat = 2

    func cached(_ address: String) -> UIImage? { memory.object(forKey: address as NSString) }

    func load(_ address: String, px: Int) async -> UIImage? {
        if let hit = cached(address) { return hit }
        guard let url = URL(string: address),
              let image = await ImageCache.shared.load(url, border: max(px, 1)), !Task.isCancelled
        else { return nil }
        let renderer = ImageRenderer(content: image)
        renderer.scale = 1
        guard let picture = renderer.cgImage else { return nil }
        let result = UIImage(cgImage: picture, scale: scale, orientation: .up)
        memory.setObject(result, forKey: address as NSString)
        return result
    }

    /// One of the app's own icons (`IconMap`: Lucide), drawn in the accent colour for rows and as a template for tabs.
    static func icon(_ symbol: String, template: Bool) -> UIImage? {
        guard let name = AppIcon.asset(for: symbol),
              let base = UIImage(named: name)?.applyingSymbolConfiguration(.init(pointSize: 26, weight: .regular))
        else { return nil }
        return template ? base.withRenderingMode(.alwaysTemplate) : base.withTintColor(UIColor(Theme.accent), renderingMode: .alwaysOriginal)
    }
}
