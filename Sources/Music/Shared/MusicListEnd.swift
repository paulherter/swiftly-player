import SwiftUI
import SwiftlyDesign
import SwiftlyMusicCore

/// **The end of every paged list** (Bibliothek, the "Alle" lists of Start, a genre's albums) on iPhone, iPad and Mac.
/// The core decides the state (`ListEnd`): nothing, a spinner while a page is on its way, or, when a page failed,
/// one short line and "Erneut versuchen" (the package's inline status, like the lists' own empty and error states).
struct MusicListEnd: View {
    let end: ListEnd
    let retry: () -> Void
    var look: SwiftlyStatusLook = .tokens

    var body: some View {
        switch end {
        case .complete, .more:
            EmptyView()
        case .loading:
            ProgressView()
                #if os(macOS)
                .controlSize(.small)
                #else
                .tint(look.textQuiet)
                #endif
                .frame(maxWidth: .infinity)
                .padding(.vertical, SwiftlyTokens.Spacing.xl)
                .accessibilityLabel(Text("Lädt"))
        case .failed(let message, let retryLabel):
            SwiftlyStatusPage(.error, placement: .inline, text: Text(verbatim: message),
                              primary: SwiftlyStatusAction(Text(verbatim: retryLabel), perform: retry),
                              look: look, top: SwiftlyTokens.Spacing.lg)
                .padding(.bottom, SwiftlyTokens.Spacing.xl)
        }
    }
}

extension ListEnd {
    /// Reaching the end asks for the next page (not while one is on its way, not after one failed).
    var wantsMore: Bool {
        if case .more = self { return true }
        return false
    }
}
