import Observation
import SwiftUI
import SwiftlyMusicCore
import UIKit

/// **Feeds the mini player and the Wiedergabe sheet from the player model.**
///
/// The views read one surface, `NowPlayingSource`. This class keeps one such source in step with
/// `PlayerModel.now`: title, artist, cover, tint (the core's `NowPart.tint`, else what the feeder
/// computed from the decoded cover), `step` (the carousel direction), the play state and the position
/// anchor. The source is `nil` while the queue is empty, so no player shows before something was
/// played. The transport actions of the source go to the player model.
@MainActor
@Observable
final class PlayerNowPlaying {
    /// The source the views read; `nil` while nothing is queued.
    private(set) var source: NowPlayingSource?
    /// The song that was playing when the pill was swiped away; the pill stays hidden while it is still that one and paused.
    private var dismissedTrack: String?

    @ObservationIgnored private let player: PlayerModel
    /// The other devices: while one plays and is mirrored, the source shows it and the buttons go to it.
    @ObservationIgnored private let connect: ConnectModel?
    @ObservationIgnored private var wasPlaying = false
    @ObservationIgnored private let real = NowPlayingSource(title: "", artist: "", cover: nil, tints: PlayerNowPlaying.neutral)
    @ObservationIgnored private var coverKey: URL?
    @ObservationIgnored private var coverTask: Task<Void, Never>?

    /// The tint of a cover that has none yet: the control surface, so the mini player is never a hole.
    private static let neutral = SheetTints.player(hue: 0, chroma: 0, mini: SheetRGB(token: 0x2626_26FF))

    init(player: PlayerModel, connect: ConnectModel?) {
        self.player = player
        self.connect = connect
        // While another device plays (`connect.remote`), the buttons go to it; else to the local player.
        // Swiped away: only this iPhone lets go. While another device plays, the pill stays (it is not ours to stop).
        real.onDismiss = { [weak self, player] in
            guard let self, self.remote == nil else { return }
            self.dismissedTrack = player.now.trackId
            player.stop()
            #if DEBUG
            print("[music-mini] swiped away: playback stopped, pill hidden (track \(self.dismissedTrack ?? "-"))")
            #endif
            self.source = nil
        }
        real.onTogglePlay = { [weak self, player] in
            if let remote = self?.remote { remote.control(.toggle) } else { player.toggle() }
        }
        real.onToggleFavorite = { [weak self, player] in
            // While mirrored the heart belongs to the other device's song; the core sends it through the shared heart path.
            if let remote = self?.remote { remote.toggleRemoteFavourite() } else { player.toggleFavourite() }
        }
        real.onToggleShuffle = { [weak self, player] in
            if let remote = self?.remote { remote.control(.setShuffle(on: !(connect?.remote?.shuffle ?? false))) } else { player.setShuffle(!player.now.shuffle) }
        }
        real.onCycleRepeat = { [weak self, player] in
            if let remote = self?.remote {
                let next: Repeat = switch connect?.remote?.repeat ?? .off { case .off: .all; case .all: .one; case .one: .off }
                remote.control(.setRepeat(repeat: next))
            } else { player.cycleRepeat() }
        }
        real.onNext = { [weak self, player] in
            if let remote = self?.remote { remote.control(.next) } else { player.next() }
        }
        real.onPrevious = { [weak self, player] in
            if let remote = self?.remote { remote.control(.previous) } else { player.previous() }
        }
        real.onSeek = { [weak self, player] seconds in
            if let remote = self?.remote { remote.control(.seek(seconds: seconds)) } else { player.seek(to: seconds) }
        }
        real.onDevices = { AppCore.shared.deviceSheet.open() }
        real.onSeekToLyric = { player.seekToLyric($0) }
        real.onRetryLyrics = { player.retryLyrics() }
        real.lyricsLineAt = { player.lyricsLine(atMs: $0) }
        // The queue and the sleep timer are this iPhone's own: while another device is mirrored they are empty
        // (`applyRemote`) and their actions do nothing, so no tap starts or changes music here.
        real.onPlayFromQueue = { [weak self, player] in if self?.remote == nil { player.playFromQueue($0) } }
        real.onRemoveFromQueue = { [weak self, player] in if self?.remote == nil { player.removeFromQueue($0) } }
        real.onMoveInQueue = { [weak self, player] in if self?.remote == nil { player.moveInQueue(from: $0, to: $1) } }
        real.onRestoreRemoved = { [weak self, player] in if self?.remote == nil { player.restoreRemoved() } }
        real.onDismissUndo = { player.dismissUndo() }
        real.onClearUpcoming = { [weak self, player] in if self?.remote == nil { player.clearUpcoming() } }
        real.sleepMenu = { [weak self, player] in self?.remote == nil ? player.sleepMenu() : nil }
        real.onSleep = { [weak self, player] in if self?.remote == nil { player.setSleepTimer($0) } }
        real.monoNow = { player.monoNow() }
    }

