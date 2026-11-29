import JellyfinKit
import SwiftlyCore
import Observation
import SwiftUI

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
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }
}

/// The notice and the greyed rows, for the profile page (iPhone, iPad, Mac). A tap on a row calls `signIn`.
struct UnreadableAccountsSection: View {
    let signIn: (JellyfinKit.ServerKind) -> Void
    @State private var state = UnreadableAccounts.shared

    var body: some View {
        VStack(alignment: .leading, spacing: CGFloat(SwiftlyDesignTokens.Touch.spaceMd)) {
            if !state.kinds.isEmpty {
                if let notice = state.notice {
                    Text(verbatim: notice)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .accessibilityAddTraits(.isStaticText)
                }
                ForEach(state.kinds, id: \.self) { kind in
                    Button { signIn(kind) } label: {
                        HStack {
                            Text(verbatim: UnreadableAccounts.name(kind))
                            Spacer(minLength: 12)
                            Text(verbatim: state.label)
                        }
                        .foregroundStyle(.secondary)
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(verbatim: "\(UnreadableAccounts.name(kind)), \(state.label)"))
                    .accessibilityAddTraits(.isButton)
                }
            }
        }
        .padding(.horizontal, state.kinds.isEmpty ? 0 : 16)
        .task { state.refresh() }
        .onDisappear { state.markTold() }
    }
}
