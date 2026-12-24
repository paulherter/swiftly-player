import JellyfinKit
import SwiftlyCore
import Observation
import SwiftUI
import SwiftlyDesign

/// **Saved accounts that could not be read (u7-1b, UNBUILT: no xcodebuild was run for this file).**
///
/// Everything comes from the core (`AccountsHost`): the sentence ("Dein Konto bei Emby konnte nicht gelesen werden.
/// Melde dich neu an.") and one row per server that needs a new sign-in, with its address and second line ("Neu anmelden
/// nötig"). The shell decides nothing: it says the sentence once per process and lists the rows; a tap opens that
/// server's sign-in with the address the core kept (`UnreadableAccounts.route(for:)`).
@MainActor @Observable
final class UnreadableAccounts {
    static let shared = UnreadableAccounts()

    private(set) var notice: String?
    private(set) var rows: [Row] = []
    /// The kinds of the rows, each once.
    var kinds: [JellyfinKit.ServerKind] { rows.reduce(into: []) { if !$0.contains($1.kind) { $0.append($1.kind) } } }
    /// The sentence is told once; the rows stay until the account is signed in again.
    private var told = false

    private init() {}

    /// One server that needs a new sign-in (F-52: two servers of one kind are two rows).
    struct Row: Identifiable, Equatable {
        let kind: JellyfinKit.ServerKind
        /// Where it was signed in; `nil` when the core cannot say.
        let address: URL?
        /// Who was signed in there; `nil` when the core cannot say.
        var user: String?
        /// "Neu anmelden nötig", then who was signed in and where, as far as the core knows.
        let under: String
        var id: String { UnreadableAccounts.name(kind) + (address?.absoluteString ?? "") }
    }

    /// Reads the core again (after a sign-in the rows go away on their own).
    func refresh() {
        // A blind keychain (neighbour snapshots) reads nothing on purpose: that is not "could not be read".
        #if DEBUG
        if Keychain.snapshotBlind { rows = []; notice = nil; return }
        #endif
        let host = AccountsHost.shared
        rows = host.signInRows().map { Row(kind: Self.jellyfinKind($0.kind), address: $0.serverUrl.isEmpty ? nil : URL(string: $0.serverUrl),
                                             user: $0.userName.isEmpty ? nil : $0.userName, under: $0.under) }
        notice = told ? nil : host.unreadableNotice()
    }

    /// The notice has been on screen: it does not come back.
    func markTold() { if notice != nil { told = true } }

    /// Not bound to the main actor: `Row.id` asks it too.
    nonisolated static func name(_ kind: JellyfinKit.ServerKind) -> String {
        switch kind {
        case .jellyfin: "Jellyfin"
        case .emby: "Emby"
        case .plex: "Plex"
        }
    }

    /// The page a "sign in again" row opens: that server's sign-in with its address already filled in.
    static func route(for row: Row) -> ServerRoute { ServerRoute(preset: row.address, kind: row.kind, user: row.user) }

    /// The same for a kind alone: the server of it that was refused last (u7-5).
    static func route(for kind: JellyfinKit.ServerKind) -> ServerRoute {
        let address = AccountsHost.shared.signInURL(for: coreKind(kind))
        return ServerRoute(preset: address, kind: kind, user: shared.rows.first { $0.kind == kind && $0.address == address }?.user)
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

/// **The first-start page only when nobody is signed in.** While the stored accounts cannot be read (`AppModel.accountsRead`) the
/// bare ground stands, as at every launch; after a few seconds the reason with "Erneut versuchen" and the way to a new sign-in.
struct AccountsUnreadableGate<FirstStart: View>: View {
    let model: AppModel
    @ViewBuilder let firstStart: () -> FirstStart

    var body: some View {
        switch model.accountsRead {
        case .read: firstStart()
        case .waiting: Color.clear
        case .failed:
            SwiftlyStatusPage(.error, symbol: "lock", title: "Deine Anmeldung lässt sich gerade nicht lesen.",
                              // "Still there" only where the last successful read found an account.
                              text: StoredAccountsNote.known() ? "Sie ist noch da. Versuch es gleich nochmal." : "Versuch es gleich nochmal.",
                              primary: (title: "Erneut versuchen", perform: { model.accountsRetry() }),
                              quiet: (title: "Neu anmelden", perform: { model.accountsGiveUp() }))
        }
    }
}

/// What a flow does when the user taps an unreadable account: the host (first start) sets it, the welcome page reads it.
private struct UnreadableSignInKey: EnvironmentKey {
    static var defaultValue: ((UnreadableAccounts.Row) -> Void)? { nil }
}

extension EnvironmentValues {
    var unreadableSignIn: ((UnreadableAccounts.Row) -> Void)? {
        get { self[UnreadableSignInKey.self] }
        set { self[UnreadableSignInKey.self] = newValue }
    }
}

/// The notice and one row per server that needs a new sign-in, as a settings group (profile page, first-start page).
/// The sentence stands under the group; a tap on a row calls `signIn`. The page around it reads the core
/// (`UnreadableAccounts.refresh()`): without rows nothing stands here, and a `task` on nothing never runs.
struct UnreadableAccountsSection: View {
    let signIn: (UnreadableAccounts.Row) -> Void
    @State private var state = UnreadableAccounts.shared

    var body: some View {
        Group {
            if !state.rows.isEmpty {
                SettingGroup(title: "Neu anmelden", footer: state.notice) {
                    ForEach(state.rows) { row in
                        SwiftlyRow(.navigation, mark: Image(UnreadableAccounts.brand(row.kind)).resizable().scaledToFit(),
                                   title: Text(verbatim: UnreadableAccounts.name(row.kind)), under: Text(verbatim: row.under),
                                   action: { signIn(row) })
                            .accessibilityIdentifier("login-unreadable-\(UnreadableAccounts.name(row.kind).lowercased())")
                    }
                }
            }
        }
        .onDisappear { state.markTold() }
    }
}
