import JellyfinKit
import SwiftlyDesign
import SwiftUI
import SwiftlyCore

extension SwiftlyTile where Content == ItemImage {
    /// A title the own server does not have yet. **Full colour cover; the mark at the top right says where it stands.**
    /// `width` nil: as wide as the column.
    private init(poster: URL?, title: String, subtitle: String, symbol: String?, word: String?, tint: Color,
                 progress: Double?, announcement: String, width: CGFloat?) {
        self.init(mode: .poster, url: poster, symbolText: "film", titleOnSurface: true, title: title, subtitle: subtitle, progress: progress,
                  width: width, fills: width == nil, fixedLines: false, faded: true, fadesIn: true,
                  corner: symbol.map { AnyView(SeerrBadgeCapsule(symbol: $0, word: word, tint: tint)) },
                  accessibilityLabel: announcement.hasPrefix(title) ? announcement : "\(title), \(announcement)")
    }

    /// From the search hit of the old surfaces (desktop-style routes).
    init(hit: JellyfinKit.SeerrHit, width: CGFloat? = nil) {
        let art = hit.isSeries ? String(localized: "Serie") : String(localized: "Film")
        self.init(poster: hit.poster(), title: hit.title, subtitle: hit.year.map { "\($0) · \(art)" } ?? art,
                  symbol: hit.state == .present ? nil : hit.state.symbol, word: hit.state.shortWord, tint: hit.state.color,
                  progress: nil, announcement: hit.state.announcement, width: width)
    }

    /// From the core's tile: its badge says everything (symbol, short word, progress), the colour follows its kind.
    init(card: SwiftlyCore.SeerrTileCard, width: CGFloat? = nil) {
        let art = card.art == "tv" ? String(localized: "Serie") : String(localized: "Film")
        self.init(poster: card.poster.flatMap { URL(string: $0) }, title: card.title,
                  subtitle: card.year.map { "\($0) · \(art)" } ?? art,
                  symbol: card.badge?.symbol, word: card.badge?.word, tint: card.badge?.kind.tint ?? Theme.fontQuiet,
                  // The core's line already starts with the title ("Nordstern, Wird geholt · 62 %").
                  progress: card.badge?.progress.map(Double.init), announcement: card.announcement, width: width)
    }
}
