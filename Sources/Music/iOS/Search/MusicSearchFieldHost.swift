import SwiftlyDesign
import SwiftUI
import SwiftlyMusicCore

/// The search page's typed term and whether its field has the keyboard. The page reads it for the results; the field
/// itself is drawn by the root (`MusicSearchFieldHost`), so both share this one box.
@MainActor @Observable final class MusicSearchInput {
    var text = ""
    var focused = false
}

/// **The Player's floating field** (`SwiftlySearchField(.floating)`) for Suche, drawn by `MusicRoot` above the mini player
/// and the bar. Inside the page it lay under the bar's edge blur, which the root draws after every page, and its words
/// were blurred. At rest it keeps `float-gap` over the mini player
/// row; with the keyboard up it sits on the keyboard, the move on the sheet motion, like the Player's.
struct MusicSearchFieldHost: View {
    @Bindable var input: MusicSearchInput
    let model: SearchModel
    /// The page's room under its content (bar, mini player row and gap), the same number the page gets.
    let bottomClearance: CGFloat
    let wide: Bool
    @FocusState private var focused: Bool

    var body: some View {
        SwiftlySearchField(.floating, text: $input.text, placeholder: Text("Künstler, Alben, Songs"),
                           clearLabel: Text("Eingabe löschen"),
                           icon: Image(icon: "magnifyingglass", size: SwiftlyTokens.TypeScale.labelField.size),
                           clearIcon: Image(icon: "xmark.circle.fill", size: SwiftlyTokens.TypeScale.labelField.size),
                           focused: $focused) { model.submit() }
            .environment(\.swiftlyTypeface, .app)
            .frame(maxWidth: wide ? Theme.readWidth : .infinity)
            .padding(.horizontal, Theme.margin(wide: false))
            .padding(.bottom, focused ? SwiftlyTokens.Spacing.sm
                                      : bottomClearance - Theme.edgeSpacing + SwiftlyTokens.Spacing.floatGap)
            .animation(Theme.sheetMotion, value: focused)
            .onChange(of: focused) { _, now in if input.focused != now { input.focused = now } }
            .onChange(of: input.focused, initial: true) { _, wanted in if focused != wanted { focused = wanted } }
    }
}
