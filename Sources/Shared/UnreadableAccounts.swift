import JellyfinKit
import SwiftlyCore
import Observation
import SwiftUI
import SwiftlyDesign

/// **Saved accounts that could not be read (u7-1b, UNBUILT: no xcodebuild was run for this file).**
///
/// Everything comes from the core (`AccountsHost`): the sentence ("Dein Konto bei Emby konnte nicht gelesen werden.
/// Melde dich neu an."), the servers that need a new sign-in and the short label ("Neu anmelden nötig"). The shell
/// decides nothing: it says the sentence once per process and lists one row per server, whose tap opens that
/// server's sign-in with the address the core kept (`UnreadableAccounts.route(for:)`).
@MainActor @Observable
final class UnreadableAccounts {
    static let shared = UnreadableAccounts()

    private(set) var notice: String?
    private(set) var kinds: [JellyfinKit.ServerKind] = []
    private(set) var label = ""
    /// The sentence is told once; the rows stay until the account is signed in again.
    private var told = false

    private init() {}

    /// Reads the core again (after a sign-in the rows go away on their own).
    func refresh() {
        // A blind keychain (neighbour snapshots) reads nothing on purpose: that is not "could not be read".
        #if DEBUG
        if Keychain.snapshotBlind { kinds = []; notice = nil; return }
        #endif
        let host = AccountsHost.shared
        let found = host.needsSignInKinds()
        kinds = found.map(Self.jellyfinKind)
        label = host.needsSignInLabel()
        notice = told ? nil : host.unreadableNotice()
    }

    /// The notice has been on screen: it does not come back.
    func markTold() { if notice != nil { told = true } }

    static func name(_ kind: JellyfinKit.ServerKind) -> String {
        switch kind {
        case .jellyfin: "Jellyfin"
        case .emby: "Emby"
        case .plex: "Plex"
        }
    }

    /// The page a "sign in again" row opens: that kind's sign-in with the address the core kept already filled in (u7-5).
    static func route(for kind: JellyfinKit.ServerKind) -> ServerRoute {
        ServerRoute(preset: AccountsHost.shared.signInURL(for: coreKind(kind)), kind: kind)
    }

    private static func coreKind(_ kind: JellyfinKit.ServerKind) -> SwiftlyCore.ServerKind {
        switch kind {
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }

    private static func jellyfinKind(_ kind: SwiftlyCore.ServerKind) -> JellyfinKit.ServerKind {
        switch kind {
        case .jellyfin, .swiftly: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }
}

extension UnreadableAccounts {
    /// The brand's logo file of a kind (same names as the sign-in picker).
    static func brand(_ kind: JellyfinKit.ServerKind) -> String {
        switch kind {
        case .jellyfin: "BrandJellyfin"
        case .emby: "BrandEmby"
        case .plex: "BrandPlex"
        }
    }

    /// The core's kind of a shell kind (public for the flows that draw their own rows).
    static func core(_ kind: JellyfinKit.ServerKind) -> SwiftlyCore.ServerKind { coreKind(kind) }
}

/// What a flow does when the user taps an unreadable account: the host (first start) sets it, the welcome page reads it.
private struct UnreadableSignInKey: EnvironmentKey {
    static var defaultValue: ((JellyfinKit.ServerKind) -> Void)? { nil }
}

extension EnvironmentValues {
    var unreadableSignIn: ((JellyfinKit.ServerKind) -> Void)? {
        get { self[UnreadableSignInKey.self] }
        set { self[UnreadableSignInKey.self] = newValue }
    }
}

/// The notice and one row per account that needs a new sign-in, as a settings group (profile page, first-start page).
/// The sentence stands under the group; a tap on a row calls `signIn`.
struct UnreadableAccountsSection: View {
    let signIn: (JellyfinKit.ServerKind) -> Void
    @State private var state = UnreadableAccounts.shared

    var body: some View {
        Group {
            if !state.kinds.isEmpty {
                SettingGroup(title: "Neu anmelden", footer: state.notice) {
                    ForEach(state.kinds, id: \.self) { kind in
                        SwiftlyRow(.navigation, mark: Image(UnreadableAccounts.brand(kind)).resizable().scaledToFit(),
                                   title: Text(verbatim: UnreadableAccounts.name(kind)), under: Text(verbatim: state.label),
                                   action: { signIn(kind) })
                            .accessibilityIdentifier("login-unreadable-\(UnreadableAccounts.name(kind).lowercased())")
                    }
                }
            }
        }
        .task { state.refresh() }
        .onDisappear { state.markTold() }
    }
}
