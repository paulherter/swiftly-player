import SwiftUI

/// A poster-led row: a small poster, the title (two lines at most) and whatever the page lays under it (meta lines,
/// a state, a progress bar, verbs). Model-free: the poster and the lines come in as views. The row is not a button;
/// the page decides what a click does.
public struct SwiftlyPosterRow<Poster: View, Lines: View>: View {
    public enum Size: Sendable { case compact, regular }

    private let title: String
    private let size: Size
    private let poster: Poster
    private let lines: Lines

    public init(title: String, size: Size = .regular, @ViewBuilder poster: () -> Poster, @ViewBuilder lines: () -> Lines) {
        self.title = title
        self.size = size
        self.poster = poster()
        self.lines = lines()
    }

    private var posterSize: CGSize {
        size == .compact ? SwiftlyPartsTheme.posterRowCompact : SwiftlyPartsTheme.posterRowRegular
    }

    public var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.rowPadV) {
            poster
                .frame(width: posterSize.width, height: posterSize.height)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: title).partText(SwiftlyTokens.TypeScale.labelRowTitle).lineLimit(2)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                lines
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, size == .compact ? SwiftlyTokens.Spacing.sm : SwiftlyTokens.Spacing.railTitle)
        .contentShape(Rectangle())
    }
}

extension SwiftlyPartsTheme {
    /// Where a regular poster row's lines start: a verb or note under the row lines up with them.
    public static var posterLineIndent: CGFloat { posterRowRegular.width + SwiftlyTokens.Spacing.rowPadV }
}
