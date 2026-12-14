import AppKit
import Foundation

/// **Proof sign-in for the Mac** (the phone's path, `MusicProof`): `-MusicProofSignIn "<url>|<name>|<password>"` or the
/// environment `MUSIC_PROOF_SIGNIN` signs in against the test server without typing.
/// `-MusicProofShot <png> [-MusicProofShotDelay <s>] [-MusicProofRoute outsideAlbum:<key>|fetching|charts|audiobooks|album:<id>|artist:<id>|playlist:<id>|genre:<id>|favourites|downloaded|library|search]` draws the
/// window into a picture and quits (the window draws itself, no screen recording). DEBUG only.
@MainActor
enum MusicMacProof {
    static func run() async {
        #if DEBUG
        let session = AppCore.shared.session
        // `-MusicProofHolen <scene>`: the scripted fake DroppedNeedle (same as the phone's), so the Holen routes draw without a server.
        if HolenProof.scene != nil { HolenProof.install() }
        guard !session.isSignedIn,
              let login = UserDefaults.standard.string(forKey: "MusicProofSignIn")
                ?? ProcessInfo.processInfo.environment["MUSIC_PROOF_SIGNIN"].flatMap({ $0.isEmpty ? nil : $0 })
        else { return }
        let parts = login.split(separator: "|", omittingEmptySubsequences: false).map(String.init)
        guard parts.count == 3 else { return }
        session.signIn.submitAddress(parts[0])
        for _ in 0 ..< 100 where session.signIn.view.step != .credentials {
            try? await Task.sleep(for: .milliseconds(200))
        }
        session.signIn.submitCredentials(name: parts[1], password: parts[2])
        #endif
    }

    /// The route and the picture, after sign-in (`run` first).
    static func shoot(go: (String) -> Void) async {
        #if DEBUG
        let defaults = UserDefaults.standard
        guard let path = defaults.string(forKey: "MusicProofShot") else { return }
        if let route = defaults.string(forKey: "MusicProofRoute") { go(route) }
        let delay = defaults.double(forKey: "MusicProofShotDelay")
        try? await Task.sleep(for: .seconds(delay > 0 ? delay : 12))
        guard let content = NSApp.windows.first(where: { $0.isVisible && $0.contentView != nil })?.contentView,
              let store = content.bitmapImageRepForCachingDisplay(in: content.bounds) else { exit(2) }
        content.cacheDisplay(in: content.bounds, to: store)
        try? store.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
        exit(0)
        #endif
    }
}
