import JellyfinKit
import SwiftUI

// **Which kind, then its sign-in: the pages that tie the picker to the three flows.**
//
// The picker and the flows are finished views; this is only the switch between them.
// State instead of a stack of pushes: the arrow of a flow goes back to the picker, and
// the picker's own arrow (in "Server hinzufügen") leaves the whole thing. A flow that
// signs an account in calls `finished`, which leaves the page where it started.

/// The first page of the app, before any server is known.
struct FirstStartView: View {
    let model: AppModel
    @State private var state = FirstStartState()

    var body: some View {
        switch state.chosen {
        case nil:
            ServerKindPicker(purpose: .firstStart) { state.pick($0) }
                // Accounts the core marked "needs sign-in" (after "Neu anmelden" on an error page): one tap to the form.
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    UnreadableAccountsSection { state.reopen($0, address: UnreadableAccounts.route(for: $0).preset) }
                        .frame(maxWidth: Theme.formWidth)
                        .padding(.bottom, 8)
                }
                #if DEBUG
                .onReceive(NotificationCenter.default.publisher(for: .proofTapFirstRow)) { _ in
                    if let kind = UnreadableAccounts.shared.kinds.first { state.reopen(kind, address: UnreadableAccounts.route(for: kind).preset) }
                }
                #endif
        case .jellyfin:
            ConnectView(model: model, back: { state.back() }, presetAddress: state.address)
        case .emby:
            EmbyFlowPage(app: model, address: state.address, finished: {}, back: { state.back() },
                         useJellyfin: { state.useJellyfin(at: $0) })
        case .plex:
            PlexFlowPage(app: model, finished: {}, back: { state.back() })
        }
    }
}

/// "Server hinzufügen" and the plus on a card. Without `route.kind` the picker comes
/// first; with it (a second account on a known server) the page goes straight to that
/// kind's sign-in.
struct AddServerFlow: View {
    let model: AppModel
    let route: ServerRoute

    @Environment(\.dismiss) private var dismiss
    @State private var chosen: ServerKind?
    @State private var carried: URL?

    private var kind: ServerKind? { route.kind ?? chosen }
    /// The arrow of a flow: back to the picker, or out when there was no picker.
    private func back() { if route.kind == nil { carried = nil; chosen = nil } else { dismiss() } }

    var body: some View {
        switch kind {
        case nil:
            ServerKindPicker(purpose: .addServer, pick: { chosen = $0 }, back: { dismiss() })
        case .jellyfin:
            ServerOnboardingView(model: model, preset: route.preset ?? carried,
                                 done: { dismiss() }, kindPicked: true, back: { back() })
        case .emby:
            EmbyFlowPage(app: model, address: route.preset?.absoluteString,
                         finished: { dismiss() }, back: { back() },
                         useJellyfin: { carried = URL(string: $0); chosen = .jellyfin })
        case .plex:
            PlexFlowPage(app: model, finished: { dismiss() }, back: { back() })
        }
    }
}

/// The Emby sign-in with its model, made when the page appears (the model needs the app).
struct EmbyFlowPage: View {
    let app: AppModel
    var address: String?
    let finished: () -> Void
    let back: () -> Void
    var useJellyfin: ((String) -> Void)?
    @State private var page: EmbySignInModel?

    var body: some View {
        ZStack {
            if let page { EmbySignInView(model: page) } else { Theme.reason.ignoresSafeArea() }
        }
        .onAppear {
            guard page == nil else { return }
            page = app.embySignInModel(address: address, finished: finished, back: back,
                                       useJellyfin: useJellyfin)
        }
    }
}

/// The Plex sign-in with its model.
struct PlexFlowPage: View {
    let app: AppModel
    let finished: () -> Void
    let back: () -> Void
    @State private var page: PlexSignInModel?

    var body: some View {
        ZStack {
            if let page { PlexSignInView(model: page) } else { Theme.reason.ignoresSafeArea() }
        }
        .onAppear {
            guard page == nil else { return }
            page = app.plexSignInModel(finished: finished, back: back)
        }
    }
}
