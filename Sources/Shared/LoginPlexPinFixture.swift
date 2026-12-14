import Foundation
#if canImport(SwiftlyCore)
import SwiftlyCore

/// Debug-only stand-in for plex.tv, so the PIN step can be driven without an account or a server
/// (launch with `-SwiftlyPlexPinFixture 1234`): one protected profile, the PIN is the argument, one server after it.
/// Everything else (steps, texts, the shake, the check at the fourth digit) is the core's.
enum LoginPlexPinFixture {
    static var pin: String? {
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        guard let i = args.firstIndex(of: "-SwiftlyPlexPinFixture"), args.indices.contains(i + 1) else { return nil }
        return args[i + 1]
        #else
        return nil
        #endif
    }

    /// With the fixture on, the Plex tile opens the core's Plex steps (the shipped pages still hand Plex to its own page).
    static var plexThroughCore: Bool { pin != nil }

    /// Answers the Plex effects locally; returns false for every other effect (and when the fixture is off).
    @MainActor static func answer(_ effect: SwiftlyCore.LoginFlowEffect, send: (SwiftlyCore.LoginFlowIntent) -> Void) -> Bool {
        guard let pin else { return false }
        switch effect {
        case .startPlexPin:
            send(.plexAnswered(answer: .profiles(account: "Fixture", profiles: [
                LoginPlexProfile(id: "p1", name: "Mama", image: nil, protected: true),
                LoginPlexProfile(id: "p2", name: "Papa", image: nil, protected: false)])))
        case .checkPlexPinDigits(let digits):
            send(.plexPinAnswered(answer: digits == pin ? .ok : .wrong))
            // Like the real run: after an accepted PIN the host looks up the servers by itself.
            if digits == pin {
                send(.plexAnswered(answer: .servers(account: "Fixture", servers: [
                    LoginPlexServer(id: "s1", name: "Fixture server", sharedBy: nil, local: true, online: true)])))
            }
        case .searchPlexServers:
            send(.plexAnswered(answer: .servers(account: "Fixture", servers: [
                LoginPlexServer(id: "s1", name: "Fixture server", sharedBy: nil, local: true, online: true)])))
        default: return false
        }
        return true
    }
}
#endif
