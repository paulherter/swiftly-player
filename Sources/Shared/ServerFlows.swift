import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

// **Which kind, then its sign-in: one flow for all three kinds.**
//
// The core's `LoginFlowModel` owns every step (picker, address, Plex link, profiles, servers); `LoginFlowView` draws it.
// Jellyfin, Plex and Emby differ only in the core's steps, not in a page of their own.

/// The first page of the app, before any server is known.
struct FirstStartView: View {
    let model: AppModel
    /// A kind the core lists as "Neu anmelden nötig" that was picked: its sign-in opens with the address the core kept.
    @State private var again: ServerRoute?

    var body: some View {
        if let again, let kind = again.kind {
            LoginFlowView(model: model,
                          entry: .signInAgain(user: again.user ?? "", address: again.preset?.absoluteString ?? "", kind: Self.coreKind(kind)),
                          close: { self.again = nil })
        } else {
            LoginFlowView(model: model, entry: .firstRun)
                // Accounts the core could not read: the welcome page lists them itself, one tap to the core's flow.
                .environment(\.unreadableSignIn, { again = UnreadableAccounts.route(for: $0) })
                #if DEBUG
                .onReceive(NotificationCenter.default.publisher(for: .proofTapFirstRow)) { _ in
                    if let row = UnreadableAccounts.shared.rows.first { again = UnreadableAccounts.route(for: row) }
                }
                #endif
        }
    }

    static func coreKind(_ kind: JellyfinKit.ServerKind) -> SwiftlyCore.ServerKind {
        switch kind {
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }
}

/// "Server hinzufügen" and the plus on a card. Without `route.kind` the picker comes first; with it (a second account on a
/// known server) the flow goes straight to that kind's sign-in.
struct AddServerFlow: View {
    let model: AppModel
    let route: ServerRoute

    @Environment(\.dismiss) private var dismiss

    /// The sign-in is done: the session swap carries the change (the stack is emptied there, without a slide). Popping
    /// this page first slid the "Hallo" page out to the right before the account page showed (Prüfer #19), so it only
    /// pops itself if the swap has not taken it away a moment later.
    private func finished() {
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(1500))
            dismiss()
        }
    }

    var body: some View {
        switch route.kind {
        case nil:
            LoginFlowView(model: model, entry: .addServer, close: { dismiss() }, finish: finished)
        case .some(let kind):
            LoginFlowView(model: model,
                          // Someone who was signed in there signs in again under that name; without one it is a new account.
                          entry: route.user.map { .signInAgain(user: $0, address: route.preset?.absoluteString ?? "", kind: FirstStartView.coreKind(kind)) }
                              ?? .addAccount(server: route.preset?.absoluteString ?? "", kind: FirstStartView.coreKind(kind)),
                          close: { dismiss() }, finish: finished)
        }
    }
}
