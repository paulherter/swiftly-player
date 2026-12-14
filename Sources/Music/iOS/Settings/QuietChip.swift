import SwiftUI
import SwiftlyDesign

/// The package's `SwiftlyChip` with the quiet accent for the chosen one (Smart Downloads).
struct QuietChip: View {
    let text: String
    let selected: Bool
    var enabled = true
    let action: () -> Void

    var body: some View {
        SwiftlyChip(text, selected: selected, action: action)
            .musicParts()
            .disabled(!enabled)
            .opacity(enabled ? 1 : 0.4)   // token-lint: allow opacity.disabled
    }
}

/// A scrolling row of `QuietChip`s, edge to edge with the page margin.
struct QuietChipRow<Item: Hashable>: View {
    let items: [(item: Item, label: String, selected: Bool)]
    let tap: (Item) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {   // token-lint: allow space.sm chip gap
                ForEach(items, id: \.item) { entry in
                    QuietChip(text: entry.label, selected: entry.selected) { tap(entry.item) }
                }
            }
            .padding(.horizontal, Theme.margin(wide: false))
        }
    }
}
