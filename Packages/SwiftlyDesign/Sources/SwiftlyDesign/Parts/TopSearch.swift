import SwiftUI

/// **The search row at the top of a root page** (iPad element-18, the Mac the same): the search field across the whole
/// row, the profile picture at its end, on the back button's line height. One part, three modes:
/// - `.pad`: above an iPad root page; the field hands the first letter on to the search page.
/// - `.mac`: above a Mac root page, in the window's top row beside the traffic lights and ‹ › arrows; the same look.
/// - `.search`: on the search page itself, where the field is the live one that holds the term.
/// The app gives the field (`SwiftlySearchField(.floating …)` or the search page's own) and the picture button, because
/// what a tap does and how a press looks on that platform is the app's; the row and its measures are this part's.
public enum SwiftlyTopSearchMode: Sendable { case pad, mac, search }

public struct SwiftlyTopSearch<Field: View, Picture: View>: View {
    let mode: SwiftlyTopSearchMode
    let field: Field
    let picture: Picture
    /// The picture at the row's start instead of its end (the Duo's inner display: the sidebar stands on the right).
    var pictureFirst = false

    /// The field's height (the floating search field's own); the picture at the row's end is as tall.
    public static var fieldHeight: CGFloat { SwiftlyTokens.Size.searchField }
    /// **`avatarTopBar`**: the profile picture in the top row. The capsule's visible body is a little smaller than its 48 pt
    /// frame (dark glass on a dark page), so the picture at 48 looked larger („das Profilbild soll einfach
    /// nur kleiner, so dass es so groß ist wie das Suchfeld“). One value for the Duo (open) and the iPad.
    public static var avatarTopBar: CGFloat { 42 }

    public init(_ mode: SwiftlyTopSearchMode, pictureFirst: Bool = false, @ViewBuilder field: () -> Field, @ViewBuilder picture: () -> Picture) {
        self.mode = mode
        self.pictureFirst = pictureFirst
        self.field = field()
        self.picture = picture()
    }

    public var body: some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            // The whole row up to the picture („vielleicht machen wir die Suche oben doch ganz lang … sieht
            // ein bisschen random aus, wenn die Suchzeile da so in der Mitte aufhört“).
            if pictureFirst { picture.accessibilityIdentifier("top-profile") }
            field
                .accessibilityIdentifier(mode == .search ? "search-field" : "top-search")
                .frame(maxWidth: .infinity, alignment: .leading)
            if !pictureFirst { picture.accessibilityIdentifier("top-profile") }
        }
        // The back button's row height: field and picture are centred on the same line as the arrow on a title page.
        .frame(height: SwiftlyTokens.Size.controlHeight)
    }
}
