import SwiftUI

/// **The soft lift shadow of covers, cards and menu boxes, drawn from one pre-rendered 9-slice image** instead of
/// `.shadow(color: .black.opacity(0.4), radius: 16, y: 12)`. A SwiftUI shadow of a view is an offscreen blur pass that the
/// render server redoes every frame the layer scrolls or scales (genre cards in a rail, page covers, the menu box while it
/// opens). The image is blurred once, per corner radius, and then only stretched: same pixels, no per-frame blur.
///
/// Use it for a view whose shape is a rounded rectangle of `corner` (the cover, the box) and whose frame is at least
/// `SoftShadowSpec.minimumSide` wide and high. Other platforms than UIKit keep the plain shadow.
enum SoftShadowSpec {
    static let opacity: Double = 0.4
    /// SwiftUI/CALayer shadow radius (the blur radius; the Gaussian sigma is half of it).
    static let radius: CGFloat = 16
    static let lift: CGFloat = 12
    /// Room around the shape for the blur (3 sigma = 24) so the image edge is fully transparent.
    static let pad: CGFloat = 32
    /// The smallest frame the stretched image looks right on: two fixed corner regions of the 9-slice.
    static func inner(corner: CGFloat) -> CGFloat { max(corner * 1.3, radius * 1.5) + 2 }
    static func minimumSide(corner: CGFloat) -> CGFloat { 2 * inner(corner: corner) }
}

#if canImport(UIKit)
import UIKit

@MainActor
enum SoftShadowCache {
    private static var images: [CGFloat: UIImage] = [:]

    /// The blurred rounded rectangle (black at the shadow opacity, not yet lifted), cached per corner radius.
    static func image(corner: CGFloat) -> UIImage {
        if let cached = images[corner] { return cached }
        let inner = SoftShadowSpec.inner(corner: corner)
        let side = 2 * inner + 2
        let canvas = side + 2 * SoftShadowSpec.pad
        let content = RoundedRectangle(cornerRadius: corner, style: .continuous)
            .fill(Color.black.opacity(SoftShadowSpec.opacity))
            .frame(width: side, height: side)
            .blur(radius: SoftShadowSpec.radius / 2)
            .frame(width: canvas, height: canvas)
        let renderer = ImageRenderer(content: content)
        renderer.scale = UITraitCollection.current.displayScale > 0 ? UITraitCollection.current.displayScale : 3
        renderer.isOpaque = false
        let image = renderer.uiImage ?? UIImage()
        images[corner] = image
        return image
    }
}

private struct SoftShadowBackground: View {
    let corner: CGFloat

    var body: some View {
        let inset = SoftShadowSpec.pad + SoftShadowSpec.inner(corner: corner)
        Image(uiImage: SoftShadowCache.image(corner: corner))
            .resizable(capInsets: EdgeInsets(top: inset, leading: inset, bottom: inset, trailing: inset), resizingMode: .stretch)
            .padding(-SoftShadowSpec.pad)
            .offset(y: SoftShadowSpec.lift)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}
#endif

extension View {
    /// The lift shadow of a rounded-rectangle view (black 40 %, blur 16, y 12), without a per-frame blur pass.
    func softShadow(corner: CGFloat) -> some View {
        #if canImport(UIKit)
        background { SoftShadowBackground(corner: corner) }
        #else
        shadow(color: .black.opacity(SoftShadowSpec.opacity), radius: SoftShadowSpec.radius, y: SoftShadowSpec.lift)
        #endif
    }
}
