import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

// The shared Theme names the shared pages use, for tvOS. Values start as the shared ones; the TV sizes are tuned here
// (SwiftlyTokens.TV) page by page. The names that the TV already defines in TVStyle.swift are not repeated.
extension Theme {
    static let backInset: CGFloat = edgeSpacing - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2
    static let controlHeight: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.sizeControlHeight)   // token size.control-height
    static let cornerCard: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.radiusCard)   // token radius.card
    static let cornerField: CGFloat = SwiftlyTokens.Radius.field   // token radius.field
    static let duoBarWidth: CGFloat = SwiftlyTabTheme.railIconsWidth
    static let duoTop: CGFloat = 30
    static let edgeSpacing: CGFloat = TVSpec.edgePage   // the TV's page margin (80), not the iPhone's
    static let formWidth: CGFloat = 420
    static let gridRowGap: CGFloat = 32
    static let headerTop: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.spaceHeaderTop)   // token space.header-top
    static let heroHeightValue: CGFloat = 640
    static let placeSheetTop: CGFloat = SwiftlyTokens.Spacing.lg
    static let railHeadGap: CGFloat = 24
    static func railBlockHeight(landscape: Bool, wide: Bool) -> CGFloat {
        // Two caption lines at the TV's type (title 26 + year/episode 24) under the tile, so the next rail's title never meets them.
        railTitleLine + 12 + (landscape ? railsLandscapeHeight(wide: wide) : railsHeight(wide: wide)) + 8 + 84 + railHeadGap
    }
    static let readWidth: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.sizeReadWidth)   // token size.read-width
    static let rootHeaderInset: CGFloat = 2
    static let rowHeight: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.sizeRowHeight)
static var sectionMetric: CGFloat { motionReduced ? 1 : 0.995 }
static var sectionSwitch: Animation {
    motionReduced ? fadeReduced : SwiftlyMotion.section
}
    static var sidebarTop: CGFloat {
        #if targetEnvironment(macCatalyst)
        0
        #else
        headerTop
        #endif
    }
    static let sidebarWidth: CGFloat = SwiftlyTabTheme.railWidth
    static let valueRailsDistance: CGFloat = 44
    static let edgePageWide: CGFloat = TVSpec.edgePage
    static let heroHeightWide: CGFloat = 420
    static var sheetMotion: Animation {
        Motion.sheet
    }
    static let heroPosterWidth: CGFloat = 168
    static var heroPosterHeight: CGFloat { heroPosterWidth * 1.5 }
    static func margin(wide: Bool) -> CGFloat { wide ? edgePageWide : edgeSpacing }
    static let tileWidth: CGFloat = 208   // the TV's poster (`posterWidth`)
    static func railsWidth(wide: Bool) -> CGFloat { tileWidth }
    static let chevronSize: CGFloat = 22
    static var atPad: Bool { false }
    static let title = Theme.titleLarge   // the TV's page title (48)
    static let blockGap: CGFloat = 32
    static let actionGap: CGFloat = 28
    static func railsHeight(wide: Bool) -> CGFloat { railsWidth(wide: wide) * 1.5 }
    static func railsLandscapeHeight(wide: Bool) -> CGFloat {
        SwiftlyTileMetrics.picture(.landscape, railTileSize(wide: wide)).height
    }
    static func railsLandscapeWidth(wide: Bool) -> CGFloat {
        SwiftlyTileMetrics.picture(.landscape, railTileSize(wide: wide)).width
    }
    static var leap: Animation {
        motionReduced ? fadeReduced : SwiftlyMotion.leap
    }
    static let episodeWidthOngoing: CGFloat = 168
    static let episodeWidth: CGFloat = 148
    static let episodeHeight: CGFloat = 83
    /// The TV grid has the library's seven columns.
    static func columns(usableNow: CGFloat, wide: Bool) -> Int { gridColumns }
    static let rowTitleSize: CGFloat = 17
    static var toggle: Animation {
        motionReduced ? fadeReduced : SwiftlyMotion.toggle
    }
    static let railTitleLine: CGFloat = 28
    static func railTileSize(wide: Bool) -> SwiftlyTileSize { .tv }
    static func tileTarget(wide: Bool) -> CGFloat { wide ? 160 : 104 }
    static let rowSymbolSize: CGFloat = 20
    static let rowIconWidth: CGFloat = 26
    static let rowPadV: CGFloat = CGFloat(SwiftlyDesignTokens.Touch.spaceRowPadV)
    static let castSize: CGFloat = 150
    static let castWidth: CGFloat = 150
}

