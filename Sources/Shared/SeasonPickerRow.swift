import SwiftlyDesign
import JellyfinKit
import SwiftUI
import SwiftlyCore

/// One row of the season chooser: a list-entry `SwiftlyRow` (check on the left),
/// and for a season the own server does not have yet the label turns very quiet and the tile's capsule
/// stands at the end (`+`, `wartet`, `62 %`, `28. Nov.`).
struct SeasonPickerEntry: View {
    let title: String
    var selected = false
    /// The core's badge for a season that is not on the server; `nil` for an own season.
    var badge: SwiftlyCore.SeerrBadge?
    /// A grey row that does nothing when tapped (already requested, or Seerr says it is there).
    var inert = false
    let perform: () -> Void

    var body: some View {
        SwiftlyRow(.listEntry, title: Text(verbatim: title), selected: selected, dimmed: badge != nil, action: perform) {
            if let badge {
                SeerrBadgeCapsule(symbol: badge.symbol, word: badge.word, tint: badge.kind.tint)
                    .accessibilityHidden(true)
            }
        }
        .accessibilityLabel(Text(verbatim: label))
        .accessibilityValue(Text(verbatim: value))
        .accessibilityHint(Text(hint))
        .disabled(inert)
    }

    /// A season that is not on the server and has neither a line nor a word still says so.
    private var value: String {
        guard let badge else { return "" }
        return badge.line.isEmpty && badge.word.isEmpty ? String(localized: "nicht auf dem Server") : ""
    }

    private var hint: LocalizedStringKey {
        if inert { return "Nicht wählbar" }
        return badge != nil ? "Anfragen" : ""
    }

    private var label: String {
        guard let badge else { return title }
        let word = badge.line.isEmpty ? badge.word : badge.line
        return word.isEmpty ? title : "\(title), \(word)"
    }
}

/// **"Staffel wählen", now also for a series with a single season** (when Seerr is connected). Own seasons
/// switch the page as before; the others stand greyed in the same list, and a tap on one opens the request
/// sheet with that season ticked. Without Seerr the rows are exactly the old `SwiftlySheet`'s.
struct SeasonPickerHost: View {
    @Binding var opened: Bool
    let library: [SeasonRow]
    let selectedID: String?
    /// The core's rows (all seasons Seerr knows); empty without Seerr or before it answered.
    let seerr: [SwiftlyCore.SeerrSeasonRowInfo]
    let selectLibrary: (SeasonRow) -> Void
    let request: (Int64) -> Void

    @State private var contentHeight: CGFloat = 0

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .swiftlySheet(opened: $opened) {
                SwiftlySheetTitle(text: Text("Staffel wählen"))
                ScrollView {
                    VStack(spacing: 0) {
                        if seerr.isEmpty {
                            ForEach(library) { season in
                                SeasonPickerEntry(title: season.name, selected: season.id == selectedID) {
                                    selectLibrary(season); opened = false
                                }
                            }
                        } else {
                            ForEach(seerr) { row in line(row) }
                        }
                    }
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
                }
                .frame(height: min(contentHeight, SwiftlyPartsTheme.sheetListMax))
                .scrollIndicators(.hidden)
                .swiftlySheetListFade()
                SwiftlySheetLine()
                SwiftlySheetEnd { opened = false }
            }
    }

    @ViewBuilder
    private func line(_ row: SwiftlyCore.SeerrSeasonRowInfo) -> some View {
        if row.onServer, let own = library.first(where: { $0.number == row.number }) {
            SeasonPickerEntry(title: own.name, selected: own.id == selectedID) {
                selectLibrary(own); opened = false
            }
        } else {
            SeasonPickerEntry(title: row.title, badge: row.badge, inert: !row.selectable) {
                guard row.selectable else { return }
                opened = false
                request(row.number)
            }
        }
    }
}
