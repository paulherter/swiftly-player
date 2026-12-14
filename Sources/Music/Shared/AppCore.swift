import Foundation
import JellyfinKit
import SwiftlyMusicCore
import os

/// **The one place that creates Music's Rust core.**
///
/// The Player files that Music reuses (`LookStore`, later `SupportModel`) read `AppCore.shared.raw`;
/// Music provides this class under the same name, so those files compile unchanged apart from their
/// core import line. Screens get their models from `session` (`session.start`, `session.signIn`,
/// `session.albumModel(albumId:)`, `MusicAudio.player(in:)`); they never build view models.
@MainActor
final class AppCore {
    /// One core per process.
    static let shared = AppCore()

    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "core")

    /// The core, its long-lived models and the host loops (`session.run()` from a `.task` on the root).
    let session: MusicSession

    /// What the mini player and the sheet read, fed by the player model.
    let nowPlaying: PlayerNowPlaying

    /// Whether the "Abspielen auf" sheet stands (the device buttons set it, the root's host shows it).
    let deviceSheet = DeviceSheetState()

    /// The music core (the seam the reused Player files read: `lookModel()`, `supportModel()`).
    var raw: MusicCore { session.core }

    private init() {
        let log = Self.log
        do {
            session = try MusicSession(
                // Proof and fixture launches (DEBUG) use their own Keychain service, like the Player's.
                // No access group: the first one of the entitlements is Music's own
                // (`de.paulherter.swiftly.music`), so the old app's `musik.konten` carry over.
                secrets: KeychainSecretStore(service: ProofIsolation.keychainService()),
                store: MusicKeyValueStore(),
                http: URLSessionHttpClient(),
                installId: Self.installId(),
                appVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0",
                deviceName: Self.deviceName(),
                log: { line in
                    log.notice("\(line, privacy: .public)")
                    // The share-log ring of the Player (redacts on entry); "Protokoll teilen" reads it.
                    LogRing.shared.append(line)
                    print("[music-core]", line)
                })
        } catch {
            fatalError("Swiftly Music core could not start: \(error)")
        }
        // The player over the Rust audio engine, with the Apple sink, audio session and lock screen (`MusicAudio`).
        do {
            let player = try MusicAudio.player(in: session)
            nowPlaying = PlayerNowPlaying(player: player, connect: session.connect)
        } catch {
            fatalError("Swiftly Music player could not start: \(error)")
        }
        // The first states the view models delivered (launch proof).
        let status = session.start.status
        let signIn = session.signIn.view
        Self.log.notice(
            "first states: start=\(String(describing: status), privacy: .public) sign-in step=\(String(describing: signIn.step), privacy: .public) title=\(signIn.title, privacy: .public)"
        )
        print("[music-core] first states: start=\(status) sign-in step=\(signIn.step) title=\(signIn.title)")
    }

    private var loops: [Task<Void, Never>] = []

    /// Starts the host loops of the core and the player once: from the phone's window (`MusicApp`) or from the car
    /// (CarPlay can start the app without any window). A second call does nothing.
    func startLoops() {
        guard loops.isEmpty else { return }
        let session = session, nowPlaying = nowPlaying
        loops = [
            Task { await session.run() },
            Task { await nowPlaying.run() },
        ]
    }

    /// A random id of this installation (the Jellyfin device id is made from it), kept in `UserDefaults`.
    private static func installId() -> String {
        let key = "musik.installId"
        if let id = UserDefaults.standard.string(forKey: key) { return id }
        let id = UUID().uuidString.lowercased()
        UserDefaults.standard.set(id, forKey: key)
        return id
    }

    /// What the server lists this device under, ASCII only ("Swiftly Music (iPhone)").
    private static func deviceName() -> String { "Swiftly Music" }
}
