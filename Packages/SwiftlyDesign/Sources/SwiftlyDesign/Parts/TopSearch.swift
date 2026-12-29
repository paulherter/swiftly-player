import SwiftUI

/// **The search row at the top of a page** (iPad and Mac): the way back at its start, the search field across the row, an
/// optional page action and the profile picture at its end. One part, three modes:
/// - `.pad`: above an iPad root page; the field hands the first letter on to the search page.
/// - `.mac`: above a Mac page, level with the traffic lights; the same look.
/// - `.search`: on the search page itself, where the field is the live one that holds the term.
/// The app gives the field (`SwiftlySearchField(.floating …)` or the search page's own) and the buttons, because
/// what a tap does and how a press looks on that platform is the app's; the row and its measures are this part's.
///
/// With a `lead` every control is 48 and 8 apart (`SwiftlyTopRow`), and the caller keeps its `edge` to every side of the
/// window. Without one nothing is reserved at the start and the row keeps the measures it had (picture 42, 12 apart).
public enum SwiftlyTopSearchMode: Sendable { case pad, mac, search }

public struct SwiftlyTopSearch<Field: View, Picture: View>: View {
    let mode: SwiftlyTopSearchMode
    let field: Field
    let picture: Picture
    /// The picture at the row's start instead of its end (the Duo's inner display: the sidebar stands on the right).
    var pictureFirst = false
    /// The way back (`SwiftlyBackButton(surface: .glass)`); the row draws it at 48.
    var lead: AnyView?
    /// What the page adds between the field and the picture (share); it brings its own size, see `swiftlyTopDisc()`.
    var action: AnyView?

    /// The field's height (the floating search field's own); the picture at the row's end is as tall.
    public static var fieldHeight: CGFloat { SwiftlyTokens.Size.searchField }
    /// **`avatarTopBar`**: the profile picture in a row without a way back. The capsule's visible body is a little smaller than
    /// its 48 pt frame (dark glass on a dark page), so the picture at 48 looked larger.
    public static var avatarTopBar: CGFloat { 42 }

    public init(_ mode: SwiftlyTopSearchMode, pictureFirst: Bool = false, @ViewBuilder field: () -> Field, @ViewBuilder picture: () -> Picture) {
        self.mode = mode
        self.pictureFirst = pictureFirst
        self.field = field()
        self.picture = picture()
    }

    /// The row with the way back at its start.
    public init<Lead: View, Action: View>(_ mode: SwiftlyTopSearchMode, @ViewBuilder field: () -> Field, @ViewBuilder picture: () -> Picture,
                                          @ViewBuilder lead: () -> Lead, @ViewBuilder action: () -> Action = { EmptyView() }) {
        self.mode = mode
        self.field = field()
        self.picture = picture()
        self.lead = AnyView(lead())
        self.action = Action.self == EmptyView.self ? nil : AnyView(action())
    }

    public var body: some View {
        HStack(spacing: lead == nil ? SwiftlyTokens.Spacing.md : SwiftlyTopRow.gap) {
            if let lead { lead.swiftlyTopDisc() }
            // The whole row up to the picture (a search row that stops in the middle looks random).
            if pictureFirst { picture.accessibilityIdentifier("top-profile") }
            field
                .accessibilityIdentifier(mode == .search ? "search-field" : "top-search")
                .frame(maxWidth: .infinity, alignment: .leading)
            if let action { action }
            if !pictureFirst { picture.accessibilityIdentifier("top-profile") }
        }
        // Without a way back: the back button's row height, so field and picture are centred on the arrow's line of a title page.
        .frame(height: lead == nil ? SwiftlyTokens.Size.controlHeight : SwiftlyTopRow.height)
    }
}

/// The measures of the row with a way back; layout points (on the Mac before the app's own scale).
public enum SwiftlyTopRow {
    /// Way back, field, action and picture.
    public static let height: CGFloat = SwiftlyTokens.Size.searchField
    /// The profile picture as the Mac draws it, in the middle of its `height` place: a filled picture weighs more than the glass
    /// beside it. The place, and with it the click area, stays `height`.
    public static let pictureMac: CGFloat = 40
    /// Between two of them.
    public static let gap: CGFloat = SwiftlyTokens.Spacing.sm
    /// To the window's edges and to the sidebar.
    public static let edge: CGFloat = SwiftlyTokens.Spacing.lg
    /// How much larger a header glass button is drawn here: its visible disc (40) becomes as tall as the row.
    public static let discScale: CGFloat = height / SwiftlyTokens.Size.playerGlass
    /// The size a button's glyph has to be made at to stand at `points` in this row.
    public static func glyph(_ points: CGFloat) -> CGFloat { points / discScale }
}

/// The way back of a page that has nothing behind it: the same disc with a quiet glyph, no button. It keeps the place, so the field
/// starts at the same line on every page.
public struct SwiftlyTopBackRest: View {
    private let glyph: Image
    /// - glyph: made at `SwiftlyTopRow.glyph(…)`, as for the working button.
    public init(glyph: Image) { self.glyph = glyph }

    public var body: some View {
        glyph
            .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color.opacity(SwiftlyTokens.State.disabledOpacity))
            .offset(x: -SwiftlyPending.chevronOptical)
            .frame(width: SwiftlyTokens.Size.playerGlass, height: SwiftlyTokens.Size.playerGlass)
            .swiftlyGlass(.knopf, in: Circle())
            .accessibilityHidden(true)
    }
}

public extension View {
    /// A header glass button (`SwiftlyBackButton`, `SwiftlyShareButton`: a 40 pt disc) as a 48 pt disc of the top row.
    func swiftlyTopDisc() -> some View {
        scaleEffect(SwiftlyTopRow.discScale)
            .frame(width: SwiftlyTopRow.height, height: SwiftlyTopRow.height)
    }
}
