import MediaPlayer
import Observation
import SwiftlyMusicCore
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif
import os

#if canImport(UIKit)
private typealias PlatformImage = UIImage
#else
private typealias PlatformImage = NSImage
#endif

/// **Lock screen, Control Centre, headphone and car buttons.** `MPNowPlayingInfoCenter` shows what the
/// player's `now` part says (title, artist, album, length, position, rate, cover); `MPRemoteCommandCenter`
/// turns the system's buttons into player intents. The position is only sent when something changes
/// (song, state, seek): the system runs the clock itself from `elapsed` and `rate`.
@MainActor
final class NowPlayingHost {
    static let shared = NowPlayingHost()

    private static let log = Logger(subsystem: "de.paulherter.swiftly.music", category: "nowplaying")

    private var player: PlayerModel?
    private var shownTrack: String?
    private var shownArtwork: String?
    private var artworkTask: Task<Void, Never>?
    private var commandsInstalled = false

    private init() {}

    /// Starts following `player`: installs the remote commands once and re-publishes on every `now` change.
    func attach(_ player: PlayerModel) {
        guard self.player == nil else { return }
        self.player = player
        if !commandsInstalled {
            commandsInstalled = true
            Self.installCommands(Route(player: player))
        }
        publish()
        track()
    }

    /// Re-runs `publish` whenever something it read changes.
    private func track() {
        withObservationTracking {
            publish()
        } onChange: { [weak self] in
            Task { @MainActor in self?.track() }
        }
    }

    private func publish() {
        guard let player else { return }
        let now = player.now
        let center = MPNowPlayingInfoCenter.default()
        guard let trackId = now.trackId else {
            center.nowPlayingInfo = nil
            center.playbackState = .stopped
            shownTrack = nil
            shownArtwork = nil
            artworkTask?.cancel()
            return
        }
        var info = center.nowPlayingInfo ?? [:]
        if shownTrack != trackId {
            info = [:]
            shownTrack = trackId
            shownArtwork = nil
            artworkTask?.cancel()
            Self.log.notice("now playing: \(now.title, privacy: .public)")
        }
        info[MPMediaItemPropertyTitle] = now.title
        info[MPMediaItemPropertyArtist] = now.artist
        info[MPMediaItemPropertyAlbumTitle] = now.album
        info[MPMediaItemPropertyPlaybackDuration] = now.duration
        info[MPNowPlayingInfoPropertyMediaType] = MPNowPlayingInfoMediaType.audio.rawValue
        info[MPNowPlayingInfoPropertyDefaultPlaybackRate] = 1.0
        info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = player.position()
        // With the rate the system moves the position on by itself; paused must be exactly 0.
        info[MPNowPlayingInfoPropertyPlaybackRate] = now.anchor.rate
        center.nowPlayingInfo = info
        center.playbackState = now.playing ? .playing : .paused
        let remote = MPRemoteCommandCenter.shared()
        remote.likeCommand.isActive = now.favourite
        remote.changeShuffleModeCommand.currentShuffleType = now.shuffle ? .items : .off
        remote.changeRepeatModeCommand.currentRepeatType =
            switch now.repeat {
            case .off: .off
            case .all: .all
            case .one: .one
            }
        loadArtwork(for: now)
    }

    // MARK: Cover

    private func loadArtwork(for now: NowPart) {
        let address = (now.cover?.px600 ?? now.cover?.px300 ?? now.cover?.px1000).flatMap(URL.init(string:))
        guard let address, shownArtwork != address.absoluteString else { return }
        shownArtwork = address.absoluteString
        artworkTask?.cancel()
        artworkTask = Task { [weak self] in
            guard let (data, _) = try? await URLSession.shared.data(from: address), !Task.isCancelled,
                let image = PlatformImage(data: data)
            else { return }
            let artwork = Self.artwork(image)
            await MainActor.run {
                guard let self, self.shownArtwork == address.absoluteString else { return }
                var info = MPNowPlayingInfoCenter.default().nowPlayingInfo ?? [:]
                info[MPMediaItemPropertyArtwork] = artwork
                MPNowPlayingInfoCenter.default().nowPlayingInfo = info
            }
        }
    }

    /// Built outside the main actor: MediaPlayer asks for the picture on its own queue.
    nonisolated private static func artwork(_ image: PlatformImage) -> MPMediaItemArtwork {
        MPMediaItemArtwork(boundsSize: image.size) { _ in image }
    }

    // MARK: Remote commands

    /// Holds the player weakly and hops to the main actor for every command (MediaPlayer calls from its own thread).
    final class Route: @unchecked Sendable {
        private weak var player: PlayerModel?
        init(player: PlayerModel) { self.player = player }

        func run(_ action: @escaping @MainActor (PlayerModel) -> Void) {
            Task { @MainActor [player] in if let player { action(player) } }
        }
    }

    nonisolated private static func installCommands(_ route: Route) {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.isEnabled = true
        center.playCommand.addTarget { _ in route.run { $0.play() }; return .success }
        center.pauseCommand.isEnabled = true
        center.pauseCommand.addTarget { _ in route.run { $0.pause() }; return .success }
        center.togglePlayPauseCommand.isEnabled = true
        center.togglePlayPauseCommand.addTarget { _ in route.run { $0.toggle() }; return .success }
        center.nextTrackCommand.isEnabled = true
        center.nextTrackCommand.addTarget { _ in route.run { $0.next() }; return .success }
        center.previousTrackCommand.isEnabled = true
        center.previousTrackCommand.addTarget { _ in route.run { $0.previous() }; return .success }
        center.changePlaybackPositionCommand.isEnabled = true
        center.changePlaybackPositionCommand.addTarget { event in
            guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let seconds = event.positionTime
            route.run { $0.seek(to: seconds) }
            return .success
        }
        center.likeCommand.isEnabled = true
        center.likeCommand.addTarget { _ in route.run { $0.toggleFavourite() }; return .success }
        center.changeShuffleModeCommand.isEnabled = true
        center.changeShuffleModeCommand.addTarget { event in
            guard let event = event as? MPChangeShuffleModeCommandEvent else { return .commandFailed }
            let on = event.shuffleType != .off
            route.run { $0.setShuffle(on) }
            return .success
        }
        center.changeRepeatModeCommand.isEnabled = true
        center.changeRepeatModeCommand.addTarget { event in
            guard let event = event as? MPChangeRepeatModeCommandEvent else { return .commandFailed }
            let mode: Repeat =
                switch event.repeatType {
                case .one: .one
                case .all: .all
                default: .off
                }
            route.run { $0.setRepeat(mode) }
            return .success
        }
        // What the player does not have stays off, so the lock screen shows no dead buttons.
        for command in [
            center.skipForwardCommand, center.skipBackwardCommand, center.seekForwardCommand, center.seekBackwardCommand,
            center.dislikeCommand, center.bookmarkCommand,
        ] { command.isEnabled = false }
    }
}
