#if DEBUG
import Foundation
import OSLog
import SwiftlyMusicCore

/// **Launch proof of the audio path** (`-MusicAudioProof`, DEBUG only): signs in to the public Navidrome demo
/// server, plays the first album of the Start rails, lets it run, skips to the next song and seeks, and logs the
/// player's state and position every second (`[audio-proof] ...`). Silent proof: it reads the app's own state,
/// the simulator stays muted.
@MainActor
enum AudioProof {
    static var requested: Bool { ProcessInfo.processInfo.arguments.contains("-MusicAudioProof") }
    /// `-MusicProofPlay all|shuffle`: the UI path (Start, album, Abspielen) plays; this only watches the player.
    static var watching: Bool { UserDefaults.standard.string(forKey: "MusicProofPlay") != nil }

    /// Logs every state change at 100 ms and the position every second for `seconds`.
    static func watch(_ player: PlayerModel, seconds: Int) async {
        var lastState = ""
        var lastTrack: String?
        var lastSecond = -1
        for tick in 0..<(seconds * 10) {
            let now = player.now
            let state = "\(now.state)"
            if state != lastState { lastState = state; say("t=\(tick / 10).\(tick % 10) STATE \(state)") }
            if now.trackId != lastTrack { lastTrack = now.trackId; say("t=\(tick / 10) TRACK \(now.title) duration=\(now.duration ?? -1)") }
            if tick / 10 != lastSecond, tick % 10 == 0 {
                lastSecond = tick / 10
                say("t=\(lastSecond) state=\(state) pos=\(String(format: "%.2f", player.position()))")
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
        say("done")
    }

    /// UI-path run: waits for the app's own player to play and watches it.
    static func runWatching() async {
        guard let player = try? MusicAudio.player(in: AppCore.shared.session) else { return say("FAIL player") }
        say("watching the UI path")
        await watch(player, seconds: 75)
    }

    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "proof")
    /// Goes to the unified log (a piped stdout is block-buffered and would hold the lines back).
    private static func say(_ line: String) { log.notice("[audio-proof] \(line, privacy: .public)") }

    static func run() async {
        let session = AppCore.shared.session
        if !session.isSignedIn {
            say("sign-in to demo.navidrome.org")
            session.signIn.submitAddress("https://demo.navidrome.org")
            guard await wait(30, { session.signIn.view.step == .credentials }) else { return say("FAIL no credentials step: \(session.signIn.view.step)") }
            session.signIn.submitCredentials(name: "demo", password: "demo")
            guard await wait(30, { session.isSignedIn }) else { return say("FAIL sign-in: \(session.signIn.view.step) \(session.signIn.view.error ?? "")") }
        }
        say("signed in")
        session.start.load()
        guard await wait(30, { albumId(session) != nil }) else { return say("FAIL no album in the rails: \(session.start.status)") }
        guard let albumId = albumId(session) else { return }
        let player: PlayerModel
        do { player = try MusicAudio.player(in: session) } catch { return say("FAIL player: \(error)") }
        Task { await player.observe() }
        let album = session.albumModel(albumId: albumId)
        Task { await album.observe() }
        album.load()
        guard await wait(30, { if case .loaded = album.view.screen { true } else { false } }) else { return say("FAIL album: \(album.view.screen)") }
        say("album \(albumId) loaded, play")
        Task { await watch(player, seconds: 78) }
        album.playAll()
        if ProcessInfo.processInfo.arguments.contains("-MusicAudioEqProof") {
            await eqSequence(player, session)
            return
        }

        var step = 0
        var skipped = false
        var sought = false
        for second in 0..<75 {
            try? await Task.sleep(for: .seconds(1))
            step += 1
            if step == 25, !skipped {
                skipped = true
                say("t=\(second) ACTION next")
                player.next()
            }
            if step == 40, !sought {
                sought = true
                say("t=\(second) ACTION seek to 60 s")
                player.seek(to: 60)
            }
        }
    }

    /// `-MusicAudioEqProof`: while a song plays, replays the same 5 s of it (seek to 20 s) under each preset and logs the
    /// switch; the sink's `[eq-proof] meter` lines show level and brightness change with the preset that PlayerVm
    /// handed to the engine (read them between the `SET` and `END` lines).
    private static func eqSequence(_ player: PlayerModel, _ session: MusicSession) async {
        guard await wait(40, { "\(player.now.state)".contains("playing") && player.position() > 2 }) else {
            return say("FAIL not playing: \(player.now.state)")
        }
        say("EQ playing, state=\(player.now.state) pos=\(String(format: "%.1f", player.position()))")
        let settings = session.settings
        for (name, preset) in [("off", EqPreset.off), ("bass", .bass), ("treble", .treble), ("off-again", .off), ("vocal", .vocal)] {
            player.seek(to: 20)
            try? await Task.sleep(for: .seconds(1))
            settings.setEqPreset(preset)
            try? await Task.sleep(for: .milliseconds(300))
            say("SET \(name) part.eqPreset=\(settings.part.eqPreset) gains=\(settings.part.eqGains) state=\(player.now.state)")
            try? await Task.sleep(for: .seconds(4))
            say("END \(name) pos=\(String(format: "%.1f", player.position()))")
        }
        // A band edit on a fixed preset becomes "Eigene".
        settings.setEqBand(0, db: 12)
        try? await Task.sleep(for: .milliseconds(500))
        say("BAND edit -> preset=\(settings.part.eqPreset) custom=\(settings.part.eqCustom)")
        settings.setCrossfade(5)
        try? await Task.sleep(for: .milliseconds(500))
        say("CROSSFADE -> \(settings.part.crossfadeS) s")
        settings.setCrossfade(0)
        settings.setEqPreset(.off)
        say("done")
    }

    private static func albumId(_ session: MusicSession) -> String? {
        for rail in session.start.rails.rails {
            for tile in rail.tiles {
                if case .collection(let ref) = tile.target, ref.kind == .album { return ref.id }
            }
        }
        return nil
    }

    private static func wait(_ seconds: Int, _ condition: @MainActor () -> Bool) async -> Bool {
        for _ in 0..<(seconds * 10) {
            if condition() { return true }
            try? await Task.sleep(for: .milliseconds(100))
        }
        return condition()
    }
}
#endif
