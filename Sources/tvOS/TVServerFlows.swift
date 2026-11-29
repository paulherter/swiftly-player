import JellyfinKit
import SwiftUI

/// **First start: the picker, then the page of the chosen kind.** The remote's version of the
/// iPhone's `FirstStartView`; the Menu button on a kind's page is one step back to the picker.
struct TVFirstStartView: View {
    let model: AppModel

    @State private var state = FirstStartState()

    var body: some View {
        switch state.chosen {
        case nil:
            TVServerKindPicker(purpose: .firstStart) { state.pick($0) }
                // Accounts the core marked "needs sign-in" (after "Neu anmelden" on an error page): one press to the form.
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    UnreadableAccountsTVRows { state.reopen($0, address: UnreadableAccounts.route(for: $0).preset) }
                        .frame(maxWidth: 900)
                        .padding(.bottom, 40)
                }
                #if DEBUG
                .onReceive(NotificationCenter.default.publisher(for: .proofTapFirstRow)) { _ in
                    if let kind = UnreadableAccounts.shared.kinds.first { state.reopen(kind, address: UnreadableAccounts.route(for: kind).preset) }
                }
                #endif
        case .jellyfin:
            ServerView(model: model, presetAddress: state.address,
                       back: { state.back() })
        case .emby:
            TVEmbyFlowPage(app: model, address: state.address, finished: {}, back: { state.back() },
                           useJellyfin: { state.useJellyfin(at: $0) })
        case .plex:
            TVPlexFlowPage(app: model, finished: {}, back: { state.back() })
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

    @State private var chosen: ServerKind?
    @State private var carried: URL?

    private var kind: ServerKind? { route.kind ?? chosen }
    /// The arrow of a flow: back to the picker, or out when there was no picker.
    private func back() { if route.kind == nil { carried = nil; chosen = nil } else { close() } }

    var body: some View {
        switch kind {
        case nil:
            TVServerKindPicker(purpose: .addServer, pick: { chosen = $0 }, back: close)
        case .jellyfin:
            ServerOnboardingView(model: model, close: close, preset: route.preset ?? carried,
                                 kindPicked: true, back: back)
        case .emby:
            TVEmbyFlowPage(app: model, address: route.preset?.absoluteString,
                           finished: close, back: back,
                           useJellyfin: { carried = URL(string: $0); chosen = .jellyfin })
        case .plex:
            TVPlexFlowPage(app: model, finished: close, back: back)
        }
    }
}

/// The Emby sign-in with its model, made when the page appears (the model needs the app).
struct TVEmbyFlowPage: View {
    let app: AppModel
    var address: String?
    let finished: () -> Void
    let back: () -> Void
    var useJellyfin: ((String) -> Void)?
    @State private var page: EmbySignInModel?

    var body: some View {
        ZStack {
            if let page { TVEmbySignInView(model: page) } else { Theme.reason.ignoresSafeArea() }
        }
        .tvFocusStart()
        .onAppear {
            guard page == nil else { return }
            page = app.embySignInModel(address: address, finished: finished, back: back,
                                       useJellyfin: useJellyfin)
        }
    }
}

/// The Plex sign-in with its model.
struct TVPlexFlowPage: View {
    let app: AppModel
    let finished: () -> Void
    let back: () -> Void
    @State private var page: PlexSignInModel?

    var body: some View {
        ZStack {
            if let page { TVPlexSignInView(model: page) } else { Theme.reason.ignoresSafeArea() }
        }
        .tvFocusStart()
        .onAppear {
            guard page == nil else { return }
            page = app.plexSignInModel(finished: finished, back: back)
        }
    }
}

/// A route is its own identity, so it can drive `fullScreenCover(item:)` on the profile page.
extension ServerRoute: Identifiable {
    var id: Self { self }
}
