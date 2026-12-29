import SwiftUI

// The pieces of the player sheet that hold a strip of tiles (Folgen, Kapitel) and the header that goes with it
// (the player menu design: `.mh`, `.seg.fit-c`, `.drop`, `.ep`). Nothing here knows what a tile
// means: the host gives the picture, the words and the progress.

/// One tab of the sheet's header (the id comes back on a tap, the label is already in the right language).
public struct SwiftlyPlayerSheetTab: Identifiable, Hashable {
    public let id: String
    public let label: String
    public init(id: String, label: String) { self.id = id; self.label = label }
}

/// The header row of a sheet that draws its own (Folgen): its pieces on the left, the right end free for the menu's X, which
/// stays on the player's X (`SwiftlyPlayerFullMenu`).
public struct SwiftlyPlayerSheetBar<Leading: View>: View {
    private let leading: Leading
    public init(@ViewBuilder leading: () -> Leading) { self.leading = leading() }

    public var body: some View {
        HStack(spacing: SwiftlyPending.playerControlGap) {
            leading
            Spacer(minLength: 0)
            Color.clear.frame(width: SwiftlyTokens.Size.playerGlass)
        }
        .frame(height: SwiftlyTokens.Size.playerGlass)
        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
    }
}

/// Two or more tabs as one segment strip as wide as its words (v2 `.seg.fit-c`): quiet track, the chosen one lit and gliding.
public struct SwiftlyPlayerSheetTabs: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Namespace private var glide
    private let tabs: [SwiftlyPlayerSheetTab]
    private let selected: String
    private let pick: (String) -> Void
    public init(tabs: [SwiftlyPlayerSheetTab], selected: String, pick: @escaping (String) -> Void) {
        self.tabs = tabs; self.selected = selected; self.pick = pick
    }

    public var body: some View {
        HStack(spacing: 2) {
            ForEach(tabs) { tab in
                let on = tab.id == selected
                Button { if !on { pick(tab.id) } } label: {
                    Text(verbatim: tab.label).partFont(SwiftlyPending.playerSheetSegmentText)
                        .foregroundStyle(on ? SwiftlyTokens.Colors.textPrimary.color : SwiftlyPending.playerSheetSegmentInk.color)
                        .lineLimit(1)
                        .padding(.horizontal, SwiftlyTokens.Spacing.md)
                        .frame(height: SwiftlyPending.playerSegmentHeight - 4)
                        .background {
                            if on {
                                Capsule().fill(SwiftlyPending.playerSheetFillSelected.color)
                                    .matchedGeometryEffect(id: "lit", in: glide)
                            }
                        }
                        .contentShape(Capsule())
                }
                .buttonStyle(.swiftlyPress(.standard))
                .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .padding(SwiftlyTokens.Size.insetFine)
        .frame(height: SwiftlyPending.playerSegmentHeight)
        .background(SwiftlyPending.playerSheetFillQuiet.color, in: Capsule())
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion), value: selected)
    }
}

/// A word with a chevron down in a quiet capsule, 32 high (v2 `.drop`, "Staffel 1 ⌄"). It opens a list of its own.
public struct SwiftlyPlayerSheetDrop: View {
    @Environment(\.swiftlyMenuLook) private var look
    private let label: String
    private let action: () -> Void
    public init(label: String, action: @escaping () -> Void) { self.label = label; self.action = action }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                Text(verbatim: label).partFont(SwiftlyPending.playerSheetSegmentText).lineLimit(1)
                look.icon("chevron.down", 16).font(.system(size: SwiftlyTokens.Size.sheetChevronFont, weight: .bold)).accessibilityHidden(true)
            }
            .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
            .padding(.leading, SwiftlyTokens.Spacing.md).padding(.trailing, SwiftlyTokens.Size.playerStripTrail)
            .frame(height: SwiftlyPending.playerSegmentHeight)
            .background(SwiftlyPending.playerSheetFillQuiet.color, in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(.swiftlyPress(.standard))
    }
}

/// One tile of the strip (v2 `.ep`): a 16:9 still with rounded corners, an optional progress line at its foot, the running one with a
/// white ring and a "Läuft" mark, then the name and a quiet second line.
public struct SwiftlyPlayerSheetTile<Still: View>: View {
    private let title: String
    private let meta: String?
    private let progress: Double?
    private let now: Bool
    private let nowLabel: Text
    private let action: () -> Void
    private let still: Still
    public init(title: String, meta: String?, progress: Double?, now: Bool, nowLabel: Text, action: @escaping () -> Void,
                @ViewBuilder still: () -> Still) {
        self.title = title; self.meta = meta; self.progress = progress; self.now = now; self.nowLabel = nowLabel
        self.action = action; self.still = still()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyPending.playerTileRadius, style: .continuous)
        Button(action: action) {
            VStack(alignment: .leading, spacing: 0) {
                still
                    .frame(width: SwiftlyPending.playerTileWidth, height: SwiftlyPending.playerTileHeight)
                    .background(SwiftlyPending.playerTileGround.color)
                    .clipShape(shape)
                    .overlay(alignment: .bottom) {
                        if let progress, progress > 0 {
                            ProgressLine(share: progress).padding(.horizontal, SwiftlyTokens.Spacing.sm).padding(.bottom, SwiftlyTokens.Spacing.sm)
                        }
                    }
                    .overlay(alignment: .topLeading) {
                        if now {
                            nowLabel.partFont(SwiftlyPending.playerTileNow)
                                .foregroundStyle(SwiftlyPending.playerTileNowInk.color)
                                .padding(.horizontal, SwiftlyTokens.Spacing.sm).frame(height: SwiftlyTokens.Size.sheetNowPillHeight)
                                .background(SwiftlyPending.playerTileWhite.color, in: Capsule())
                                .padding(SwiftlyTokens.Spacing.sm)
                        }
                    }
                    .overlay { if now { shape.strokeBorder(SwiftlyPending.playerTileWhite.color, lineWidth: 2) } }
                Text(verbatim: title).partFont(SwiftlyPending.playerTileName)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .lineLimit(1).padding(.top, SwiftlyTokens.Spacing.sm)
                if let meta, !meta.isEmpty {
                    Text(verbatim: meta).partFont(SwiftlyPending.playerSheetHint)
                        .foregroundStyle(SwiftlyPending.playerSheetCaption.color).lineLimit(1)
                }
            }
            .frame(width: SwiftlyPending.playerTileWidth, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.swiftlyPress(.standard))
        .accessibilityAddTraits(now ? .isSelected : [])
    }

    private struct ProgressLine: View {
        let share: Double
        var body: some View {
            Capsule().fill(SwiftlyPending.playerTileTrack.color).frame(height: SwiftlyTokens.Size.sheetTileTrackHeight)
                .overlay(alignment: .leading) {
                    GeometryReader { proxy in Capsule().fill(SwiftlyPending.playerTileWhite.color).frame(width: proxy.size.width * min(max(share, 0), 1)) }
                }
        }
    }
}

/// The strip: tiles side by side, 12 apart, scrolling sideways; the running one is brought into view.
public struct SwiftlyPlayerSheetStrip<Content: View>: View {
    private let focus: AnyHashable?
    private let content: Content
    public init(focus: AnyHashable? = nil, @ViewBuilder content: () -> Content) { self.focus = focus; self.content = content() }

    public var body: some View {
        ScrollViewReader { reader in
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: SwiftlyPending.playerTileGap) { content }
                    .scrollTargetLayout()
            }
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            .onAppear { if let focus { reader.scrollTo(focus, anchor: .center) } }
        }
    }
}