    /// The connect model while a device is mirrored.
    private var remote: ConnectModel? {
        guard let connect, connect.remote?.song != nil else { return nil }
        return connect
    }

    /// Runs the player's loops and the sync with `now`. Returns when cancelled. The position clock is `clock()`.
    func run() async {
        async let own: Void = player.observe()
        async let sync: Void = follow()
        // The connect loop runs in the session (`MusicSession.run`).
        _ = await (own, sync)
    }

    /// Re-applies `now` whenever it (or a tint the feeder found) changes. Re-armed before each read, so no
    /// change is lost between the read and the next wait.
    private func follow() async {
        let (wake, ring) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
        func arm() {
            withObservationTracking { apply() } onChange: { ring.yield() }
        }
        arm()
        for await _ in wake { arm() }
    }

    private func apply() {
        if let connect, let mirrored = connect.remote, let song = mirrored.song {
            applyRemote(mirrored, song: song, position: connect.remotePosition())
            return
        }
        // Sonos: the player keeps the real song and position (they come from the speaker); only the label says where it plays.
        let sonos = connect?.sonosName.map { MirroredDevice(label: $0, icon: "speaker.wave.2") }
        if real.device != sonos { real.device = sonos }
        let now = player.now
        // Navidrome: the queue goes to the server when the music stops here (another device can pick it up).
        if wasPlaying, !now.playing, connect?.output.control == .sharedQueue { connect?.saveQueue() }
        wasPlaying = now.playing
        guard now.trackId != nil else {
            if source != nil { source = nil }
            dismissedTrack = nil
            return
        }
        // After a swipe-away the pill stays gone until something plays again (the same song started anew, or another one).
        if let gone = dismissedTrack {
            if now.playing || now.trackId != gone { dismissedTrack = nil } else {
                if source != nil { source = nil }
                return
            }
        }
        let fresh = source == nil
        let newSong = real.id != (now.trackId ?? "")
        real.id = now.trackId ?? ""
        #if DEBUG
        real.title = WorstCase.text(now.title)
        real.artist = WorstCase.text(now.artist ?? "")
        #else
        real.title = now.title
        real.artist = now.artist ?? ""
        #endif
        real.isPlaying = now.playing
        real.isFavorite = now.favourite
        real.shuffle = now.shuffle
        real.repeatMode = switch now.repeat { case .off: .off; case .all: .all; case .one: .one }
        real.duration = now.duration ?? 0
        real.step = Int(now.step ?? 0)
        if !real.scrubbing { real.position = player.position() }
        let lyrics = player.lyrics
        if real.lyrics != lyrics { real.lyrics = lyrics }
        let queue = player.queue
        if real.queue != queue { real.queue = queue }
        let sleep = player.sleep
        if real.sleep != sleep { real.sleep = sleep }

        let address = (now.cover?.px1000 ?? now.cover?.px600 ?? now.cover?.px300).flatMap(URL.init(string:))
        CoverTintFeeder.shared.expect(address, key: now.tintKey)
        let tint = now.tint ?? CoverTintFeeder.shared.tint(for: now.tintKey)
        let tints = tint.map { SheetTints.player(hue: $0.hue, chroma: $0.chroma, mini: SheetRGB(rgb: $0.mini)) }
            ?? Self.neutral
        if real.tints != tints { real.tints = tints }
        if address != coverKey { loadCover(address, newSong: newSong) }
        if fresh { source = real }
    }

