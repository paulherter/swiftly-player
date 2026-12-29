import JellyfinKit
import SwiftUI
import SwiftlyDesign

/// **"Gesehen von"** on movie and series pages: a row of round avatars with a progress ring.
/// Each avatar has its name below it; the focused one's "2 × · gestern" stands in one line under the row (the iPad's tap). Completely absent without the
/// plugin, with the switch off, or when nobody has watched the title.
struct WatchersStrip: View {
    let model: AppModel
    let item: Item
    /// The core's own list (detail pages); `nil` fetches it here (other pages).
    var fromCore: [Watcher]? = nil
    @State private var fetched: [Watcher] = []
    /// The focused avatar: its words stand in one extra line under the row, as the iPad shows them on a tap.
    @FocusState private var at: String?
    private var list: [Watcher] { fromCore ?? fetched }

    var body: some View {
        Group {
            if !list.isEmpty {
                railsSection {
                    RailTitle(text: "Gesehen von")
                } content: {
                    VStack(alignment: .leading, spacing: SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.sm)) {
                        strip {
                            ForEach(list) { watcher in
                                // Focus rests here to read the extra line (the iPad's tap). A button, so the circle takes
                                // the system lift and highlight like every tile; pressing does nothing more.
                                Button {} label: {
                                    WatcherTile(watcher: watcher, image: model.watcherImageURL(watcher))
                                }
                                .buttonStyle(TileStyle())
                                .buttonBorderShape(.circle)
                                .focused($at, equals: watcher.id)
                                    .accessibilityLabel(Text(verbatim: watcher.spoken))
                            }
                        }
                        // **The iPad's extra line**: "demo, 2 × · 55 % · vor 11 Monaten" for the focused avatar, one line,
                        // its height always reserved so the page does not move.
                        Text(verbatim: list.first(where: { $0.id == at })?.line ?? " ")
                            .font(Theme.small)
                            .foregroundStyle(Theme.fontQuiet)
                            .lineLimit(1)
                            .padding(.leading, Theme.edgePage)
                            .animation(nil, value: at)
                    }
                }
                .transition(.opacity)
            }
        }
        .task(id: "\(item.id)\(model.watchersShown)") {
            guard fromCore == nil else { return }
            let found = await model.watchers(of: item)
            withAnimation(Theme.reveal) { fetched = found }
        }
    }
}

private struct WatcherTile: View {  // lint-components: allow tv composer with own look, package tv mode pending (name shared with other platforms)
    let watcher: Watcher
    let image: URL?
    @Environment(\.isFocused) private var focus

    /// The cast circle's size: one part, one size on the page.
    private let size: CGFloat = SwiftlyTileTheme.tvPersonWidth
    private let line: CGFloat = SwiftlyPartsTheme.tvStepped(3)
    /// Room for the name under the circle; the circle stands on the page's left edge.
    private var cell: CGFloat { size }

    var body: some View {
        let inner = size - 2 * (line + 4)
        VStack(alignment: .center, spacing: 0) {
            ZStack {
                ZStack {
                    // See-through like the buttons, not an opaque grey disc (element-28 Änderungen 2).
                    Color.white.opacity(SwiftlyPartsTheme.tvButtonRest)
                    Text(verbatim: watcher.initial)
                        .font(.app(size: inner * 0.42, weight: .semibold))
                        .foregroundStyle(Theme.font)
                    if let image {
                        NetworkImage(url: image, displayEdge: inner)
                    }
                }
                .frame(width: inner, height: inner)
                .clipShape(Circle())
                // The tiles' focus look (lift, tilt with the thumb, soft light, rim), in the circle's shape.
                .modifier(SwiftlyTVFocusLook(shape: Circle(), focused: focus))
                // The progress ring is drawn above the lifted picture, so it stays visible while focused.
                Circle().stroke(SwiftlyTokens.Colors.ringProgress.color, lineWidth: line)
                Circle()
                    .trim(from: 0, to: watcher.ring)
                    .stroke(Theme.accent, style: StrokeStyle(lineWidth: line, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
            .frame(width: size, height: size)

            // Reserved height, so the row does not change size with focus.
            VStack(alignment: .center, spacing: 0) {
                Text(verbatim: watcher.name)
                    .font(Theme.tile)
                    // One weight in both states: colour alone shows focus, nothing tweens.
                    .foregroundStyle(focus ? Theme.font : Theme.fontQuiet)
                    .lineLimit(1)
            }
            .padding(.top, SwiftlyPartsTheme.tvSpaced(SwiftlyTokens.Spacing.sm))
            // Names always stand under the circle: "Z" alone says nothing from the sofa.
            .multilineTextAlignment(.center)
            .frame(width: cell, alignment: .top)
        }
        .frame(width: cell, alignment: .top)
        .animation(Theme.focusAnimation, value: focus)
    }
}
