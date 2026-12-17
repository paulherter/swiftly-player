import SwiftUI

/// A row of the sidebar's library (element-18 `g-lib`): a small poster at the leading edge, the title (one line) and one
/// quiet line under it. The sidebar's part under the tab rows (the bookmarks); model-free, the poster comes in as a view.
public struct SwiftlyLibraryRow<Poster: View>: View {
    private let title: String
    private let line: Text
    private let poster: Poster
    private let action: () -> Void
    private let marked: Bool
    private let look: SwiftlyTabLook

    /// `marked`: this bookmark's page is the one open, so the row stands marked like a chosen tab row.
    public init(title: String, line: Text, marked: Bool = false, look: SwiftlyTabLook = .tokens,
                action: @escaping () -> Void, @ViewBuilder poster: () -> Poster) {
        self.marked = marked
        self.look = look
        self.title = title
        self.line = line
        self.action = action
        self.poster = poster()
    }

    /// Design: row 64 high, poster 36 x 54 (iPad), row padding space-2, gap space-3; the poster's corner is the row's corner minus
    /// its inset.
    static var rowHeight: CGFloat { 64 }
    public static var posterSize: CGSize { CGSize(width: 36, height: 54) }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.md) {
                poster
                    .frame(width: Self.posterSize.width, height: Self.posterSize.height)
                    .clipShape(RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: title).partText(SwiftlyTokens.TypeScale.labelRowTitle).lineLimit(1)
                        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    line.partText(SwiftlyTokens.TypeScale.captionDefault).lineLimit(1)
                        .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.sm)
            .frame(height: Self.rowHeight)
            .background(marked ? look.sidebarSelected : Color.clear,
                        in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
            .contentShape(Rectangle())
        }
        .accessibilityAddTraits(marked ? .isSelected : [])
        .buttonStyle(SwiftlyTabRowStyle(fill: Color.white.opacity(SwiftlyTabTheme.hoverFill), focusShown: false, hover: true))
        .help(title)
        .accessibilityLabel(Text(verbatim: title))
        .accessibilityValue(line)
    }
}
