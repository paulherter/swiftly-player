import Foundation
import SwiftlyMusicCore
import os

/// **The one place that creates Music's Rust core on the Mac.** Same name and members as the phone's `AppCore`
/// (`session`, `raw`), so the Player files Music reuses read it unchanged. The Mac has no `PlayerNowPlaying`
/// (that one draws UIKit covers): the bar reads the core's player model (`player.now`) directly.
@MainActor
final class AppCore {
    static let shared = AppCore()

    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "core")

    let session: MusicSession
    let player: PlayerModel

    var raw: MusicCore { session.core }

    private init() {
        let log = Self.log
        do {
            session = try MusicSession(
                secrets: KeychainSecretStore(service: ProofIsolation.keychainService()),
                store: MusicKeyValueStore(),
                http: URLSessionHttpClient(),
                installId: Self.installId(),
                appVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0",
                deviceName: "Swiftly Music",
                log: { line in
                    log.notice("\(line, privacy: .public)")
                    print("[music-core]", line)
                })
        } catch {
            fatalError("Swiftly Music core could not start: \(error)")
        }
        do {
            player = try MusicAudio.player(in: session)
        } catch {
            fatalError("Swiftly Music player could not start: \(error)")
        }
        print("[music-core] first states: start=\(session.start.status) sign-in step=\(session.signIn.view.step)")
    }

    private var loops: [Task<Void, Never>] = []

    /// Starts the host loops of the core and the player once.
    func startLoops() {
        guard loops.isEmpty else { return }
        let session = session, player = player
        loops = [
            Task { await session.run() },
            Task { await player.observe() },
        ]
    }

    private static func installId() -> String {
        let key = "musik.installId"
        if let id = UserDefaults.standard.string(forKey: key) { return id }
        let id = UUID().uuidString.lowercased()
        UserDefaults.standard.set(id, forKey: key)
        return id
    }
}
