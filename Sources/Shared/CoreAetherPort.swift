import CoreGraphics
import Foundation
import JellyfinKit
import SwiftUI
import SwiftlyCore

/// **Aether as the core's engine** (`PlayerEnginePort`, driven by `PlayerEngineDriver`).
///
/// A thin translator: the core's commands go to ``AetherPlayerEngine`` (the same engine, the same
/// load options, tracks and subtitle drawing the screens always had); what the engine learns comes
/// back as `PlayerEngineEvent`s (``AetherPlayerEngine/events``). Nothing is decided here: the title's
/// tracks, resume position, reports and retries are the core's (`PlayerVm`).
///
/// PiP, AirPlay and Now Playing stay with the screen and `PlaybackHub`: PiP commands arrive here
/// (`pip`), the system's answers leave as `pipPossible` / `pipActive` / `pipRestoreUi`.
@MainActor
final class CoreAetherPort: PlayerEnginePort {
    private weak var host: VLCPlayerView?
    private var request: EngineRequest
    private var emit: (@MainActor (PlayerEngineEvent) -> Void)?
    private var engine: AetherPlayerEngine?
    private var openedURL: URL?

    // What the engine gets as soon as it exists (the core may send these before the first load).
    private var tempo: Float = 1
    private var volume: UInt8?
    private var picture = PlayerPictureMode.original
    private var audioDelay = Delay.null
    private var subtitleDelay = Delay.null

    /// `request`: the server's description of the file (its streams are the track lists) and the
    /// external subtitle files. For a downloaded file without a description, pass an empty source.
    init(host: VLCPlayerView, request: EngineRequest) {
        self.host = host
        self.request = request
    }

    /// The next title of the same screen: its description, before `PlayerModel.loadTitle`.
    func update(request: EngineRequest) { self.request = request }

    // MARK: PlayerEnginePort

    func attach(_ emit: @escaping @MainActor (PlayerEngineEvent) -> Void) { self.emit = emit }

    /// What the engine reports, also to the screen facade (`CorePlaybackBackend`): it feeds the old callbacks
    /// (`runsReported`, `startErrorReported`) from the same events the core gets.
    var tap: (@MainActor (PlayerEngineEvent) -> Void)?

    private var soundKept: (@MainActor (_ playing: Int, _ listed: [Int]) -> Void)?

    /// The engine while a title is loaded (`nil` before the first `load` ran): the screens read position, picture
    /// and tracks from it directly, as they always did.
    var current: AetherPlayerEngine? { engine }

    /// The live session's picture signal (all platforms): the engine's first frame ends the session's "waiting for the
    /// picture" phase. The live port has no `PlayerVm`, so its `tap` is free for this.
    func feedLiveSession(_ vm: LiveTvVm, driver: PlayerEngineDriver) {
        // The engine's events (first frame, clock, load failure) must reach the live player's core model: without this
        // link its `picture_shown` stays false, the session's picture deadline retunes a channel that plays, and an
        // engine error (HTTP 404) is never seen. The VOD backend does the same in `CorePlaybackBackend`.
        let player = vm.player()
        // Strong on purpose: `player` is a local wrapper nobody else holds, so a weak capture died when this
        // function returned and every engine event was dropped (no first frame ever reached the core).
        driver.connect { event in player.engineEvent(event: event) }
        tap = { event in
            if case .firstFrame = event { vm.sendSession(intent: .firstFrame) }
        }
        // The menu marks the core's choice, so a sound the engine did not take is taken back there. The menu counts as the
        // server does, the engine in its own numbers: the same place in both lists, else the same number.
        soundKept = { playing, listed in
            let rows = player.tracks().audio.map(\.index)
            let place = rows.count == listed.count ? listed.firstIndex(of: playing) : nil
            guard let row = place.map({ rows[$0] }) ?? rows.first(where: { $0 == Int64(playing) }) else { return }
            player.send(intent: .selectAudio(index: row))
        }
    }

    private func deliver(_ event: PlayerEngineEvent) {
        tap?(event)
        emit?(event)
    }

    #if DEBUG
    /// For the running-app matrix (`LiveRun` scenario `exit`): `count` clock events at the engine's own position, delivered
    /// like the engine's own (tap, driver, core). About 3 events a second arrive in a real film, so 5 000 are 28 minutes of watching.
    func debugClockBurst(_ count: Int) {
        let at = engine?.position ?? 0
        for _ in 0..<count { deliver(.clock(position: at, sourceTime: at)) }
    }
    #endif

