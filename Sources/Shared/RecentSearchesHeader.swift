import SwiftUI
import SwiftlyDesign

/// The head of "Zuletzt gesucht": the heading and the small "Löschen" word on one line, with the room above it. One part for the
/// iPad and the Mac search page, so the two never differ in spacing or hit area.
struct RecentSearchesHeader<Title: View>: View {
    let title: Title
    let clear: () -> Void

    init(@ViewBuilder title: () -> Title, clear: @escaping () -> Void) {
        self.title = title()
        self.clear = clear
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            title
            Spacer(minLength: SwiftlyTokens.Spacing.sm)
            Button(action: clear) {
                Text("Löschen")
                    .growing(13, .medium)
                    .foregroundStyle(Theme.fontVeryQuiet)
                    // 44 pt hit area, the word stays small.
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(Theme.PressRow())
        }
        .padding(.top, SwiftlyTokens.Spacing.recentSearchesTop)
    }
}
