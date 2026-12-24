import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

/// **First start: the picker, then the page of the chosen kind.** The remote's version of the
/// iPhone's `FirstStartView`; the Menu button on a kind's page is one step back to the picker.
struct TVFirstStartView: View {
    let model: AppModel
    /// A kind the core lists as "Neu anmelden nötig" that was picked: its sign-in opens with the address the core kept.
    @State private var again: ServerRoute?

    var body: some View {
        if let again, let kind = again.kind {
            TVLoginFlowView(model: model,
                            entry: .signInAgain(user: again.user ?? "", address: again.preset?.absoluteString ?? "", kind: Self.coreKind(kind)),
                            close: { self.again = nil })
        } else {
            // The core keeps the mark across launches; the shell lists it under the picker (same section as iPhone and Mac).
            TVLoginFlowView(model: model, entry: .firstRun)
                .environment(\.unreadableSignIn, { again = UnreadableAccounts.route(for: $0) })
        }
    }

    private static func coreKind(_ kind: JellyfinKit.ServerKind) -> SwiftlyCore.ServerKind {
        switch kind {
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }
}

/// **"Server hinzufügen" from the profile, and the plus on an account of a known server.**
/// Without `route.kind` the picker comes first; with it (a second account on a known server)
/// the page goes straight to that kind's sign-in. `close` leaves the whole flow.
struct TVAddServerFlow: View {
    let model: AppModel
    let route: ServerRoute
    let close: () -> Void

    var body: some View {
        TVLoginFlowView(model: model, entry: entry, close: close)
    }

    /// As on the iPhone (`AddServerFlow`): the core's add-account entry knows where each kind starts.
    private var entry: SwiftlyCore.LoginFlowEntry {
        let address = route.preset?.absoluteString ?? ""
        switch route.kind {
        case nil: return .addServer
        // Someone who was signed in there signs in again under that name; without one it is a new account.
        case .some(let kind):
            return route.user.map { .signInAgain(user: $0, address: address, kind: UnreadableAccounts.core(kind)) }
                ?? .addAccount(server: address, kind: UnreadableAccounts.core(kind))
        }
    }
}

/// A route is its own identity, so it can drive `fullScreenCover(item:)` on the profile page.
extension ServerRoute: Identifiable {
    var id: Self { self }
}
