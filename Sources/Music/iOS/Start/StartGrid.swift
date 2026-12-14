import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

private typealias Tok = SwiftlyDesignTokens.Touch

/// **The grid at the top of Start**: up to eight things the listener heard last, two columns by up to four rows, newest
/// first (the core decides what and in which order). No items, no grid: nothing is drawn, not even the gap.
///
/// Feel (ui-gefuehl): a tile presses with the Player's `PressButton` scale from the finger-down, the covers run
/// flush into the tile's rounded corner, nothing animates when the list changes under a refresh.
struct StartGrid: View {
    let items: [StartGridItem]

    private static let gap = CGFloat(Tok.musicStartGridGap)
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.dynamicTypeSize) private var typeSize
    private var wide: Bool { Theme.isWide(sizeClass) }

    var body: some View {
        if !items.isEmpty {
            // An odd count leaves the last cell empty on the right; the column widths stay equal.
            // Regular width (iPad): four columns, so the eight tiles stand in two rows.
            // Columns come from the width the grid stands in (see `WidthColumns`).
            WidthColumns(wide: wide, margin: Theme.margin(wide: wide), gap: Self.gap, minTile: SwiftlyTokens.Size.gridTileStartMin,
                         compact: typeSize.isAccessibilitySize ? 1 : 2, regular: 4) { count in
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Self.gap), count: count),
                          alignment: .leading, spacing: Self.gap) {
                    ForEach(items, id: \.id) { StartGridTile(item: $0) }
                }
                .padding(.horizontal, Theme.margin(wide: wide))
                .padding(.bottom, StartMetric.gapBetweenRails)
            }
            .accessibilityElement(children: .contain)
        }
    }
}

/// One compact tile: the square cover at the left edge, the title in up to two lines.
private struct StartGridTile: View {
    let item: StartGridItem
    @Environment(\.musicPush) private var push

    private static let height = CGFloat(Tok.musicStartGridTile)
    /// `Theme.tile`, but it grows with the text size; the tile grows with it (min height, equal heights per row).
    private static let titleFont = Font.appScaled(size: SwiftlyTokens.TypeScale.labelTile.size, weight: .medium, relativeTo: .caption)

    var body: some View {
        Button { if !SwiftlyPressGate.swallowsTap { open() } } label: {
            HStack(spacing: 0) {
                cover
                    .frame(width: Self.height, height: Self.height)
                WordSafeTitle(text: item.title, font: Self.titleFont, lines: 2)
                    .foregroundStyle(Theme.font)
                    .padding(.horizontal, 10)   // token-lint: allow cover to title, as the compact row
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxWidth: .infinity, minHeight: Self.height, maxHeight: .infinity, alignment: .leading)   // equal heights in a row
            .background(Theme.area)
            .clipShape(RoundedRectangle(cornerRadius: Theme.cornerSmall, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .albumMenu(item.target.albumId, shape: .small)
        .accessibilityLabel(Text(verbatim: item.title))
    }

    @ViewBuilder
    private var cover: some View {
        if item.kind == .favourites {
            // Lieblingssongs has no picture: the heart on a quiet square.
            Theme.raised
                .overlay { Image(icon: "heart.fill", size: 22).foregroundStyle(Theme.accent) }   // token-lint: allow glyph inside the tile
        } else {
            CoverImage(urls: item.image, tintKey: item.tintKey, side: Self.height)
                .musicZoomSource(item.target.route, row: "start-grid", images: item.image, tintKey: item.tintKey)
        }
    }

    private func open() {
        if case .collection(let collection) = item.target, collection.kind == .album {
            AlbumOpen.open(id: collection.id, trackCount: item.trackCount, push: push)
        } else if let route = item.target.route {
            push(route)
        }
    }
}

/// **A title that wraps only between words.** SwiftUI breaks a word that is wider than the line in the middle of it
/// ("Deflonesoundsy / stem"). When the longest word does not fit the width, the title takes one line and ends with an
/// ellipsis, like the other tiles do; otherwise it may use `lines` lines.
struct WordSafeTitle: View {
    let text: String
    let font: Font
    let lines: Int
    @State private var width: CGFloat = 0
    @State private var longest: CGFloat = 0

    /// Words that cannot break inside themselves. CJK runs wrap between characters, so they never force one line.
    /// Only the two longest by character count are measured (the widest word is among them): not one hidden Text per word.
    private var words: [String] {
        let unbreakable = text.components(separatedBy: .whitespacesAndNewlines).filter { word in
            !word.isEmpty && !word.unicodeScalars.contains { Self.wrapsAnywhere($0) }
        }
        return Array(unbreakable.sorted { $0.count > $1.count }.prefix(2))
    }

    private static func wrapsAnywhere(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.value {
        case 0x3040...0x30FF, 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xAC00...0xD7AF, 0xF900...0xFAFF, 0xFF00...0xFFEF: true
        default: false
        }
    }

    var body: some View {
        Text(verbatim: text)
            .font(font)
            .lineLimit(width > 0 && longest > width ? 1 : lines)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            .onGeometryChange(for: CGFloat.self, of: { $0.size.width }, action: { width = $0 })
            .background(alignment: .leading) {
                // Every word on its own line, never shown: the widest one is what the title has to fit.
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(words.enumerated()), id: \.offset) { _, word in
                        Text(verbatim: word).font(font).lineLimit(1).fixedSize()
                    }
                }
                .hidden()
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }, action: { longest = $0 })
                .accessibilityHidden(true)
            }
    }
}
