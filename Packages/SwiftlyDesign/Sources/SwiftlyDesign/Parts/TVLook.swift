import SwiftUI

// **The Apple TV's look of Player and Music** (measured on 1920 x 1080). One list for both apps, so the bar,
// the corners and the light glass are the same thing in each. Android TV takes these numbers over once the Apple TV is accepted;
// until then they stay here and not in `tokens-final.json`, which Android reads too.

public enum SwiftlyTVLook {
    // MARK: Corners (the radius as SwiftUI takes it, always `.continuous`)
    public static let poster: CGFloat = 30
    /// A 16:9 tile, a cover in a row or a grid.
    public static let tile: CGFloat = 36
    /// A card of "Weiterhören" or a genre, a panel, a menu.
    public static let card: CGFloat = 40
    /// The cover inside a "Weiterhören" card and inside a genre card.
    public static let cardCover: CGFloat = 26
    public static let genreCover: CGFloat = 28
    /// The one large cover of a page.
    public static let sleeve: CGFloat = 48
    /// "Abspielen": 80 high in the Player, 88 high in Music.
    public static let play: CGFloat = 26
    public static let playWide: CGFloat = 29
    /// A row of songs or settings, and the cover inside a song row.
    public static let row: CGFloat = 29
    public static let rowCover: CGFloat = 17
    /// The box around rows, 10 inside.
    public static let group: CGFloat = 39
    public static let menuRow: CGFloat = 28
    public static let keyboard: CGFloat = 52
    public static let key: CGFloat = 21
    /// A programme in the Live TV guide.
    public static let guideCell: CGFloat = 28
    /// A smaller grey button (56 to 66 high): the roundness of "Abspielen" at its height.
    public static let button: CGFloat = 22
    /// The small box around stars and age rating (48 high): the same roundness again at its height.
    public static let badge: CGFloat = 18

    // MARK: Bar
    public static let barHeight: CGFloat = 72
    public static let barInset: CGFloat = 5
    public static let tabHeight: CGFloat = barHeight - 2 * barInset
    public static let tabLeading: CGFloat = 24
    public static let tabTrailing: CGFloat = 28
    public static let tabGap: CGFloat = 13
    public static let tabGlyph: CGFloat = 32
    public static let tabLabel = TypeToken(size: 28, weight: .semibold, tracking: 0, lineHeight: 34)
    public static let tabRest: Double = 0.72
    /// The open tab, the chosen filter.
    public static let tabOpen: Double = 0.16
    public static let chipChosen: Double = 0.24
    public static let nowCover: CGFloat = 46
    public static let nowCoverRadius: CGFloat = 9

    // MARK: Light glass
    /// The glass on a coloured ground: white at this strength over a blur of 8, no added colour.
    public static let coverGlass: Double = 0.12
    static let coverGlassBlur: CGFloat = 8
    /// A resting card on the page's ground.
    public static let cardRest: Double = 0.09

    // MARK: "Wer schaut?", "Wer hört?"
    public static let person: CGFloat = 222
    /// The column a person's picture and name stand in, and the gap to the next.
    public static let personField: CGFloat = 246
    public static let personGap: CGFloat = 36
    public static let personFocus: CGFloat = 1.06
    /// Everybody the focus is not on.
    public static let personRest: Double = 0.72
}

extension View {
    /// **The lighter glass on a cover's ground** (`on-cover` of the draft): "Abspielen" at rest, the group in the music player. The
    /// normal glass looks grey and solid on a warm colour; this one only lifts the colour behind it. Flat like all our glass: no
    /// shadow, no bulge, the hairline alone.
    public func swiftlyCoverGlass<S: InsettableShape>(in shape: S) -> some View { modifier(SwiftlyCoverGlass(shape: shape)) }

    /// **The one glass bar** of the Apple TV top bar around its tabs.
    public func swiftlyTVBar() -> some View {
        padding(SwiftlyTVLook.barInset)
            .frame(height: SwiftlyTVLook.barHeight)
            .background { Color.clear.swiftlyGlass(.knopf, in: Capsule()) }
    }
}

private struct SwiftlyCoverGlass<S: InsettableShape>: ViewModifier {
    let shape: S
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    func body(content: Content) -> some View {
        content.background {
            ZStack {
                #if os(iOS) || os(tvOS)
                if !reduceTransparency, !ProcessInfo.processInfo.isLowPowerModeEnabled {
                    SwiftlyGlassBlur(shape: shape, radius: SwiftlyTVLook.coverGlassBlur, progress: 1)
                        .allowsHitTesting(false)
                }
                #endif
                shape.fill(SwiftlyTokens.Colors.baseWhite.color.opacity(SwiftlyTVLook.coverGlass))
                shape.strokeBorder(LinearGradient(gradient: SwiftlyGlass.rim, startPoint: SwiftlyGlass.rimStart, endPoint: SwiftlyGlass.rimEnd),
                                   lineWidth: SwiftlyGlassRim.width)
            }
            .accessibilityHidden(true)
        }
    }
}
