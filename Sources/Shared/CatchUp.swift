import SwiftlyCore
import SwiftUI

/// **Refresh only where someone is looking.**
///
/// Sections stay alive at opacity 0 after the first visit, and pages in the stack
/// sit under the top one. Every playback end and every checkmark used to make all
/// of them reload, including invisible ones: around 30 requests after every player
/// close, right when the end report runs. Now the covered page remembers that
/// something is due and catches up when you come back.
private struct CatchUpRunner: ViewModifier {
    let counter: Int
    /// From outside: applies in addition to the section and visibility.
    let front: Bool
    let tu: () -> Void

    @Environment(\.sectionActive) private var sectionActive
    /// The page is not covered by another one in the stack.
    @State private var visible = true
    /// Up to which counter value the page is up to date.
    @State private var completed: Int?

    private var active: Bool { sectionActive && visible && front }

    func body(content: Content) -> some View {
        content
            .onAppear {
                visible = true
                if completed == nil { completed = counter }
            }
            .onDisappear { visible = false }
            .onChange(of: counter) { _, new in
                guard active else { return }
                completed = new
                tu()
            }
            .onChange(of: active) { _, now in
                guard now, let completed, completed != counter else { return }
                self.completed = counter
                tu()
            }
    }
}

/// **A page whose server is silent asks again by itself** (F-341): a server that comes back tells nobody, so "Server ist
/// abgetaucht" stood until someone pressed "Erneut versuchen". The pace is the core's (`serverRetryAfter`: 3, 6, 12, 24, then
/// every 30 s). Only while the page is on screen, the app is in front and no player lies over it; coming back starts over.
private struct ServerBackRunner: ViewModifier {
    let model: AppModel
    /// The page shows (or stands on) the answer of a server that is away.
    let silent: Bool
    let ask: @MainActor () async -> Void

    @Environment(\.sectionActive) private var sectionActive
    @Environment(\.scenePhase) private var phase
    /// The page is not covered by another one in the stack.
    @State private var visible = true

    private var waits: Bool { silent && sectionActive && visible && phase == .active && !model.playerOpen }

    func body(content: Content) -> some View {
        content
            .onAppear { visible = true }
            .onDisappear { visible = false }
            // The answer that ends the silence also brings back the pictures that failed meanwhile (F-355).
            .onChange(of: silent) { was, now in if was, !now { ServerReturn.shared.happened() } }
            .task(id: waits) {
                guard waits else { return }
                var tries: UInt32 = 0
                while true {
                    try? await Task.sleep(for: .seconds(serverRetryAfter(tries: tries, server: model.session?.serverURL.absoluteString)))
                    guard !Task.isCancelled else { return }
                    // An account switch loads by itself.
                    if AccountSwitchTransition.shared.waits { continue }
                    tries += 1
                    // By the clock, not by the answer: a try that hangs is replaced by the next one. Its own task, because the
                    // answer that ends the silence also ends this one.
                    Task { await ask() }
                }
            }
    }
}

extension View {
    /// Calls `ask` again and again while the server is `silent` and someone is looking at the page.
    func asksWhenServerSilent(_ model: AppModel, silent: Bool, _ ask: @escaping @MainActor () async -> Void) -> some View {
        modifier(ServerBackRunner(model: model, silent: silent, ask: ask))
    }

    /// Calls `tu` when `counter` changes and the page is in front; otherwise at the
    /// next appearance.
    func catchUp(at counter: Int, front: Bool = true,
                   _ tu: @escaping () -> Void) -> some View {
        modifier(CatchUpRunner(counter: counter, front: front, tu: tu))
    }
}