extension Notification.Name {
    static let swiftlyTitleCoverCloses = Notification.Name("swiftlyTitleCoverCloses")
}

extension Region {
    /// The TV's top bar: the places the shared `Region` shares with it, in the TV's order.
    static func tvBar(liveShown: Bool) -> [Region] {
        var bar: [Region] = [.start, .movies, .seriesList]
        if liveShown { bar.append(.liveTv) }
        bar.append(.search)
        return bar
    }

    /// The tab's glyph, the same drawing as the iPhone's bottom bar: the outline, and the filled twin on the open tab.
    func glyph(selected: Bool) -> Image {
        let base: String
        switch self {
        case .start:      base = "icon.tab-home"
        case .movies:     base = "icon.tab-movies"
        case .seriesList: base = "icon.tab-series"
        case .search:     base = "icon.tab-search"
        case .watchlist:  base = "icon.bookmark-simple"
        case .liveTv:     return Image(icon: "play.tv")
        default:          return Image(icon: "square.grid.2x2")
        }
        return Image(selected ? base + ".fill" : base)
    }
}

extension EnvironmentValues {
    /// Set by the iPad's column frame (`PageFrames`); the TV has no columns.
    @Entry var padColumnRoot = false
}

/// The Play button with versions: a press plays the default, a long press of the remote's select lists the versions
/// (`versionMenu`); the iPhone has its own menu button under the same name.
struct PlayMenu<Label: View>: View {
    let versions: [SwiftlyCore.VersionOption]
    let start: () -> Void
    let pick: (SwiftlyCore.VersionOption) -> Void
    @ViewBuilder let label: () -> Label

    var body: some View {
        Button(action: start, label: label)
            .versionMenu(versions, pick: pick)
    }
}

/// The shared series page's episode list, on the TV: the horizontal strip of focusable tiles.
struct TVEpisodesRail: View {
    let model: AppModel
    let rows: [EpisodeRow]
    let item: (EpisodeRow) -> Item
    let play: (String) -> Void
    @FocusState private var atEpisode: String?

    var body: some View {
        EpisodesStrip(model: model, episodes: rows.map(item), nextWith: rows.first(where: { !$0.watched })?.id,
                      atEpisode: $atEpisode,
                      missing: Set(rows.filter(\.missing).map(\.id)),
                      start: { play($0.id) })
        .onPlayPauseCommand { if let id = atEpisode { play(id) } }
        // After the player: focus returns to the episode that played, not to nothing (Apple: focus memory).
        .onChange(of: atEpisode) { _, id in if let id { TVFocusMemory.shared.last = "ep:" + id } }
        .onChange(of: TVFocusMemory.shared.returned) { _, _ in
            let last = TVFocusMemory.shared.last ?? ""
            guard last.hasPrefix("ep:") else { return }
            let id = String(last.dropFirst(3))
            guard rows.contains(where: { $0.id == id }) else { return }
            Task { @MainActor in
                for wait in [150, 450] {
                    try? await Task.sleep(for: .milliseconds(wait))
                    if atEpisode == id { break }
                    atEpisode = id
                }
            }
        }
    }
}

/// The shared pages set a local `play` request; on the TV the player is presented once at the root (`playRequest`), so the
/// request is forwarded there and the local one cleared.
private struct TVPlayForward: ViewModifier {
    @Binding var play: PlayRequest?
    @Environment(\.playRequest) private var root
    func body(content: Content) -> some View {
        content.onChange(of: play?.id) { _, id in
            guard id != nil, let request = play else { return }
            root.wrappedValue = request
            play = nil
        }
    }
}
extension View {
    func tvPlayForward(_ play: Binding<PlayRequest?>) -> some View { modifier(TVPlayForward(play: play)) }
}