    func load(_ load: PlayerLoad) {
        guard let host, let url = URL(string: load.url) else {
            deliver(.loadFailed(attempt: 1, message: "Adresse ungültig", kind: nil))
            return
        }
        // The same address again (a retry) keeps the engine, so its attempt counter and the core's
        // stay level; a new title gets a new engine, as before.
        if engine == nil || openedURL != url {
            engine?.stop(resetDisplay: false)
            engine = nil
            let audio = load.audioServerIndex.map(Int.init)
                ?? request.source.defaultAudioStreamIndex
                ?? (request.source.mediaStreams ?? []).first(where: { $0.type == "Audio" })?.index
            do {
                let made = try AetherPlayerEngine(
                    host: host, request: request, url: url, audioIndex: audio,
                    subtitleIndex: Int(load.subtitleServerIndex), live: load.live != nil)
                made.events = { [weak self] event in self?.deliver(event) }
                made.givenUp = { [weak self] in self?.givenUp?() == true }
                made.soundKept = { [weak self] playing, listed in self?.soundKept?(playing, listed) }
                made.subtitleDelay = subtitleDelay
                made.audioDelay = audioDelay
                made.picture(picture)
                if let volume { made.volume(Int(volume)) }
                if tempo != 1 { made.tempo = tempo }
                engine = made
                openedURL = url
            } catch {
                deliver(.loadFailed(attempt: 1, message: "Aether: \(error.localizedDescription)", kind: nil))
                return
            }
        }
        engine?.liveProfile = load.live
        told.play()
        engine?.load(start: load.start ?? 0)
    }

    /// Whether the core's error page stands (`AetherPlayerEngine.givenUp`); a channel has its own way back.
    var givenUp: (@MainActor () -> Bool)?

    /// Whether the title is to play or to rest: the last word that came through the core.
    var told = PlayerTold()

    func play() { told.play(); engine?.resume() }
    func pause() { told.pause(at: Date().timeIntervalSince1970); engine?.pause() }
    // lint-allow: engine-move this is the engine port itself, driven by the core's commands
    func seek(_ seconds: Double) { engine?.move(to: seconds) }

    func setRate(_ tempo: Float) {
        self.tempo = tempo
        engine?.tempo = tempo
    }

    func setVolume(_ percent: UInt8) {
        volume = percent
        engine?.volume(Int(percent))
    }

    /// The subtitle delay is an engine command now; the picture of the cues is drawn here.
    func setSubtitleDelay(milliseconds: Int32) {
        subtitleDelay = Delay(milliseconds: Int(milliseconds))
        engine?.subtitleDelay = subtitleDelay
    }

    func setAudioDelay(milliseconds: Int32) {
        audioDelay = Delay(milliseconds: Int(milliseconds))
        engine?.audioDelay = audioDelay
    }

    func selectAudio(_ serverIndex: Int32) { engine?.switchAudio(to: Int(serverIndex)) }

    func selectSubtitle(_ serverIndex: Int32) {
        // The driver answered already; an engine that cannot show the track keeps the subtitles off
        // and says which tracks play with the next `tracks` event.
        // An external subtitle file arrives under the core's own number (`CoreTrackIDs`); the engine takes the server's.
        let index = engine?.serverIndex(forCoreTrackID: Int(serverIndex)) ?? Int(serverIndex)
        if engine?.selectSubtitle(index) == false { engine?.emitTracks() }
    }

    func setFill(_ on: Bool) { setPicture(on ? .fill : .original) }

    func setPicture(_ mode: PlayerPictureMode) {
        picture = mode
        engine?.picture(mode)
    }

    func place(_ rect: PlayerRect) {
        engine?.place(in: CGRect(x: rect.x, y: rect.y, width: rect.width, height: rect.height))
    }

    func subtitleLiftChanged(spring: Spring?) { engine?.subtitleLiftChanged(spring: spring) }

    func stop(resetDisplay: Bool) {
        engine?.stop(resetDisplay: resetDisplay)
        engine = nil
        openedURL = nil
    }

    func pip(_ command: PlayerPip) {
        #if os(iOS) || os(macOS)
        switch command {
        case .start: engine?.startPiP()
        case .stop: engine?.stopPiP()
        case .refresh: engine?.refreshPiP()
        }
        #endif
    }
}