    /// Another device plays: its song, state and position (from the core's anchor) in the same surface.
    private func applyRemote(_ mirrored: RemotePart, song: RemoteSong, position: Double) {
        let fresh = source == nil
        let newSong = real.id != song.trackId
        let device = MirroredDevice(label: mirrored.device, icon: Self.icon(of: mirrored.kind))
        if real.device != device { real.device = device }
        real.id = song.trackId
        real.title = song.title
        real.artist = song.artist ?? ""
        real.isPlaying = mirrored.phase == .playing
        real.isFavorite = song.favourite
        real.shuffle = mirrored.shuffle
        real.repeatMode = switch mirrored.repeat { case .off: .off; case .all: .all; case .one: .one }
        real.duration = song.duration ?? 0
        real.step = 0
        if !real.scrubbing { real.position = position }
        // The other device's song has no lyrics, queue or sleep timer here (the core sends no queue rows it could
        // play); this iPhone's own would show and act on the wrong music.
        let none = LyricsPart(trackId: nil, state: .missing, lines: [], current: nil)
        if real.lyrics != none { real.lyrics = none }
        let noQueue = QueuePart(rows: [], current: nil, repeat: mirrored.repeat, shuffle: mirrored.shuffle, undoTitle: nil)
        if real.queue != noQueue { real.queue = noQueue }
        let noSleep = SleepPart(choice: .off, endsAt: nil, fading: false)
        if real.sleep != noSleep { real.sleep = noSleep }

        let address = (song.cover?.px1000 ?? song.cover?.px600 ?? song.cover?.px300).flatMap(URL.init(string:))
        let key = (song.cover?.px300 ?? song.cover?.px600 ?? song.cover?.px1000)
        CoverTintFeeder.shared.expect(address, key: key)
        let tint = CoverTintFeeder.shared.tint(for: key)
        let tints = tint.map { SheetTints.player(hue: $0.hue, chroma: $0.chroma, mini: SheetRGB(rgb: $0.mini)) }
            ?? Self.neutral
        if real.tints != tints { real.tints = tints }
        if address != coverKey { loadCover(address, newSong: newSong) }
        if fresh { source = real }
    }

    private static func icon(of kind: DeviceKind) -> String {
        switch kind {
        case .phone: "iphone"
        case .tablet: "ipad"
        case .tv: "tv"
        case .computer, .unknown: "display"
        }
    }

    /// What a new cover address does to the shown picture, in the same pass that set the song's id: a picture in memory
    /// shows at once; a new song without one shows no cover until it is loaded (never the old song's cover under the
    /// new id, which the carousel would slide in and then swap); the same song keeps its picture until the new one is there.
    enum CoverStep: Equatable {
        case show(CGImage)
        case clear
        case keep
    }

    static func coverStep(address: URL?, inMemory: CGImage?, newSong: Bool) -> CoverStep {
        guard address != nil else { return .clear }
        if let inMemory { return .show(inMemory) }
        return newSong ? .clear : .keep
    }

    private func loadCover(_ address: URL?, newSong: Bool) {
        coverKey = address
        coverTask?.cancel()
        let step = Self.coverStep(address: address, inMemory: address.flatMap(ImageCache.shared.cachedCGImage), newSong: newSong)
        switch step {
        case .clear: real.cover = nil
        case .keep: break
        case .show(let bitmap):
            let picture = UIImage(cgImage: bitmap, scale: 1, orientation: .up)
            real.cover = picture
            coverTask = Task { [weak self] in
                await CoverWash.prepare(picture)
                if let self, self.coverKey == address { self.real.washRevision += 1 }
            }
            return
        }
        guard let address else { return }
        coverTask = Task { [weak self] in
            // The picture memory fetches and decodes; its hook hands the thumbnail to the tint feeder.
            guard let bitmap = await ImageCache.shared.loadCGImage(address), !Task.isCancelled else { return }
            // Ready to draw before it reaches the main thread (the picture is decoded by the cache; this converts it to
            // the display format in a background task), so the first draw of the cover costs the commit nothing.
            let raw = UIImage(cgImage: bitmap, scale: 1, orientation: .up)
            let picture = await raw.byPreparingForDisplay() ?? raw
            guard let self, self.coverKey == address else { return }
            self.real.cover = picture
            // The blurred cover for the sheet's ground, made off the main thread before anyone opens the sheet.
            await CoverWash.prepare(picture)
            if self.coverKey == address { self.real.washRevision += 1 }
        }
    }

    /// The position while the sound runs, from the core's anchor; ten times a second is enough for a 2 pt line.
    /// Only the open sheet shows the position, so the root runs this only while the sheet stands and the scene is
    /// active (`MusicRoot`), and cancels it otherwise: no wake-ups or core calls in the background or with the sheet shut.
    func clock() async {
        while !Task.isCancelled {
            if source != nil, real.isPlaying, !real.scrubbing {
                real.position = connect?.remote != nil ? (connect?.remotePosition() ?? real.position) : player.position()
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
    }
}

extension SheetRGB {
    /// From the core's tint bytes.
    init(rgb: Rgb) {
        self.init(red: Double(rgb.r) / 255, green: Double(rgb.g) / 255, blue: Double(rgb.b) / 255)
    }
}
