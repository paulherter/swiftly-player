import SwiftlyMusicCore

/// **The audio of the app in one place:** the PCM sink, the audio session and the lock screen around the
/// core's player. Screens get the player from here (`MusicAudio.player(in:)`), never from `makePlayer` directly.
@MainActor
enum MusicAudio {
    /// The player model of `session`, made on first use with its sink and system hosts attached.
    static func player(in session: MusicSession) throws -> PlayerModel {
        if let player = session.player { return player }
        let sink = SampleBufferSink(session: AudioSessionHost.shared)
        let player = try session.makePlayer(sink: sink)
        AudioSessionHost.shared.attach(player)
        NowPlayingHost.shared.attach(player)
        return player
    }
}
