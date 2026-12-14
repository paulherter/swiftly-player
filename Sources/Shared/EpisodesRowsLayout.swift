import SwiftlyDesign
import SwiftUI

// The TV draws its episode rows itself (focusable buttons, `SeerrEpisodeRow`); the file is in its target only so the
// shared files that name this layout behind `#if` stay in step (lint-project-targets).
#if !os(tvOS)

/// The row in which an episode and its placeholder sit: one layout so both have
/// the same dimensions.
struct EpisodesRowsLayout<Preview: View>: View {
    @Environment(\.wide) private var wide
    let title: Text
    let secondaryLine: Text
    var titleColor: Color = Theme.font
    /// The text is invisible but holds the row height; a loading field of its width
    /// lies on top.
    var placeholder = false
    /// The episode's description under the detail line, two lines at most; none for a row without one.
    var overview: String? = nil
    @ViewBuilder let preview: Preview

    var body: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.md) {
            preview

            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                title
                    // Title of a row with an image: 15 semibold. It used to be 14 medium, a size
                    // that appears in no step of the scale, which made the row quieter than any
                    // ordinary list row although it carries the same content.
                    // **Scaling, not fixed**: a row with an image is a list row, and lists
                    // follow the system font. Fixed on this page are the poster, the badges and the
                    // tabular file details.
                    .growing(SwiftlyTokens.TypeScale.bodyDefault.size, .semibold)
                    .foregroundStyle(placeholder ? .clear : titleColor)
                    .overlay { if placeholder { SwiftlySkeleton(corner: 3).padding(.vertical, SwiftlyTokens.Spacing.xs) } }
                    .multilineTextAlignment(.leading)
                    .lineLimit(2)
                    .truncationMode(.tail)

                secondaryLine
                    // The detail under the title grows with it, otherwise half the row would follow
                    // the system font and the other half not.
                    .growing(SwiftlyPending.metaLine)
                    .foregroundStyle(placeholder ? .clear : Theme.fontVeryQuiet)
                    .overlay { if placeholder { SwiftlySkeleton(corner: 3).padding(.vertical, SwiftlyTokens.Spacing.xs) } }

                if let overview, !placeholder {
                    Text(verbatim: overview)
                        .growing(SwiftlyPending.metaLine)
                        .foregroundStyle(Theme.fontVeryQuiet)
                        .multilineTextAlignment(.leading)
                        .lineLimit(2)
                }
            }

            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.margin(wide: wide))
        .padding(.vertical, SwiftlyPartSpacing.Episodes.rowPadV)
    }
}
#endif
