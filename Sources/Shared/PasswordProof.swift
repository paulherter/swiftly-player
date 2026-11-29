#if DEBUG
import Foundation
import JellyfinKit
import SwiftlyCore

/// `-SwiftlyPasswordProof` (with `-SwiftlyFixture`): runs the account-password life cycle against the fixture server
/// and notes only yes/no facts (`LiveRun.note`, never the password): remembered at the sign-in, Seerr signs in by itself,
/// a refused password is forgotten and the form stays, nothing is left after the sign-out.
@MainActor
enum PasswordProof {
    static func run(_ model: AppModel) async {
        guard let live = LiveRun.session() else { return }
        let user = live.userName
        let server = Session.serverIdentity(of: live.serverURL)
        let source = KeychainSeerrPassword(server: server, user: user)
        source.forget()
        let config = #"{"address":"\#(live.serverURL.absoluteString)","headers":[]}"#
        func phase(_ secret: KeychainSeerrPassword?) async -> String {
            let screen = SeerrCore.setup()
            try? await screen.start(isAdmin: false, config: config, stored: nil, user: user, secret: secret, plexToken: nil)
            let info = screen.info()
            return String(describing: info.phase) + (info.error.map { " (" + $0 + ")" } ?? "")
        }
        // 0. Before any sign-in nothing is stored: Seerr would have to ask.
        let before = source.password() == nil
        let askFirst = await phase(source)
        // 1. The Jellyfin sign-in keeps the password.
        var signInError = "none"
        do {
            try await AccountsHost.shared.signIn(address: live.serverURL, kind: .jellyfin, user: user, password: "demo")
        } catch { signInError = String(describing: error) }
        let remembered = source.password() == "demo"
        // 2. Seerr signs in by itself, without any input.
        let silent = await phase(source)
        // 3. A password Seerr refuses is forgotten; the form stays as the fallback.
        source.remember(password: "falsch")
        let refused = await phase(source)
        let forgottenAfterRefusal = source.password() == nil
        // 4. Sign-out deletes it.
        source.remember(password: "demo")
        model.signOut()
        let afterSignOut = source.password() == nil
        LiveRun.note(["kind": "password-proof", "empty-before": before, "phase-without-password": askFirst,
                      "remembered-at-sign-in": remembered, "sign-in-error": signInError, "phase-silent": silent, "phase-refused": refused,
                      "forgotten-after-refusal": forgottenAfterRefusal, "forgotten-after-sign-out": afterSignOut])
    }
}
#endif
