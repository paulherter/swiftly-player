import SwiftUI

/// The genre tile of the idle Search page: a low wide tile, the genre's picture blurred flat under a dark veil (it only
/// gives the colour, so no poster text competes with the name), the name bottom left. Model-free: the picture comes in as
/// a view, the name as a string. Put it in a column of a two-column grid; a `NavigationLink` or button around it is the caller's.
/// With `cover` (Music, "ich weiß immer noch nicht, was die sein sollen") a sharp cover of the genre stands at
/// the trailing edge, so the tile reads as "your music of this genre" and not as a coloured button.
public struct SwiftlyGenreTile<Content: View>: View {
    private let name: String
    private let picture: Content
    private let prepared: Bool
    private var cover: AnyView?
    /// The cover fills the whole tile (`init(name:card:)`).
    private var card = false
    @Environment(\.swiftlyTypeface) private var typeface

    /// The tile's height, from the design (72).
    public static var height: CGFloat { 72 }

    /// How much the picture is enlarged before it is blurred, so the blur's soft edge lies outside the tile.
    public static var pictureScale: CGFloat { 1.4 }   // token-lint: allow design value of the genre picture

    public init(name: String, @ViewBuilder picture: () -> Content) {
        self.name = name
        self.picture = picture()
        self.prepared = false
    }

    /// For a picture that is already blurred and saturated (made once, off the main thread, by the caller with
    /// `pictureScale` in mind): it is only enlarged and laid down, no live blur pass per tile while scrolling.
    public init(name: String, prepared preparedPicture: Content) {
        self.name = name
        self.picture = preparedPicture
        self.prepared = true
    }

    /// A prepared picture behind, and the genre's own cover sharp at the trailing edge.
    public init<Cover: View>(name: String, prepared preparedPicture: Content, cover: Cover) {
        self.init(name: name, prepared: preparedPicture)
        self.cover = AnyView(cover)
    }

    /// The card's width to height, as the browse categories of Apple Music.
    public static var cardAspect: CGFloat { 1.5 }   // token-lint: allow design value of the genre card

    /// The cover's side: the tile's height less the inset above and below.
    public static var coverSide: CGFloat { height - 2 * SwiftlyTokens.Spacing.sm }

    public var body: some View {
        // Fixed-height part: its type stops at the cap while flowing text around it follows the system size.
        fixedHeightBody.swiftlyFixedHeightType()
    }

    @ViewBuilder private var fixedHeightBody: some View {
        if card { cardBody } else { lowBody }
    }

    /// **The card** (Music: a small cover at the edge read as confusing): the genre's cover
    /// fills the tile, the name bottom left on a dark fade, like Apple Music's browse categories.
    private var cardBody: some View {
        let token = SwiftlyTokens.TypeScale.labelRowTitle
        return Color.clear
            .aspectRatio(Self.cardAspect, contentMode: .fit)
            .background {
                ZStack {
                    SwiftlyTokens.Colors.surfaceControl.color
                    cover
                    LinearGradient(colors: [SwiftlyTokens.Colors.baseBlack.color.opacity(0), SwiftlyTokens.Colors.baseBlack.color.opacity(SwiftlyTokens.State.genreCardFadeEnd)],
                                   startPoint: .center, endPoint: .bottom)
                }
            }
            .overlay(alignment: .bottomLeading) {
                Text(verbatim: name)
                    .font(typeface.font(token)).tracking(typeface.tracking(token))
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .lineLimit(2)
                    .minimumScaleFactor(0.8)
                    .multilineTextAlignment(.leading)
                    .padding(SwiftlyTokens.Spacing.md)
            }
            .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
            .contentShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(name)
            .accessibilityAddTraits(.isButton)
    }

    private var lowBody: some View {
        let token = SwiftlyTokens.TypeScale.labelRowTitle
        // The name alone sizes the tile; the picture sits behind it. A picture with its own size (a decoded cover is
        // taller than the tile) in the same stack pushed the name below the clipped edge.
        return Text(verbatim: name)
            .font(typeface.font(token)).tracking(typeface.tracking(token))
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .lineLimit(2)
            .minimumScaleFactor(0.8)
            .multilineTextAlignment(.leading)
            .padding(.leading, SwiftlyTokens.Spacing.md)
            .padding(.trailing, cover == nil ? SwiftlyTokens.Spacing.md : Self.coverSide + SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.md)
            .padding(.bottom, SwiftlyTokens.Size.genreTilePadV)
            .padding(.top, SwiftlyTokens.Size.genreTilePadV)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
            .frame(minHeight: Self.height, alignment: .bottomLeading)
            .background {
                ZStack {
                    SwiftlyTokens.Colors.surfaceControl.color
                    if prepared {
                        picture.scaleEffect(Self.pictureScale)
                    } else {
                        picture
                            .scaleEffect(Self.pictureScale)
                            .blur(radius: SwiftlyTokens.Blur.genreImage.radius)
                            .saturation(SwiftlyTokens.Blur.genreImage.saturate)
                    }
                    LinearGradient(colors: [SwiftlyTokens.Colors.baseBlack.color.opacity(SwiftlyTokens.State.genreVeilStart), SwiftlyTokens.Colors.baseBlack.color.opacity(SwiftlyTokens.State.genreVeilEnd)],
                                   startPoint: .leading, endPoint: .trailing)
                }
            }
            .overlay(alignment: .trailing) {
                if let cover {
                    // Concentric with the tile: its 16 corner less the 8 inset.
                    cover
                        .frame(width: Self.coverSide, height: Self.coverSide)
                        .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                        .padding(.trailing, SwiftlyTokens.Spacing.sm)
                }
            }
        .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
        .contentShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.tile, style: .continuous))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(name)
        .accessibilityAddTraits(.isButton)
    }
}

extension SwiftlyGenreTile where Content == EmptyView {
    /// A card: the cover fills the tile (sized by the caller to at least the tile's width, it is clipped to the tile).
    public init<Cover: View>(name: String, card cover: Cover) {
        self.init(name: name, prepared: EmptyView())
        self.cover = AnyView(cover)
        self.card = true
    }
}
