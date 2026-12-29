import CoreGraphics
import Foundation
import ImageIO
import JellyfinKit
import SwiftUI
import SwiftlyDesign

// The background of the tvOS detail pages, tinted by their backdrop image. Which tones an
// image has and how they become the mesh is shared in `Sources/Shared/ImageTone.swift`;
// iPhone paints its background from the same computation. This file only covers how the TV
// lays it under the page.

/// Tints the background of a whole page by its backdrop image.
///
/// **On the page, not on the header.** It used to live in `DetailHeader`, so the tint ended
/// at the header's bottom edge, leaving plain `#0B0B0D` and a seam across the screen. The
/// background belongs under everything the page shows, rows included.
///
/// **The initial value comes from memory, not from nothing.** Every page creates its own
/// `ImageReason`, so the detail page gets a new one when it opens. With `[]` it drew the bare
/// background first and filled in on the next pass, which was visible as a flash. Setting
/// it later without animation came too late, since the empty pass had already happened. A
/// known tone must therefore be in place **in the first** pass.
struct ImageReason: ViewModifier {
    let url: URL?
    /// The title pages (film, series) lay the shared page background instead of the full-screen mesh: the picture's
    /// colour with a long run-out into the ground, the same part as on iPhone and iPad. `nil`: the full-screen mesh.
    var title: SwiftlyBackdropMode? = nil
    @State private var tones: [Double]
    /// The colour appears only together with the backdrop image, never before it.
    @State private var imageThere: Bool

    @MainActor init(url: URL?, title: SwiftlyBackdropMode? = nil) {
        self.url = url
        self.title = title
        _tones = State(initialValue: url.flatMap { ImageTone.shared.remembered(for: $0) } ?? [])
        _imageThere = State(initialValue: url.map { BackdropImage.shared.image($0) != nil } ?? false)
    }

    func body(content: Content) -> some View {
        content
            .background {
                ZStack {
                    if let title {
                        // **The start page takes the detail page's colour surface**. The thin top glow of the iPhone's start page read grey on
                        // the TV, and opening a title changed the background; now the cover's colours fill the page on
                        // both, and opening one changes nothing behind the text.
                        SwiftlyPageBackdrop(title == .home ? .movie : title, device: .tv, since: Theme.heroHeightDetail) {
                            // A little more colour on the TV, made in the mesh points (`fuller`): a
                            // second full-screen layer with a blend mode cost frames while the rows scrolled.
                            MoodReason.network(tones, since: Theme.heroHeightDetail, fuller: true)
                        }
                        .frame(maxHeight: .infinity, alignment: .top)
                        .ignoresSafeArea()
                        .opacity(imageThere && !tones.isEmpty ? 1 : 0)
                    } else {
                        ImageTone.network(tones).ignoresSafeArea()
                            .opacity(imageThere ? 1 : 0)
                    }

                    // The last bit against banding; see `ImageTone.noise`.
                    if !tones.isEmpty, title == nil || title == .movie || title == .series || title == .home {
                        ImageTone.noise
                            .resizable(resizingMode: .tile)
                            .opacity(0.008)
                            .ignoresSafeArea()
                    }
                }
                .allowsHitTesting(false)
            }
            .animation(Theme.motion(SwiftlyMotion.backdrop), value: imageThere)
            .task(id: url) {
                guard let url, !imageThere else { return }
                while !Task.isCancelled, BackdropImage.shared.image(url) == nil {
                    try? await Task.sleep(for: .milliseconds(50))
                }
                if !Task.isCancelled { imageThere = true }
            }
            .task(id: url) {
                guard let url else {
                    withAnimation(Theme.motion(SwiftlyMotion.backdrop)) { tones = [] }
                    return
                }

                // Already known? Then it has been in place since the first pass (see
                // `init`) and nothing is left to do. Without this early return, the same
                // assignment would trigger an animation although the value does not change.
                if let alreadyPresent = ImageTone.shared.remembered(for: url) {
                    if alreadyPresent != tones {
                        var without = Transaction()
                        without.disablesAnimations = true
                        withTransaction(without) { tones = alreadyPresent }
                    }
                    return
                }

                // Only genuinely new tones are cross-faded, e.g. a title opened directly
                // via search. The first ones arrive as fast as the picture they belong to; from one
                // picture's colour to the next it is the slow wash.
                let new = await ImageTone.shared.tones(for: url)
                withAnimation(Theme.motion(tones.isEmpty ? SwiftlyMotion.backdrop : SwiftlyMotion.animation(.glow))) { tones = new }
            }
    }
}

extension View {
    func imageReason(url: URL?, title: SwiftlyBackdropMode? = nil) -> some View {
        modifier(ImageReason(url: url, title: title))
    }
}
