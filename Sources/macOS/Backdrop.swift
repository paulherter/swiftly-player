import SwiftlyDesign
import SwiftUI

/// The background image of a detail page: **on the right, not across the full
/// width**, and faded out with a mask rather than a paint-over.
///
/// Taken from the tvOS version (`Backdrop` and `swiftlyBackdropFade` for
/// `Sources/tvOS/TVComponents.swift`), scaled to window dimensions: there 1180 x 700
/// in a 1920-wide frame, here the same proportion.
///
/// **Why a mask and not a paint-over:** a paint-over ends in opaque `Theme.reason`
/// and so assumes the background is exactly that. As soon as the background tints
/// itself (see `ImageColor`), the painted area shows as a patch. A mask ends in
/// transparency, and whatever lies behind shows through.
struct Backdrop: View {
    let url: URL?
    var height: CGFloat
    /// The BlurHash and the tile pictures of a detail page's head: frame 1 shows the first tile picture the picture
    /// memory holds, else the blurred hash, in the head's final size; the sharp picture replaces it in place.
    var blur: String? = nil
    var stand: [URL] = []

    /// **What is showing, not what is being requested.** After the entry animation
    /// (`InTravel`) the full title arrives, sometimes with a different image URL.
    /// `NetworkImage` clears its image on a new URL and reloads, causing a brief black at
    /// the end of the move. Here the old image stays until the new one is decoded in
    /// memory, then cross-fades. The same URL does nothing.
    @State private var shown: URL?

    var body: some View {
        GeometryReader { space in
            let width = max(space.size.width * 0.62, 520)
            ZStack {
                Picture(url: shown ?? url, width: width, height: height, corner: 0, blur: blur, stand: stand)
                    .urgent()
                    .id(shown ?? url)
                    .transition(.opacity)
            }
            .frame(width: width, height: height)
            .clipped()
            .swiftlyBackdropFade(.side)
            .frame(maxWidth: .infinity, alignment: .trailing)
        }
        .frame(height: height)
        .allowsHitTesting(false)
        .task(id: url) {
            guard let url else { return }
            guard let alt = shown else { shown = url; return }
            guard url != alt else { return }
            // Load first, then swap; never empty in between.
            _ = await ImageCache.shared.load(url)
            guard !Task.isCancelled else { return }
            InTravel.land { withAnimation(Theme.reveal) { shown = url } }
        }
    }

}
