import SwiftlyDesign
import SwiftUI

// MARK: - Color from the image (experiment, branch experiment-glas)

/// **Loads the tones of an image and shows `content` as soon as they are there.**
///
/// The tones come from `ImageTone`, the same computation as on TV, once per image,
/// in the background, cached. If already cached (returning to a page), they are
/// there in the first pass: no fade-in, no flash. Newly computed ones cross-fade.
/// An image without color (empty tones) shows nothing: then `reason` stays.
struct MoodLoader<ContentBody: View>: View {
    let url: URL?
    let blurHash: String?
    let content: ([Double]) -> ContentBody
    @Environment(\.arrivalFades) private var arrivalFades
    @State private var tones: [Double]

    /// - `blurHash`: the picture's BlurHash when the page has it at once. Its hues stand in the first frame while the
    ///   picture's own are not known yet; the real ones then replace them with the soft reveal.
    init(url: URL?, blurHash: String? = nil, @ViewBuilder content: @escaping ([Double]) -> ContentBody) {
        self.url = url
        self.blurHash = blurHash
        self.content = content
        _tones = State(initialValue: url.flatMap { ImageTone.shared.remembered(for: $0) } ?? ImageTone.tones(blurHash: blurHash))
    }

    /// Soft, without overshoot: a color arriving is not a button.
    private static var reveal: Animation {
        Theme.motionReduced ? Theme.fadeReduced : SwiftlyMotion.crossfade
    }

    var body: some View {
        // **The box is the same size before and after the colour arrives.** An empty `ZStack` has no size of its
        // own: the colour's arrival changed it from nothing to the full height inside the fade's animation, so the
        // mood grew in from the middle line instead of fading in place. The clear layer holds the size; only the
        // opacity changes.
        ZStack {
            Color.clear
            if !tones.isEmpty {
                content(tones).transition(.opacity)
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .task(id: url) {
            guard let url else { tones = []; return }
            // The page's hero arrived after this view was made: its BlurHash still gives the colour at once.
            if tones.isEmpty, ImageTone.shared.remembered(for: url) == nil {
                let quick = ImageTone.tones(blurHash: blurHash)
                if !quick.isEmpty { tones = quick }
            }
            if let alreadyPresent = ImageTone.shared.remembered(for: url) {
                if alreadyPresent != tones { tones = alreadyPresent }
                return
            }
            var new = await ImageTone.shared.tones(for: url)
            guard !Task.isCancelled else { return }
            // The picture did not load: its BlurHash keeps the colour.
            if new.isEmpty, ImageTone.shared.remembered(for: url) == nil { new = ImageTone.tones(blurHash: blurHash) }
            let arrived = new
            // A screen-high gradient that fades in costs the page sliding in some frames (Mac: `InTravel`);
            // it comes when the page has settled.
            InTravel.land { withAnimation(arrivalFades ? Self.reveal : nil) { tones = arrived } }
        }
    }
}

/// **The background under a detail page in the color of its header image**, the
/// same mesh as on TV (`ImageTone.network`): strongest at the top right where the
/// backdrop sits, darker toward the bottom left.
///
/// It lies as the background of the scroll content, not fixed behind the page, so
/// the color always sits at the same place relative to the header image, and the
/// header image's run-out (``Heldauslauf``) shows exactly the same part of the
/// mesh. Below the header image's edge the color fades into `reason` via `runOut`,
/// in OKLab, on a smoothing curve, with TV's noise, so neither a kink nor a band
/// draws an edge.
struct MoodReason: View {
    let url: URL?
    /// The header picture's BlurHash: the colour is there in the page's first frame (see `MoodLoader`).
    var blurHash: String? = nil
    /// Height of the header image.
    let since: CGFloat
    /// The color is distributed over this height as on TV; that is how it stood when
    /// it was approved.
    static let colorHeight: CGFloat = 900
    /// **Long**, so no boundary appears while scrolling: the color returns to
    /// `reason` over 1300 pt in OKLab
    /// (``Bildton/netz(_:hoehe:farbhoehe:ab:auslauf:)``), lightness and chroma
    /// together, and ends exactly on it.
    static let runOut: CGFloat = SwiftlyTokens.Backdrop.titleRunOut

    var body: some View {
        MoodLoader(url: url, blurHash: blurHash) { tones in
            Self.network(tones, since: since)
        }
        .frame(height: since + Self.runOut)
    }

    /// The mesh over the whole height, with noise against banding.
    static func network(_ tones: [Double], since: CGFloat, fuller: Bool = false) -> some View {
        let total = since + runOut
        return ZStack {
            ImageTone.network(tones, height: Double(total), colorHeight: Double(since + colorHeight),
                         since: Double(since), runOut: Double(runOut), classic: true, fuller: fuller)
            ImageTone.noise
                .resizable(resizingMode: .tile)
                .opacity(0.008)
        }
        .frame(height: total)
    }
}
