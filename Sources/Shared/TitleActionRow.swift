import SwiftUI
import SwiftlyDesign
import JellyfinKit
import SwiftlyCore

/// The action row under the play button of a movie or series page: Merken, Gesehen, Laden, Mehr. One function for both
/// pages; the row itself is the package's `SwiftlyTitleActionRow`.
@MainActor
func titleActionRow(watchlistShown: Bool, watchlist: SwiftlyCore.WatchlistState, watched: Bool, downloadShown: Bool, downloadEntries: DownloadItem?,
                    toggleWatchlist: @escaping () -> Void, toggleWatched: @escaping () -> Void,
                    download: @escaping () -> Void, more: @escaping () -> Void, wide: Bool = false) -> some View {
    func glyph(_ name: String) -> AnyView {
        #if os(tvOS)
        AnyView(Image(icon: name, size: TVSpec.actionGlyph))
        #else
        AnyView(Image(icon: name, size: SwiftlyPartsTheme.iconGlyph))
        #endif
    }
    func tap(_ name: String, _ action: @escaping () -> Void) -> () -> Void {
        { let f = ActionRowFrame.last
          #if os(iOS)
          let state = SwiftlyTouchTrace.pageState
          #else
          let state = "-"
          #endif
          AppLog.writeOut(String(format: "[Tipp] Aktion %@ seite=%@ reihe=%.0f,%.0f,%.0f,%.0f", name, state, f.minX, f.minY, f.width, f.height))
          Theme.jerk(.lightweight); action() }
    }
    var fields: [SwiftlyTitleActionRow.Field] = []
    if watchlistShown {
        // Unknown is neutral: until the core's fresh answer the field is the plain outline with the resting word, and a
        // press does nothing; the tile's mark is only a guess and never shows.
        let remembered = watchlist == .on
        // Every field is an outline glyph at rest and the filled one (in the accent) only when it is on.
        fields.append(.init(glyph: glyph(remembered ? "bookmark.fill" : "bookmark"), title: "Merkliste", caption: remembered ? "Gemerkt (Aktionszeile)" : "Merken (Aktionszeile)",
                            selected: remembered,
                            value: remembered ? String(localized: "Gemerkt") : "", action: watchlist == .loading ? {} : tap("Merkliste", toggleWatchlist)))
    }
    fields.append(.init(glyph: glyph(watched ? "checkmark.circle.fill" : "checkmark.circle"), title: "Gesehen", caption: "Gesehen", selected: watched,
                        action: tap("Gesehen", toggleWatched)))
    #if !os(tvOS) // no offline downloads on the TV
    if downloadShown {
        fields.append(.init(glyph: AnyView(DownloadGlyph(entries: downloadEntries)), title: "Laden", caption: "Laden",
                            selected: downloadEntries != nil,
                            value: downloadValue(downloadEntries), action: tap("Laden", download)))
    }
    #endif
    fields.append(.init(glyph: glyph("ellipsis"), title: "Mehr", caption: "Mehr",
                        decorate: { AnyView($0.asActionAnchor()) }, action: tap("Mehr", more)))
    #if os(tvOS)
    // Apple TV: capsules in the play button's height with the glyph and a readable word (focus turns them white).
    let sized = HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
        ForEach(Array(fields.enumerated()), id: \.offset) { pair in
            let field = pair.element
            field.decorate(AnyView(
                Button(action: field.action) {
                    HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        field.glyph.accessibilityHidden(true)
                        Text(field.caption)
                    }
                }
                .buttonStyle(.tv(height: SwiftlyTokens.TV.Size.primaryHeight, active: field.selected))
                .accessibilityLabel(Text(field.title))
                .accessibilityAddTraits(field.selected ? [.isButton, .isSelected] : .isButton)))
        }
    }
    #else
    // Glyph buttons on a fixed height: capped like the play button above them, so the row never wraps.
    // Wide pages (iPad) have the room for all of them in one line, also at accessibility sizes.
    let row = SwiftlyTitleActionRow(fields, across: wide ? fields.count : 2) { on, open in .iconColumn(on: on, open: open) }.swiftlyFixedHeightType()
    let sized = row
    #endif
    return sized
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { ActionRowFrame.last = $0 }
}

/// The action row's place on screen, logged with each press (which row a ghost tap really hit).
@MainActor
private enum ActionRowFrame { static var last: CGRect = .zero }

#if !os(tvOS)
/// What VoiceOver says after "Laden": "geladen" when done, the percent while it loads, nothing otherwise.
private func downloadValue(_ item: DownloadItem?) -> String {
    guard let item else { return "" }
    if item.state == .done { return String(localized: "geladen") }
    guard let share = item.share else { return "" }
    return String(localized: "\(Int((share * 100).rounded())) Prozent geladen")
}

/// The glyph of the "Laden" field: the arrow, or the ring while it loads. Same box as its neighbours. The tray has no
/// filled drawing in the icon set, so a finished download is the outline in the accent.
struct DownloadGlyph: View {
    let entries: DownloadItem?

    var body: some View {
        if let p = entries, p.state != .done {
            DownloadRing(entries: p, mass: SwiftlyPartsTheme.iconGlyph) {}.allowsHitTesting(false)
        } else {
            Image(icon: "tray.and.arrow.down", size: SwiftlyPartsTheme.iconGlyph)
                .foregroundStyle(entries == nil ? Theme.font : Theme.accent)
        }
    }
}

#endif

/// The label of the play button on a title page: the core's wording; on the TV the triangle in front (the TV style draws none).
struct PlayCapsuleLabel: View {
    let text: String
    var body: some View {
        #if os(tvOS)
        HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
            Image(icon: "play.fill", size: TVSpec.actionGlyph).accessibilityHidden(true)
            Text(verbatim: text)
        }
        #else
        Text(verbatim: text)
        #endif
    }
}
