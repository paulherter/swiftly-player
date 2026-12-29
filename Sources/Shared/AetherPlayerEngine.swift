import AVFoundation
import AVKit
import Combine
import CoreMedia
import JellyfinKit
import SwiftUI
import SwiftlyAether
import SwiftlyCore
import SwiftlyDesign
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// **AetherEngine behind the player surface's facade**, the only engine.
///
/// FFmpeg takes the file apart and the system decoders show it (Dolby Vision, HDR, display
/// matching). It reads the unchanged file (Direct Play, never a transcode) with the address the
/// app already has (also a file on the device); the Jellyfin key is in that address, own headers go
/// along in the load options.
///
/// The screens and the controls talk to ``PlaybackBackend``; this class only translates. The
/// tracks are the server's streams (`request.source`); FFmpeg's stream index and the server's
/// `Index` are the same number for the file's own tracks, which is checked against the engine's
/// own list before a track is selected. Text and picture subtitles are drawn by the app
/// (``SubtitleOverlay``, the saved look).
///
/// Failures are not handled here: the host shows them (``VLCPlayerView/avFailed(_:)``).
@MainActor
final class AetherPlayerEngine: NSObject, PlaybackBackend {
    let label = "Aether"

    private(set) var request: EngineRequest
    let overlay = SubtitleOverlay()
    /// The engine was loaded with raw ASS event lines (the switch was on then); the switch can change while playing.
    private var markupPreserved = false
    private var styleSheetCache: (header: String, sheet: ASSStyleSheet?)?
    private let engine: AetherEngine
    private let surface = AetherPlayerView()
    #if !canImport(UIKit)
    private var overlayHost: SubtitleHostView?
    #endif
    private weak var host: VLCPlayerView?
    private let url: URL
    private let headers: [String: String]
    /// The way asked for while the engine is made, for the first opening; every later one asks anew.
    private var firstWay: Task<StreamWay, Never>?
    /// For a server with own headers: the engine opens an address on 127.0.0.1 and never gets the headers; the forwarder
    /// fetches the stream with them. Ends with this engine. Made with the first address that needs it (``playerWay(_:_:)``).
    private var forwarder: JellyfinKit.StreamForwarder?
    /// **Off until it is measured on devices** (start, seeking, Live TV, HDR, AirPlay). Off, the engine gets address and
    /// headers as ever; so it does without own headers, unless ``forwardsSignIns`` says otherwise.
    private static let forwardsStreams: Bool = {
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyStreamForwarder") { return true }
        #endif
        return forwardsSignIns
    }()
    /// The same for every address that carries a sign-in, on a server without own headers too: a redirect while the title
    /// plays is then followed by the app's rule. **Off, and a decision of its own:** a local service for everybody.
    private static let forwardsSignIns: Bool = {
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyStreamForwarderSignIns") { return true }
        #endif
        return false
    }()
    private let runtime: Double
    /// A built download (one audio track picked) has no duration in its header: the second try declares the stored runtime.
    private var declaresRuntime = false

    private(set) var audioIndex: Int?
    private(set) var subtitleIndex = -1
    /// What was last handed to the engine, so a track list that publishes again does not
    /// select the same track twice.
    private var audioApplied: Int?
    private var subtitleApplied: Int?
    /// The server's number of an external subtitle file -> the engine's track id for it
    /// (`externalSubtitleTrackIDBase` + position in the list handed over at load).
    private var externalTrackIDs: [Int: Int] = [:]
    private var tracksChecked = false

    /// **The core's engine events** (`CoreAetherPort` sets it). With a receiver the engine reports
    /// what it learns as `PlayerEngineEvent`s and does not call the old facade (`host.av...`); without
    /// one it behaves as before.
    var events: (@MainActor (SwiftlyCore.PlayerEngineEvent) -> Void)?
    private func emit(_ event: SwiftlyCore.PlayerEngineEvent) { events?(event) }
    private var lastClockEvent = Date.distantPast
    private var loadReported = 0

    private var bag = Set<AnyCancellable>()
    private var loadTask: Task<Void, Never>?
    private var sentry: Task<Void, Never>?
    /// The core's count of loads (one per `load` it ordered); its events carry this number.
    private var attempt = 0
    /// Every opening of the address, also the one for another sound of a channel (`openForSound`), which the core does not count.
    private var opening = 0
    /// The core heard of the first picture of its load.
    private var firstFrameReported = false
    /// A running channel is being opened anew for another sound: whether it plays afterwards (a pause pressed meanwhile counts).
    private var soundSwapPlays: Bool?
    /// A sound picked while the channel was paused: it is fetched with the next Play.
    private var soundWaits = false
    /// The engine did not take the picked sound of a channel: the engine's number of the one that plays, and how many it lists.
    var soundKept: (@MainActor (_ playing: Int, _ listed: [Int]) -> Void)?
    #if DEBUG
    /// Tests only: the engine is opened without the wish, as if it could not play that sound.
    var refusesSounds = false
    #endif

    /// The start position or an outstanding seek; shown instead of the engine's clock until the
    /// seek has landed.
    private(set) var seekTarget: Double?
    /// Which jump is the running one: a replaced one must not land for it (`SeekTurns`).
    private var seekTurns = SeekTurns()
    /// The lead (seconds) of the last "Puffer" line while paused; the next line follows a growth of 2 s.
    private var loggedPausedLead = 0.0
    private var lastPosition: Double = 0
    /// Media-clock heartbeat for the real-server gate (`Werkzeuge/live-real-play.sh`): one log row per 10 s of media time.
    private var lastBeat = -1
    private var ended = false
    private(set) var pictureShown = false
    /// Picture in Picture shows the title.
    var inSmallWindow: Bool { engine.pictureInPictureActive }
    /// The core gave the stream up and its error page stands: only a new load brings the film back.
    var givenUp: (@MainActor () -> Bool)?
    /// The engine's session stands: `load` returned or the first picture is there. Until then a subtitle track inside the file
    /// is not handed over (`checkTracks`).
    private var sessionReady = false
    private var stopped = false
    private var running = false
    private var tempoValue: Float = 1
    /// The picture format; `fillOn` is the one the display layer itself does (`resizeAspectFill`).
    private var pictureMode = PlayerPictureMode.original
    private var fillOn: Bool { pictureMode == .fill }
    /// The burnt-in bars of this title, read once when the zoom is first asked for; `nil` until then.
    private var bars: LetterboxBars?
    private var barsTask: Task<Void, Never>?
    #if canImport(UIKit)
    /// The app came back to the front: a video pipeline the engine released in the background is rebuilt (see `restoreAfterBackground`).
    private var foregroundObserver: NSObjectProtocol?
    /// The rebuild after the background as one state (idle, or running and how it ends); a press of Play during the rebuild
    /// is kept in it, and a second request does not start another rebuild.
    private var restore = ForegroundRestore()
    /// Whether the pipeline can still be trusted after the background, and the one automatic rebuild after a failure.
    /// The engine's own flag misses a producer that iOS closed under a paused title (a long background, also with Picture in Picture).
    private var health = PipelineHealth()
    /// The pause the app puts on a playing title when it leaves the foreground (iOS only), and its end on the return.
    /// The decision lives in the core (`swiftly_vm::lifecycle_gate`): this class only forwards events and does what the
    /// answer says. Locked or away too long: stays paused; a press cancels it. Time is the wall clock (counts sleep).
    private let lifecycle = AppLifecycle()
    private var backgroundObserver: NSObjectProtocol?
    private var inactiveObserver: NSObjectProtocol?
    #endif

    var subtitleDelay = Delay.null {
        didSet {
            refreshSubtitle()
            // The Picture in Picture window draws the cues into the frames itself; it must use the same delay.
            engine.setSoftwareSubtitleDelay(Double(subtitleDelay.milliseconds) / 1000)
        }
    }
    var audioDelay = Delay.null {
        didSet { if audioDelay != oldValue { engine.setAudioDelay(Double(audioDelay.milliseconds) / 1000) } }
    }

    #if os(iOS) || os(macOS)
    private var pip: AVPictureInPictureController?
    private var pipWatch: NSKeyValueObservation?
    /// Identity of the layer the controller was built for; a reload gives the engine a new one.
    private var pipSource: ObjectIdentifier?
    #endif

    /// - Throws: if the engine cannot be created (the host shows the start error then).
    init(host: VLCPlayerView, request: EngineRequest, url: URL, audioIndex: Int?,
         subtitleIndex: Int, live: Bool = false) throws {
        self.host = host
        self.request = request
        self.url = url
        self.audioIndex = audioIndex
        self.subtitleIndex = subtitleIndex
        runtime = request.source.runtimeSeconds ?? 0
        headers = Self.ownHeaders(url)
        firstWay = Self.way(url, headers, converted: request.transcoded, live: live)
        engine = try AetherEngine()
        // The engine's own lines (open, probe, route, errors) go into the app log: without them a
        // load that hangs shows nothing.
        EngineLog.handler = { line in AppLog.writeOut("[AetherEngine] \(line)") }
        super.init()
        if Self.silent { engine.volume = 0 }
        #if canImport(UIKit)
        // iOS needs the category before the first sound; tvOS negotiates its route itself
        // (the engine documents that it must not activate the session there).
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback, mode: .moviePlayback)
        try? session.setActive(true)
        #endif
        host.insertSubview(surface, at: 0)
        #else
        host.addSubview(surface, positioned: .below, relativeTo: nil)
        #endif
        #if canImport(UIKit)
        // iOS: the player screen may carry the subtitles above the controls' dim (`SubtitleAboveScrim`); a reload's new engine
        // goes there too, else into the surface's own layer.
        ((host.subtitleCarrier ?? host.layer) as CALayer?)?.addSublayer(overlay.layer)
        #else
        // **On the Mac the overlay is a subview above the surface, not a loose sublayer.** The surface is a layer-backed
        // `NSView` whose black backing layer AppKit appends to the host's sublayers when it syncs, which can be after
        // the overlay layer was added: then the surface covered every subtitle (reported: "no subtitles on the Mac, for
        // every title"). The order of subviews is the order AppKit keeps its layers in.
        let hosting = SubtitleHostView(hosting: overlay.layer)
        host.addSubview(hosting, positioned: .above, relativeTo: surface)
        overlayHost = hosting
        #endif
        place(in: host.bounds)
        engine.bind(view: surface)
        #if os(iOS)
        // The player screen paints the ground behind the picture (black, or the artwork backdrop in portrait).
        surface.backgroundColor = .clear
        surface.isOpaque = false
        #endif
        watch()
        #if canImport(UIKit)
        foregroundObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.becameActive() }
        }
        #if os(tvOS)
        backgroundObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, !self.stopped else { return }
                self.health.enteredBackground(at: Date(), playing: self.engine.state == .playing, pictureInPicture: false, externalPlayback: false)
            }
        }
        #endif
        #if os(iOS)
        backgroundObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.enteredBackground() }
        }
        inactiveObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                // Notification Center, Control Center, a system alert: the app is only inactive. Nothing is paused, nothing rebuilt.
                guard let self, self.lifecycle.becameInactive() == .nothing else { return }
                AppLog.writeOut("[Lebenslage] inaktiv · nichts angefasst · Engine \(self.engine.state) · PiP \(self.engine.pictureInPictureActive)")
            }
        }
        #endif
        #endif
    }

    #if canImport(UIKit)
    #if os(iOS)
    /// The app entered the background. A playing title is paused here (the system would stop its picture anyway), except
    /// while Picture in Picture or AirPlay carry it. What this pauses is played again by `becameActive`.
    private func enteredBackground() {
        guard !stopped else { return }
        let route = AVAudioSession.sharedInstance().currentRoute.outputs.contains { $0.portType == .airPlay }
        // `running` is the core-side report: the muted frame step of a paused seek sets engine.state to playing, never this.
        let action = lifecycle.enteredBackground(playing: running && nudge == nil, locked: !UIApplication.shared.isProtectedDataAvailable,
                                                 keptAlive: engine.pictureInPictureActive || route, now: lifecycleWallNow())
        health.enteredBackground(at: Date(), playing: engine.state == .playing,
                                 pictureInPicture: engine.pictureInPictureActive, externalPlayback: route)
        AppLog.writeOut("[Lebenslage] Hintergrund · Engine \(engine.state) · PiP \(engine.pictureInPictureActive) · AirPlay \(route) → \(action)")
        if action == .pause {
            if soundSwapPlays != nil { soundSwapPlays = false }
            engine.pause()
        }
    }
    #endif

    /// Whether the engine sits in its error state.
    private var engineFailed: Bool { if case .error = engine.state { return true } else { return false } }

    /// The pipeline must be rebuilt before it can play: the engine says so, a long background left it stale, or it failed.
    private var needsRebuild: Bool {
        PipelineHealth.needsRebuild(engineFlag: engine.needsForegroundVideoRestore, stale: health.stale, errored: engineFailed || failureReported)
    }

    /// The app is active again: play what the app paused itself on leaving, else rebuild a released pipeline paused.
    /// A title that was only inactive (Notification Center) never reaches the rebuild: the engine did not release anything,
    /// and `restoreAfterBackground` asks the engine's own flag first.
    private func becameActive() {
        let action = lifecycle.returned(now: lifecycleWallNow())
        health.returned(at: Date())
        AppLog.writeOut("[Lebenslage] aktiv · Engine \(engine.state) · PiP \(engine.pictureInPictureActive) · Wiederaufnahme \(action) · Neuaufbau nötig \(needsRebuild) (Engine \(engine.needsForegroundVideoRestore) · veraltet \(health.stale))")
        if case .play(let jumpBack) = action {
            if jumpBack > 0 { move(to: max(0, lastPosition - jumpBack)) }
            resume()
        } else {
            restoreAfterBackground(thenPlay: false)
        }
    }

    /// **Back from the background: rebuild the picture the engine let go of.**
    ///
    /// A paused title that stays in the background longer than the engine's grace window (15 s; always on tvOS) has its
    /// video pipeline released so the decoder does not ride the suspension; the engine keeps the source and the position
    /// and says so through `needsForegroundVideoRestore`: "a foreground host must rebuild before sending play()". Nobody did.
    /// The engine then showed a black picture, and Play went to a session that was not there until the app was restarted.
    /// Here the rebuild runs once the app is active again (or at the Play press, whichever comes first), at the same
    /// position, and the title comes back paused unless the press asked for play.
    func restoreAfterBackground(thenPlay: Bool, force: Bool = false) {
        guard !stopped else { return }
        // A stream the core gave up: its clock may have run on without a picture, a rebuild would stand paused at that place
        // and take the place of the new load.
        if !thenPlay, givenUp?() == true { return }
        // Picture in Picture keeps the picture; it is not rebuilt under the window (a rebuild there showed grey). A stale or
        // failed pipeline waits for the Play press (which rebuilds first) or the end of the window.
        #if os(iOS)
        if engine.pictureInPictureActive && !thenPlay && !force { return }
        #endif
        #if DEBUG
        // The live run compares with and without the rebuild (`Werkzeuge/live-lauf.py --scenario background --arg=-SwiftlyLiveNoRestore`).
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveNoRestore") {
            AppLog.writeOut("[Lebenslage] Bild zurück ausgeschaltet (-SwiftlyLiveNoRestore): Engine verlangt Neuaufbau, keiner läuft")
            return
        }
        #endif
        // Asked of the state first: the engine clears its flag when the rebuild begins, so a Play press that comes during the
        // rebuild would see "nothing to do" there and be lost (the rebuild then ended in pause).
        guard restore.ask(engineNeedsRestore: needsRebuild, thenPlay: thenPlay) == .start else { return }
        let began = Date()
        let position = lastPosition
        AppLog.writeOut("[Lebenslage] Bild zurück: Pipeline neu aufbauen ab \(Int(position)) s (Engine \(engine.needsForegroundVideoRestore) · veraltet \(health.stale) · Fehler \(engineFailed || failureReported))")
        health.rebuilt(at: position)
        let mine = opening
        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                // The rebuild starts on the mount flag, which is "play": without a word from us the title would run for a blink
                // (and the core would report "resumed", then "paused"). A pause that arrives while the rebuild runs is the
                // transport it comes back in, so it is asked for as soon as the rebuild has begun.
                let rebuild = Task { @MainActor in try await self.engine.reloadAtCurrentPosition() }
                await Task.yield()
                if self.opening == mine, !self.restore.playsAfter { self.engine.pause() }
                try await rebuild.value
                guard self.opening == mine else { return }
                // The engine's reload returns quietly when it has nothing to reopen (a torn-down session): that is not a rebuild.
                if case .error = self.engine.state { throw RebuildError.stillFailed }
                if case .idle = self.engine.state { throw RebuildError.stillFailed }
                self.failureReported = false
                // What was asked while the rebuild ran decides how it ends (a Play press during it plays).
                if self.restore.finished() { self.engine.play() } else { self.engine.pause() }
                AppLog.writeOut("[Lebenslage] Bild zurück nach \(Int(Date().timeIntervalSince(began) * 1000)) ms · Zustand \(self.engine.state)")
            } catch is CancellationError {
                if self.opening == mine { self.restore.finished() }
            } catch {
                guard self.opening == mine else { return }
                // The engine's reload could not bring it back: load the title anew at the same position (our own full load).
                self.restore.finished()
                AppLog.writeOut("[Lebenslage] Bild zurück gescheitert: \(error) · lade neu ab \(Int(position)) s")
                self.failureReported = false
                self.reload(at: position)
            }
        }
    }
    private enum RebuildError: Error { case stillFailed }

    /// An error arrived after the title was loaded: one automatic rebuild at the current position (a new producer) before
    /// anyone hears of it. Returns whether that took over. A failure of the rebuild itself is not rebuilt again.
    private func recoverFromError(_ message: String) -> Bool {
        guard !stopped, !ended, durationSeconds > 0 else { return false }
        if restore.isRestoring { return true }   // the running rebuild decides how it ends
        guard health.errorArrived() else { return false }
        AppLog.writeOut("[Lebenslage] Fehler nach dem Laden (\(message)) · ein Neuaufbau ab \(Int(lastPosition)) s, bevor jemand es sieht")
        restoreAfterBackground(thenPlay: running || lifecycle.appPaused(), force: true)
        return restore.isRestoring
    }

    #if os(iOS) && DEBUG
    /// Live run only: the producer iOS closes under a paused title in the background cannot be closed from outside in the
    /// simulator; this leaves the glue in the state the device log shows (stale pipeline, the engine's failure on the next Play).
    /// `silent`: only the stale pipeline and the reported failure remain (what the screen is left with when nothing rebuilt
    /// on the return), so the next Play must rebuild; otherwise the failure arrives as an engine error (the automatic rebuild).
    func debugForceProducerTeardown(silent: Bool) {
        AppLog.writeOut("[Lebenslage] TEST: Erzeuger erzwungen abgebaut (still \(silent))")
        health.markStale()
        if silent { failureReported = true } else { stateSwitched(.error("forced producer teardown (NSURLErrorDomain -1004)")) }
    }
    #endif
    #endif

    // MARK: Loading

    /// A live channel (`PlayerLoad.live`): the engine must know it at load, or it probes the master playlist as a film
    /// (`finite VOD requires EXT-X-ENDLIST`, 15 s lost) before it plays. Set by the port before `load`.
    var liveProfile: PlayerLive?

    /// Opens the address and starts at `start`.
    func load(start: Double) {
        guard !stopped else { return }
        attempt += 1
        firstFrameReported = false
        soundSwapPlays = nil
        open(start: start)
    }

    /// Another sound on a running channel. The engine reads a channel forwards only and ignores `selectAudioTrack` there, so the
    /// same address is opened once more with the wish; the core's load goes on under its number. Paused, it waits for Play.
    private func openForSound() {
        guard running || soundSwapPlays != nil else { soundWaits = true; return }
        AppLog.writeOut("[Aether] Sender neu öffnen für Ton \(audioIndex ?? -1)")
        soundSwapPlays = soundSwapPlays ?? true
        open(start: 0)
    }

    private static func ownHeaders(_ url: URL) -> [String: String] {
        Dictionary(OwnHeaders.of(url).map { ($0.name, $0.value) }, uniquingKeysWith: { _, last in last })
    }

    /// What the engine opens for `url`, and the headers it sends: with ``forwardsStreams`` an address of the forwarder and no
    /// headers where the server has own ones (with ``forwardsSignIns`` also where the address carries a sign-in), else `url`
    /// and `headers` as they are.
    private func playerWay(_ url: URL, _ headers: [String: String]) -> (address: URL, headers: [String: String]) {
        guard Self.forwardsStreams, !OwnHeaders.of(url).isEmpty || (Self.forwardsSignIns && AddressAccess.isIn(url))
        else { return (url, headers) }
        let forwarder = self.forwarder ?? JellyfinKit.StreamForwarder(signIns: Self.forwardsSignIns)
        self.forwarder = forwarder
        let address = forwarder.address(for: url)
        // It could not listen: as without it.
        return address == url ? (url, headers) : (address, [:])
    }

    private static func way(_ url: URL, _ headers: [String: String], converted: Bool, live: Bool) -> Task<StreamWay, Never> {
        Task.detached(priority: .userInitiated) { await StreamWay.find(url, headers: headers, converted: converted, live: live) }
    }

    private func open(start: Double) {
        opening += 1
        let mine = opening, reported = attempt
        #if canImport(UIKit)
        // A rebuild still under way is this opening's now: it must not pause the title when it ends.
        restore = ForegroundRestore()
        // Whatever a long rest left behind goes with the old pipeline.
        health.rebuilt(at: start)
        #endif
        let forSound = soundSwapPlays != nil
        soundWaits = false
        ended = false
        pictureShown = false
        sessionReady = false
        lastPosition = start
        tracksChecked = false
        audioApplied = nil
        subtitleApplied = nil
        failureReported = false
        // A jump still on its way belongs to the old load.
        _ = seekTurns.begin()
        seekTarget = start > 0.5 ? start : nil
        // A picture that would come out green is worse than a message (see the property). A transcode by the server
        // (the plan asked for one) has no Dolby Vision left, so it plays; the message stays for a server that cannot.
        #if !os(macOS)
        if request.source.isAV1DolbyVisionWithoutBaseLayer, !request.transcoded {
            failed(String(localized: "Dieses Video (Dolby Vision, Profil 10.0, AV1) zeigt dieses Gerät nicht richtig, und dein Server kann es nicht umrechnen. Wähle, wenn es sie gibt, eine andere Fassung."))
            return
        }
        #endif
        watchStart(mine)
        loadTask?.cancel()
        let asked = firstWay ?? Self.way(url, headers, converted: request.transcoded, live: liveProfile != nil)
        firstWay = nil
        loadTask = Task { @MainActor [weak self] in
            let began = Date()
            let way = await asked.value
            guard let self, !Task.isCancelled, !self.stopped, self.opening == mine else { return }
            if !self.url.isFileURL { AppLog.writeOut("[Aether] Weg \(way.elsewhere ? "anderer Server" : "eigener Server") · gewartet \(Int(Date().timeIntervalSince(began) * 1000)) ms") }
            var options = LoadOptions()
            let opens = self.playerWay(way.address, way.headers)
            options.httpHeaders = opens.headers
            options.applySwiftlyAudioPolicy()
            if let live = self.liveProfile {
                options.isLive = true
                options.dvrWindowSeconds = live.dvrSeconds > 0 ? Double(live.dvrSeconds) : nil
            }
            // The fonts of ASS subtitles are not used (the app draws its own look): do not read them.
            options.skipsContainerAttachments = true
            if forSound { options.audioDelaySeconds = Double(self.audioDelay.milliseconds) / 1000 }
            // "Use the file's subtitle style": the engine then hands ASS / SSA cues over as raw event lines
            // (tags intact) and the header with the styles, and the overlay draws what the file says.
            self.markupPreserved = self.overlay.keepsFileStyle
            options.preserveASSMarkup = self.markupPreserved
            // The buffer level ("Puffer" in the settings) is the engine's forward window: it fills it from the network
            // ahead of the playhead, a pause included, so a longer window is a longer lead after a pause.
            options.forwardBufferSegments = (self.host?.buffer ?? .normal).forwardBufferSegments
            if self.declaresRuntime, self.runtime > 0 { options.declaredDurationSeconds = self.runtime }
            #if os(iOS)
            // Picture in Picture on the native route: the window shows only the video, so the subtitles travel as the
            // engine's own WebVTT renditions (text tracks, bitmap tracks through its recognition) and are switched on
            // when the window opens (`pictureInPictureSubtitles`).
            options.prepareNativeSubtitles = true
            #endif
            // **External subtitle files** (next to the film on the server) are not in the container:
            // the engine only knows them when they are handed over at load. Without this they
            // never showed (reported from the beta: "no subtitles in any language").
            // On a server transcode (HLS) the container carries no text track at all: the server delivers it as a file
            // (`IsExternal` stays false), so every file handed over is loaded.
            let external = self.request.subtitleFiles.filter { file in
                (self.request.source.mediaStreams ?? []).contains {
                    $0.index == file.index && (self.request.transcoded ? $0.isDeliveredFile : $0.isExternal == true)
                }
            }
            self.externalTrackIDs = Dictionary(uniqueKeysWithValues: external.enumerated().map {
                ($0.element.index, AetherEngine.externalSubtitleTrackIDBase + $0.offset)
            })
            let tracks = external.map { file in
                let stream = (self.request.source.mediaStreams ?? []).first { $0.index == file.index }
                // The files stay with the own server also when the film does not.
                let opens = self.playerWay(file.address, way.elsewhere ? Self.ownHeaders(file.address) : [:])
                return ExternalSubtitleTrack(url: opens.address, name: stream?.displayTitle,
                                             language: stream?.language, isForced: stream?.isForced ?? false,
                                             httpHeaders: way.elsewhere ? opens.headers : nil,
                                             formatHint: file.address.pathExtension.isEmpty ? "srt" : nil)
            }
            // A file declared at load on a server transcode (HLS) becomes a WebVTT rendition of the server's stream, which
            // AVPlayer draws itself in the system's caption style (and our layer never shows). Registered after the load
            // the track is overlay-only: the engine decodes the file and the app draws the cues in its own look.
            let afterLoad = self.request.transcoded ? tracks : []
            options.externalSubtitles = self.request.transcoded ? [] : tracks
            // The wanted audio track goes in with the load: a selection afterwards reloads the session.
            var firstAudio: Int?
            if let want = self.audioIndex, forSound || (self.request.source.mediaStreams ?? [])
                .contains(where: { $0.type == "Audio" && $0.index == want }) {
                firstAudio = self.engineTrackID(forServerIndex: want)
                self.audioApplied = want
            }
            #if DEBUG
            if forSound, self.refusesSounds { firstAudio = nil }
            #endif
            #if os(tvOS)
            // The Match Content switch of the box; the engine drives the display mode itself.
            let window = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
                .flatMap(\.windows).first { $0.isKeyWindow }
            if let window { options.matchContentEnabled = window.avDisplayManager.isDisplayCriteriaMatchingEnabled }
            // **The engine is the only writer of the display criteria** (see `FrameTick`): it switches the output
            // before the item loads and holds play() until tvOS reports the switch done, so sound and picture start
            // together. With Swiftly's own switch off the engine writes nothing and still waits out a switch it finds running.
            options.displayCriteriaOwner = FrameTick.allowedInSwiftly ? .engine : .host
            #endif
            do {
                _ = try await self.engine.load(url: opens.address, startPosition: start > 0.5 ? start : nil,
                                               options: options,
                                               audioSourceStreamIndex: firstAudio.map(Int32.init))
                guard !Task.isCancelled, !self.stopped, self.opening == mine else { return }
                for track in afterLoad { self.engine.addExternalSubtitleTrack(track) }
                let plays = self.soundSwapPlays ?? true
                self.soundSwapPlays = nil
                if plays { self.engine.play() } else { self.engine.pause() }
                if self.tempoValue != 1 { self.engine.setRate(self.tempoValue) }
                self.engine.videoGravity = self.fillOn ? .resizeAspectFill : .resizeAspect
                self.seekTarget = nil
                AppLog.writeOut("[Aether] bereit · \(Int(self.durationSeconds)) s · "
                    + "\(self.engine.videoRoute.rawValue) · Ton \(self.engine.audioDelivery.rawValue)")
                self.reportLoaded(reported)
                self.sessionReady = true
                if forSound { self.settleSound() }
                self.checkTracks()
            } catch is CancellationError {
                // A newer load or a stop took over; that one reports.
            } catch {
                guard !self.stopped, self.opening == mine else { return }
                self.soundSwapPlays = nil
                if self.runtimeRetryDue(error.localizedDescription) {
                    AppLog.writeOut("[Aether] Datei ohne Laufzeit im Kopf: zweiter Versuch mit \(Int(self.runtime)) s")
                    self.declaresRuntime = true
                    self.load(start: start)
                    return
                }
                let kind = self.engine.errorInfo.map { " (\($0.kind.rawValue))" } ?? ""
                if self.events != nil {
                    self.emit(.loadFailed(attempt: UInt32(reported), message: "Laden: \(error.localizedDescription)\(kind)",
                                          kind: self.engine.errorInfo?.kind.rawValue))
                } else {
                    self.failed("Laden: \(error.localizedDescription)\(kind)")
                }
            }
        }
    }

    /// **No picture within 30 s counts as a failure**, like the AVPlayer path: the host then
    /// shows the start error.
    private func watchStart(_ mine: Int) {
        let reported = attempt
        sentry?.cancel()
        sentry = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(PlayerStartTimeout.seconds))
            guard !Task.isCancelled, let self, self.opening == mine, !self.stopped,
                  !self.pictureShown else { return }
            // The core had its picture already and ignores the watchdog then; a channel that stays dark is a lost one.
            if self.firstFrameReported { self.failed("kein Bild nach \(PlayerStartTimeout.seconds) s"); return }
            if self.events != nil { self.emit(.startWatchdog(attempt: UInt32(reported))); return }
            self.failed("kein Bild nach \(PlayerStartTimeout.seconds) s")
        }
    }

    private func watch() {
        engine.setSoftwareVideoFrameTimeObserver { [steppedFrame] frame in
            steppedFrame.note(frame.presentation.seconds)
        }
        engine.$state.sink { [weak self] state in
            self?.stateSwitched(state)
        }.store(in: &bag)
        engine.$hasFirstFrameReadyForDisplay.sink { [weak self] shown in
            guard let self, shown, !self.pictureShown, !self.stopped else { return }
            self.pictureShown = true
            self.sentry?.cancel()
            AppLog.writeOut("[Aether] erstes Bild")
            if !self.firstFrameReported {
                self.firstFrameReported = true
                self.emit(.firstFrame)
            }
            // **The first picture settles the start.** When the engine rebuilds itself for the
            // chosen audio track right after `load`, the original `load` call never reports back
            // (measured: no "bereit" line, the loading screen stayed until a seek). The picture is
            // proof enough that the start landed.
            if self.seekTarget != nil {
                self.seekTarget = nil
                self.engine.videoGravity = self.fillOn ? .resizeAspectFill : .resizeAspect
                if self.tempoValue != 1 { self.engine.setRate(self.tempoValue) }
                AppLog.writeOut("[Aether] Start gelandet · erstes Bild · \(Int(self.durationSeconds)) s · "
                    + "\(self.engine.videoRoute.rawValue) · Ton \(self.engine.audioDelivery.rawValue)")
                self.reportLoaded(self.attempt)
            }
            self.sessionReady = true
            self.checkTracks()
        }.store(in: &bag)
        engine.clock.$currentTime.sink { [weak self] seconds in
            guard let self, !self.stopped else { return }
            if seconds.isFinite, seconds >= 0, self.seekTarget == nil, !self.ended {
                self.lastPosition = seconds
                if Int(seconds) / 10 != self.lastBeat { self.lastBeat = Int(seconds) / 10; AppLog.writeOut("[Aether] Takt \(Int(seconds)) s") }
                #if canImport(UIKit)
                self.health.progressed(to: seconds)
                #endif
            }
            self.refreshSubtitle()
            // Four times a second is plenty: the core ticks on its own clock.
            if self.events != nil, Date().timeIntervalSince(self.lastClockEvent) >= 0.25 {
                self.lastClockEvent = Date()
                self.emitSupply(waiting: self.engine.isBuffering)
                self.emit(.clock(position: self.position, sourceTime: self.engine.clock.sourceTime))
            }
        }.store(in: &bag)
        // The engine stays "playing" while it waits for data; only this flag says so.
        engine.$isBuffering.removeDuplicates().dropFirst().sink { [weak self] waiting in
            guard let self, !self.stopped else { return }
            self.emitSupply(waiting: waiting)
        }.store(in: &bag)
        // The lead grows on while the title is paused (the window fills up to the level's limit): one line per growth.
        engine.clock.$bufferedPosition.sink { [weak self] buffered in
            guard let self, !self.stopped, buffered.isFinite else { return }
            guard self.engine.state == .paused else { self.loggedPausedLead = 0; return }
            let lead = buffered - self.engine.clock.currentTime
            guard lead >= self.loggedPausedLead + 2 else { return }
            self.loggedPausedLead = lead
            let level = self.host?.buffer ?? .normal
            AppLog.writeOut("[Puffer] pausiert · \(Int(lead)) s voraus · Stufe \(level.rawValue) "
                + "· Fenster \(level.forwardBufferSegments.map { "\($0) Segmente" } ?? "Standard")")
        }.store(in: &bag)
        engine.$audioTracks.sink { [weak self] _ in self?.checkTracks() }.store(in: &bag)
        engine.$subtitleTracks.sink { [weak self] _ in self?.checkTracks() }.store(in: &bag)
        // One turn later: a change is announced before `engine.subtitleCues` holds it, and the two calls below read it there.
        // While paused nothing asks again, so a line that arrived after a jump stayed away until playback ran on.
        engine.$subtitleCues.receive(on: DispatchQueue.main).sink { [weak self] cues in
            self?.chainEnds = Self.shownEnds(ids: cues.map(\.id), starts: cues.map(\.startTime), ends: Self.trueEnds(cues))
            self?.refreshSubtitle()
            self?.emitCues()
        }.store(in: &bag)
        // The source has sound and none of it could be delivered: a picture without sound is
        // worse than an error message.
        engine.$audioDelivery.sink { [weak self] delivery in
            guard let self, !self.stopped, delivery == .droppedNoPipeline else { return }
            if self.events != nil { self.emit(.audioDelivery(dropped: true)); return }
            self.failed("Ton nicht lieferbar")
        }.store(in: &bag)
        #if os(iOS) || os(macOS)
        engine.$videoRoute.sink { [weak self] _ in self?.rebuildPiP() }.store(in: &bag)
        engine.$softwarePiPSource.sink { [weak self] _ in self?.rebuildPiP() }.store(in: &bag)
        engine.$currentAVPlayer.sink { [weak self] _ in self?.rebuildPiP() }.store(in: &bag)
        #endif
        engine.$currentAVPlayer.map { player in
            player.map { NotificationCenter.default.publisher(for: AVPlayer.rateDidChangeNotification, object: $0).eraseToAnyPublisher() }
                ?? Empty().eraseToAnyPublisher()
        }
        .switchToLatest()
        .sink { [weak self] note in
            let reason = (note.userInfo?[AVPlayer.rateDidChangeReasonKey] as? String).map(AVPlayer.RateDidChangeReason.init(rawValue:))
            // On the main thread at once: the engine plays again in the very next step.
            if Thread.isMainThread {
                MainActor.assumeIsolated { self?.rateChanged(reason) }
            } else {
                Task { @MainActor in self?.rateChanged(reason) }
            }
        }.store(in: &bag)
    }

    #if DEBUG
    /// Tests only: the player the small window drives.
    var testPlayer: AVPlayer? { engine.currentAVPlayer }
    #endif

    private var handingPause = false

    /// Pause in the small window or on an AirPlay receiver: handed to the engine as a pause (`OutsidePause`).
    private func rateChanged(_ reason: AVPlayer.RateDidChangeReason?) {
        guard !stopped, !handingPause, let player = engine.currentAVPlayer else { return }
        #if canImport(UIKit)
        let rebuilding = restore.isRestoring || soundSwapPlays != nil
        #else
        let rebuilding = soundSwapPlays != nil
        #endif
        guard OutsidePause.isPress(reason: reason, rate: player.rate, enginePlays: engine.state == .playing,
                                   controlledOutside: engine.pictureInPictureActive || player.isExternalPlaybackActive,
                                   rebuilding: rebuilding) else { return }
        AppLog.writeOut("[Aether] Pause von außen übernommen")
        let item = player.currentItem
        // The player reports every `pause()`, also one while it rests: the engine's own must not come back here.
        handingPause = true
        engine.pause()
        handingPause = false
        Task { @MainActor [weak self] in
            // The item is gone: the engine stopped it for a reload of its own, and the title goes on after it.
            guard let self, !self.stopped, item != nil, player.currentItem !== item else { return }
            self.engine.play()
        }
    }

    // MARK: Events

    private func stateSwitched(_ state: PlaybackState) {
        guard !stopped else { return }
        // The internal play/pause of a paused-seek frame (`PausedSeekFrame`) is not the user's: the screen stays paused.
        if nudge != nil { return }
        // Paused while another sound is fetched: the engine's own start is not the user's.
        if soundSwapPlays == false, case .playing = state { return }
        #if canImport(UIKit)
        if case .error(let message) = state, recoverFromError(message) { return }
        #endif
        emitState(state)
        switch state {
        case .playing:
            runChanged(true)
            // Started by something else than our Play (the small window's own button).
            if soundWaits { openForSound() }
        case .paused:
            runChanged(false)
        case .ended:
            ended = true
            runChanged(false)
            AppLog.writeOut("[Aether] Ende")
        case .error(let message):
            let kind = engine.errorInfo.map { " (\($0.kind.rawValue))" } ?? ""
            failed("\(message)\(kind)")
        case .idle, .loading, .seeking:
            break
        }
    }

    private func runChanged(_ go: Bool) {
        guard go != running else { return }
        running = go
        if events == nil { host?.avRunning(go) }
        PlaybackWake.shared.hold(go)
        #if os(iOS) || os(macOS)
        pip?.invalidatePlaybackState()
        #endif
    }

    private var failureReported = false

    private func failed(_ reason: String) {
        guard !stopped, !failureReported else { return }
        // A built download without a header duration is tried once more with its stored runtime (`load`'s catch
        // does that); reporting this first failure would send the screen to the stream while the retry runs.
        if runtimeRetryDue(reason) { return }
        // A stream that died within the last seconds is the end of the film, not a failure.
        if durationSeconds > 0, position > durationSeconds - 3 { ended = true; return }
        failureReported = true
        AppLog.writeOut("[Aether] Fehler: \(reason)")
        if events != nil { emit(.state(state: .error(message: reason, kind: nil))) } else { host?.avFailed(reason) }
    }

    // MARK: Core events

    /// The load of attempt `mine` is through: duration and picture size, then `loadFinished` once.
    private func reportLoaded(_ mine: Int) {
        guard events != nil, loadReported != mine else { return }
        loadReported = mine
        emit(.duration(seconds: durationSeconds))
        let size = videoSize
        if size.width > 0, size.height > 0 { emit(.videoSize(width: size.width, height: size.height)) }
        emit(.loadFinished(attempt: UInt32(mine)))
    }

    /// The failure is the missing-duration one of a built download and the retry with the stored runtime is still due.
    private func runtimeRetryDue(_ reason: String) -> Bool {
        RuntimeRetry.isDue(isFileURL: url.isFileURL, storedRuntime: runtime, alreadyDeclared: declaresRuntime, reason: reason)
    }

    /// What there is to show, for the core's rule about a clock without a picture: after a jump on a dead server the engine's
    /// software clock runs on to the end with nothing behind it. Only that route reports its frames; on the others the clock
    /// stands when the data does, so nothing is counted there.
    private func emitSupply(waiting: Bool) {
        guard events != nil else { return }
        let counts = engine.videoRoute == .software && !engine.isLive
        let lead = engine.clock.bufferedPosition - engine.clock.currentTime
        emit(.supply(pictures: counts ? steppedFrame.count : nil, ahead: lead.isFinite ? max(lead, 0) : nil,
                     bytes: engine.liveTelemetry.map { UInt64(max($0.demuxerBytesFetched, 0)) }, waiting: waiting))
    }

    private func emitState(_ state: PlaybackState) {
        guard events != nil else { return }
        // The engine's first "error" of a built download is not final: the retry runs next. Telling the core (and the
        // screen behind it) now sent the screen to the stream while the file loaded a second time.
        if case .error(let message) = state, runtimeRetryDue(message) { return }
        switch state {
        case .idle: emit(.state(state: .idle))
        case .loading: emit(.state(state: .loading))
        case .playing: emit(.state(state: .playing))
        case .paused: emit(.state(state: .paused))
        case .seeking: emit(.state(state: .seeking))
        case .ended: emit(.state(state: .ended))
        case .error(let message):
            emit(.state(state: .error(message: message, kind: engine.errorInfo?.kind.rawValue)))
        }
    }

    /// The server's streams are the track lists (as the panels always showed them); the numbers are
    /// the server's `Index`.
    func emitTracks() {
        guard events != nil else { return }
        func list(_ type: String) -> [SwiftlyCore.PlayerTrack] {
            (request.source.mediaStreams ?? []).filter { $0.type == type }.compactMap { stream in
                guard let index = stream.index else { return nil }
                return SwiftlyCore.PlayerTrack(
                    id: coreTrackID(forServerIndex: index, type: type), codec: stream.codec ?? "", language: stream.language,
                    name: stream.displayTitle ?? "", channels: Int64(stream.channels ?? 0),
                    isDefault: stream.isDefault ?? false, isForced: stream.isForced ?? false)
            }
        }
        emit(.tracks(audio: list("Audio"), subtitles: list("Subtitle"),
                     activeAudio: audioIndex.map(Int64.init),
                     activeSubtitle: subtitleIndex >= 0 ? coreTrackID(forServerIndex: subtitleIndex, type: "Subtitle") : nil))
    }

    /// The core's number of a track: the server's `Index`, except an external subtitle file, which the core selects as
    /// `CoreTrackIDs.externalBase` + its place in the list handed over at load (see `CoreTrackIDs`).
    private func coreTrackID(forServerIndex index: Int, type: String) -> Int64 {
        guard type == "Subtitle", let engineID = externalTrackIDs[index] else { return Int64(index) }
        return CoreTrackIDs.external(position: engineID - AetherEngine.externalSubtitleTrackIDBase)
    }

    /// The server's `Index` for a number the core selected: an external file's core number maps back to its file.
    func serverIndex(forCoreTrackID id: Int) -> Int {
        guard let position = CoreTrackIDs.externalPosition(of: Int64(id)) else { return id }
        let engineID = AetherEngine.externalSubtitleTrackIDBase + position
        return externalTrackIDs.first { $0.value == engineID }?.key ?? id
    }

    private func emitCues() {
        guard events != nil else { return }
        let cues = engine.subtitleCues
        emit(.cues(cues: zip(cues, Self.trueEnds(cues)).map { cue, end in
            let body: SwiftlyCore.PlayerCueBody
            switch cue.body {
            case .text(let text): body = .text(text: text)
            case .richText(let runs): body = .rich(runs: runs.map(\.text))
            case .image(let image):
                body = .image(x: image.position.origin.x, y: image.position.origin.y,
                              width: image.position.width, height: image.position.height,
                              canvasWidth: image.canvasSize.width, canvasHeight: image.canvasSize.height)
            }
            return SwiftlyCore.PlayerCue(id: Int64(cue.id), start: cue.startTime, end: end, body: body)
        }))
    }

    // MARK: Position

    var position: Double {
        if ended, durationSeconds > 0 { return durationSeconds }
        if let seekTarget { return seekTarget }
        let now = engine.clock.currentTime
        return now.isFinite && now >= 0 ? now : lastPosition
    }

    var durationSeconds: Double {
        let value = engine.duration
        return value.isFinite && value > 0 ? value : runtime
    }

    var isPlaying: Bool { running }
    /// What the engine really plays (its own track numbers), not what was asked for.
    var playingSound: Int? { engine.activeAudioTrackIndex }
    var playingSubtitle: Int? { engine.activeSubtitleTrackIndex }
    var soundOffset: Double { engine.audioDelaySeconds }
    var startSettled: Bool { seekTarget == nil }
    var lastGood: Double { lastPosition }

    var videoSize: CGSize {
        let width = Double(engine.sourceVideoWidth) * engine.sourceVideoPixelAspectRatio
        return CGSize(width: width, height: Double(engine.sourceVideoHeight))
    }

    func move(to seconds: Double) {
        let target = max(seconds, 0)
        if ended { reload(at: target); return }
        // A newer seek ends the frame step of the previous one (paused scrubbing never stacks plays).
        endNudge()
        let turn = seekTurns.begin()
        seekTarget = target
        lastPosition = target
        Task { @MainActor [weak self] in
            guard let self else { return }
            await self.engine.seek(to: target)
            guard self.seekTurns.isCurrent(turn) else { return }
            self.seekTarget = nil
            self.refreshSubtitle()
            self.emit(.seekLanded(target: target))
            self.showFrameWhilePaused(at: target)
        }
        refreshSubtitle()
        #if os(iOS) || os(macOS)
        pip?.invalidatePlaybackState()
        #endif
    }

    // MARK: Paused seek, frame step

    /// The software route (mkv, avi, AV1, VP9...) parks its decode loop while paused, so after a seek the picture
    /// stays on the old frame until Play (AetherEngine cannot be changed here). This steps ONE frame: it mutes,
    /// plays until the first frame at the target is handed to the display and the clock has reached it, then pauses
    /// again. The screen is not told (`stateSwitched` ignores it while `nudge` is set), the volume comes back, and
    /// the position ends within one frame of the target. A newer seek, a pause or a play ends it first.
    private struct Nudge {
        let task: Task<Void, Never>
        let volume: Float
    }
    private var nudge: Nudge?
    /// Set by the frame-time observer on the decode thread, read by the step and by `emitSupply`.
    private let steppedFrame = FrameGate()

    private func showFrameWhilePaused(at target: Double) {
        #if DEBUG
        // Test seam of the running-app check: the same build shows the old behaviour (picture stays) for the red run.
        if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveNoFrameStep") { return }
        #endif
        guard !stopped, !running, nudge == nil, engine.state == .paused,
              engine.videoRoute == .software, !engine.isLive else { return }
        steppedFrame.arm(target: target)
        let saved = engine.volume
        engine.volume = 0
        let task = Task { @MainActor [weak self] in
            guard let self else { return }
            self.engine.play()
            let deadline = ContinuousClock.now + .seconds(1.5)
            while !Task.isCancelled, ContinuousClock.now < deadline {
                if let pts = self.steppedFrame.frame, self.engine.clock.currentTime >= pts { break }
                try? await Task.sleep(for: .milliseconds(8))
            }
            guard !Task.isCancelled else { return }
            let came = self.steppedFrame.frame != nil
            let drift = self.engine.clock.currentTime - target
            self.endNudge()
            AppLog.writeOut("[Aether] Einzelbild beim Pausen-Sprung \(String(format: "%.2f", target)) s, Drift \(String(format: "%.3f", drift)) s\(came ? "" : " · kein Bild in der Frist")")
        }
        nudge = Nudge(task: task, volume: saved)
        AppLog.writeOut("[Aether] Einzelbild-Schritt ab \(String(format: "%.2f", target)) s")
    }

    /// Back to the paused transport: pause, volume, observer. Safe when no step runs.
    private func endNudge() {
        guard let step = nudge else { return }
        step.task.cancel()
        engine.pause()
        engine.volume = step.volume
        nudge = nil
        // A step that ran into the end of the file left the engine somewhere else than paused: the screen hears that.
        if engine.state != .paused { stateSwitched(engine.state) }
    }

    /// The user pressed Play while a step runs: keep the engine playing, keep the volume, tell the screen.
    private func nudgeBecamePlay() {
        guard let step = nudge else { return }
        nudge = nil
        step.task.cancel()
        engine.volume = step.volume
        stateSwitched(engine.state)
    }

    /// `.ended` is final for the engine: a replay is a new load of the same address.
    private func reload(at seconds: Double) {
        AppLog.writeOut("[Aether] neu laden ab \(Int(seconds)) s")
        load(start: seconds)
    }

    /// Play or pause while another sound of the channel is fetched: kept for the end of it, and said at once.
    private func swapTransport(plays: Bool) -> Bool {
        guard soundSwapPlays != nil else { return false }
        soundSwapPlays = plays
        if !plays { engine.pause() }
        runChanged(plays)
        emitState(plays ? .playing : .paused)
        return true
    }

    func pause() {
        endNudge()
        #if canImport(UIKit)
        restore.pausePressed()
        lifecycle.userChose()
        #endif
        if swapTransport(plays: false) { return }
        Self.timed("port-pause", running: false) { engine.pause() }
    }

    /// Test probe only (`SWIFTLY_PLAYTAP_LOG`): marks the engine call's start and end in the tap log, so the test sees how
    /// long the engine holds the main thread between the button's flip and its first frame.
    private static func timed(_ what: String, running: Bool, _ call: () -> Void) {
        #if os(iOS)
        PlayTapProbe.mark(what + "-in", running: running)
        call()
        PlayTapProbe.mark(what + "-out", running: running)
        #else
        call()
        #endif
    }

    func resume() {
        #if canImport(UIKit)
        lifecycle.userChose()
        #endif
        if ended { reload(at: 0); return }
        if swapTransport(plays: true) { return }
        if soundWaits {
            soundSwapPlays = true
            openForSound()
            return
        }
        #if canImport(UIKit)
        // Play from the lock screen after a long pause: the producer is gone and `becameActive` has not run yet.
        health.playPressed(at: Date())
        // A press that comes before the rebuild is through: the rebuild plays when it is done.
        if needsRebuild || restore.isRestoring {
            #if DEBUG
            if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveNoRestore") {
                AppLog.writeOut("[Lebenslage] Play bei freigegebener Pipeline (needsForegroundVideoRestore) ohne Neuaufbau")
                engine.play(); return
            }
            #endif
            restoreAfterBackground(thenPlay: true); return
        }
        #endif
        nudgeBecamePlay()
        Self.timed("port-play", running: true) { engine.play() }
    }

    // MARK: Speed, volume, fit

    var tempo: Float {
        get { tempoValue }
        set {
            tempoValue = newValue
            if running || engine.state == .paused { engine.setRate(newValue) }
        }
    }

    /// Test runs against the fixture server (simulator, Mac app) play without sound: they share the Mac with
    /// whatever the person at it is listening to. `SWIFTLY_MUTE` does the same for other runs.
    private static let silent: Bool = {
        let info = ProcessInfo.processInfo
        return info.arguments.contains("-SwiftlyFixture") || info.environment["SWIFTLY_MUTE"] != nil
    }()

    func volume(_ percent: Int) {
        let level = Self.silent ? 0 : Float(min(max(percent, 0), 100)) / 100
        // During a frame step the engine is muted; the new level is what comes back.
        if let step = nudge { nudge = Nudge(task: step.task, volume: level); return }
        engine.volume = level
    }

    func fill(_ on: Bool) { picture(on ? .fill : .original) }

    func picture(_ mode: PlayerPictureMode) {
        pictureMode = mode
        engine.videoGravity = fillOn ? .resizeAspectFill : .resizeAspect
        if mode == .zoom, bars == nil { detectBars() }
        applyZoom(animated: true)
        refreshSubtitle()
    }

    /// Reads the bars once per title from a few stills around the playhead (the engine's cache-backed scrub stills, no
    /// second connection). Fewer than two readable stills: asked again a few seconds later, four times at most.
    private func detectBars() {
        guard barsTask == nil else { return }
        barsTask = Task { [weak self] in
            for attempt in 0..<4 {
                guard let self, !Task.isCancelled, !self.stopped else { return }
                if attempt > 0 { try? await Task.sleep(for: .seconds(4)) }
                guard !Task.isCancelled, !self.stopped else { return }
                let from = self.position
                var frames: [CGImage] = []
                for offset in [0.0, 8, 16, 24, 32, 44] {
                    let at = min(from + offset, max(self.durationSeconds - 1, 0))
                    if let still = await self.engine.scrubThumbnail(atSeconds: at, maxWidth: 256) { frames.append(still) }
                }
                if frames.count < LetterboxDetector.framesNeeded { continue }
                let found = LetterboxDetector.bars(in: frames)
                self.bars = found
                AppLog.writeOut("[Bild] Balken oben \(Int((found.top * 1000).rounded()) / 10) % unten "
                    + "\(Int((found.bottom * 1000).rounded()) / 10) % aus \(frames.count) Bildern"
                    + (found.found ? "" : " · keine"))
                self.applyZoom(animated: true)
                self.refreshSubtitle()
                return
            }
            self?.barsTask = nil
        }
    }

    /// The zoom of the surface, from the bars of this title; the whole picture whenever the mode is not zoom.
    private func zoomNow() -> (scale: CGFloat, shift: CGFloat) {
        guard pictureMode == .zoom, let bars else { return (1, 0) }
        return LetterboxDetector.zoom(video: videoSize, in: surface.bounds.size, bars: bars)
    }

    private func applyZoom(animated: Bool) {
        #if canImport(UIKit)
        let zoom = zoomNow()
        let target = zoom.scale == 1 && zoom.shift == 0
            ? CGAffineTransform.identity
            : CGAffineTransform(scaleX: zoom.scale, y: zoom.scale).concatenating(CGAffineTransform(translationX: 0, y: zoom.shift))
        guard surface.transform != target else { return }
        surface.superview?.clipsToBounds = true
        if animated, !UIAccessibility.isReduceMotionEnabled {
            UIView.animate(withDuration: SwiftlyMotion.token(for: .emphasizedLand).response, delay: 0, usingSpringWithDamping: 1, initialSpringVelocity: 0,
                           options: [.beginFromCurrentState, .allowUserInteraction]) { self.surface.transform = target }
        } else {
            surface.transform = target
        }
        #endif
    }

    // MARK: Layout

    /// The raise the subtitles need now: the lowest line against the top of the bottom controls the host reported.
    func subtitleLiftChanged(spring: Spring?) { applyLift(spring: spring) }

    private func applyLift(spring: Spring?) {
        var value: CGFloat = 0
        if let wish = host?.subtitleLift, let bottom = overlay.contentBottom {
            value = SubtitleOverlay.lift(contentBottom: bottom, controlsTop: wish.controlsTop, spacing: wish.spacing)
        }
        overlay.setLift(value, spring: spring)
    }

    func place(in bounds: CGRect) {
        #if canImport(UIKit)
        // A frame set under a transform is undefined: the zoom is put back after.
        surface.transform = .identity
        surface.frame = bounds
        applyZoom(animated: false)
        #else
        surface.frame = bounds
        #endif
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        overlay.layer.frame = bounds
        CATransaction.commit()
        refreshSubtitle()
    }

    // MARK: Tracks

    func switchAudio(to index: Int) {
        guard index != audioIndex else { return }
        audioIndex = index
        audioApplied = nil
        checkTracks()
    }

    /// **A file on the device has no server description**: the lists then come from the engine's
    /// own tracks (same numbers), so the panels, the memory and the selection work as for a server title.
    /// A kind the stored title already lists (the subtitles a download kept, see `DownloadedSubtitles`) stays as it is;
    /// only the missing kinds come from the engine.
    private func adoptEngineTracks(audio: [TrackInfo], subtitles: [TrackInfo]) {
        guard request.itemID.isEmpty else { return }
        let known = request.source.mediaStreams ?? []
        let wantAudio = !known.contains { $0.type == "Audio" }
        let wantSubtitles = !known.contains { $0.type == "Subtitle" }
        guard (wantAudio && !audio.isEmpty) || (wantSubtitles && !subtitles.isEmpty) else { return }
        func entry(_ track: TrackInfo, _ type: String) -> [String: Any] {
            ["Index": track.id, "Type": type, "Codec": track.codec, "Language": track.language ?? "",
             "DisplayTitle": track.name, "Channels": track.channels, "IsDefault": track.isDefault,
             "IsForced": track.isForced]
        }
        var json: [String: Any] = [:]
        if !known.isEmpty,
           let data = try? JSONEncoder().encode(request.source),
           let old = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] { json = old }
        let kept = (json["MediaStreams"] as? [[String: Any]]) ?? []
        json["MediaStreams"] = kept + (wantAudio ? audio.map { entry($0, "Audio") } : [])
            + (wantSubtitles ? subtitles.map { entry($0, "Subtitle") } : [])
        guard let data = try? JSONSerialization.data(withJSONObject: json),
              let source = try? JSONDecoder().decode(MediaSource.self, from: data) else { return }
        request = EngineRequest(itemID: request.itemID, source: source, subtitleFiles: request.subtitleFiles,
                                transcoded: request.transcoded)
        if audioIndex == nil { audioIndex = engine.activeAudioTrackIndex ?? audio.first(where: \.isDefault)?.id ?? audio.first?.id }
        audioApplied = audioIndex
        host?.trackIndicesReport(TrackIndices(audio: audioIndex, subtitle: subtitleIndex))
        AppLog.writeOut("[Aether] Datei ohne Beschreibung: \(wantAudio ? audio.count : 0) Töne, "
            + "\(wantSubtitles ? subtitles.count : known.filter { $0.type == "Subtitle" }.count) Untertitel "
            + (wantSubtitles ? "aus der Engine" : "aus dem Download"))
    }

    /// Hands the wanted tracks to the engine once its own lists are there, and only if the engine
    /// has the track under that number. A mismatch is logged and the engine's own choice plays.
    private func checkTracks() {
        guard !stopped else { return }
        let audio = engine.audioTracks
        let subtitles = engine.subtitleTracks
        guard !audio.isEmpty || !subtitles.isEmpty else { return }
        adoptEngineTracks(audio: audio, subtitles: subtitles)
        emitTracks()
        if let want = audioIndex, audioApplied != want, !audio.isEmpty {
            let wanted = engineTrackID(forServerIndex: want)
            let freshly = liveProfile != nil && engine.videoRoute != .remoteBypass
            // A channel that is still opening is asked again when it stands; the last pick is the one that counts then.
            if freshly, !sessionReady { return }
            audioApplied = want
            if audio.contains(where: { $0.id == wanted }) {
                if engine.activeAudioTrackIndex == wanted {
                    soundWaits = false
                } else if freshly {
                    openForSound()
                    if !sessionReady { return }
                } else {
                    engine.selectAudioTrack(index: wanted)
                }
            } else {
                AppLog.writeOut("[Aether] Tonspur \(want) nicht in der Liste der Engine")
            }
        }
        guard !subtitles.isEmpty || engine.state != .loading else { return }
        if subtitleIndex >= 0 {
            let wanted = engineTrackID(forServerIndex: subtitleIndex)
            if subtitles.contains(where: { $0.id == wanted }) {
                // **What counts is what the engine plays, not that the call was made once.** A selection handed over while the
                // engine was still loading (its list is there before the load ends) can be dropped by the engine at the end of
                // the load, and the memo `subtitleApplied` then said "done" for a track that never drew a cue: the chosen
                // subtitle showed only after switching to another track and back (which resets the memo). Every tracks change,
                // the end of the load and the first picture ask again, and the call is made whenever the engine's active track
                // is not the wanted one.
                // **A track inside the file waits for the session.** Selected while the engine still loads, the track is marked
                // active, but the engine's reader that fetches the lines ahead has no session to write to and is never started
                // later (`startSubtitleForwardPrefetcher`). On the software route nothing else delivers the lines: the
                // track picked at the start never showed one, and picking it again by hand changed nothing (F-288).
                if wanted < AetherEngine.externalSubtitleTrackIDBase, !sessionReady { return }
                if engine.activeSubtitleTrackIndex != wanted {
                    // The engine's own stream table next to the server number: a wrong place shows here (Plex counts by id).
                    AppLog.writeOut("[Spuren] Untertitel Server \(subtitleIndex) -> Engine \(wanted) (aktiv: \(engine.activeSubtitleTrackIndex.map(String.init) ?? "keiner")); Engine kennt "
                        + subtitles.map { "\($0.id):\($0.codec)\($0.isForced ? ":forced" : "")" }.joined(separator: " "))
                    engine.selectSubtitleTrack(index: wanted)
                }
                subtitleApplied = subtitleIndex
            } else if subtitleApplied != subtitleIndex {
                // Not listed (yet): the hand-over is told once; a later tracks change selects it when the track shows up.
                subtitleApplied = subtitleIndex
                AppLog.writeOut("[Spuren] Untertitel Server \(subtitleIndex) -> Engine \(wanted) fehlt; Engine kennt "
                    + subtitles.map { "\($0.id):\($0.codec)\($0.isForced ? ":forced" : "")" }.joined(separator: " "))
                host?.avHandOver(audio: nil, subtitle: subtitleIndex, reason: "Untertitel \(subtitleIndex) nicht in der Engine")
            }
        } else if subtitleApplied != -1 {
            subtitleApplied = -1
            // The engine may switch a forced or default track on by itself; the app's own rule
            // decided already.
            if engine.activeSubtitleTrackIndex != nil { engine.clearSubtitle() }
        }
    }

    /// The channel was opened anew for a sound. If the engine plays another one all the same, that one is the choice from here on:
    /// the mark must not stand on a sound nobody hears, and nothing is opened a second time for the same wish.
    private func settleSound() {
        guard let want = audioIndex, audioApplied == want, let playing = engine.activeAudioTrackIndex,
              playing != engineTrackID(forServerIndex: want) else { return }
        AppLog.writeOut("[Aether] Ton \(want) nicht genommen, es läuft \(playing)")
        audioIndex = (request.source.mediaStreams ?? []).first {
            $0.type == "Audio" && $0.index.map(engineTrackID(forServerIndex:)) == playing
        }?.index ?? playing
        audioApplied = audioIndex
        emitTracks()
        soundKept?(playing, engine.audioTracks.map(\.id))
    }

    /// The number the engine knows a track under: an external file's engine id, else the stream's place in the file
    /// (Plex numbers its streams by id, the engine by position), else the server's own `Index` (Jellyfin, Emby).
    func engineTrackID(forServerIndex index: Int) -> Int {
        externalTrackIDs[index] ?? request.source.engineTrackIndex(forServerIndex: index)
    }

    @discardableResult
    func selectSubtitle(_ index: Int) -> Bool {
        if index < 0 {
            subtitleIndex = -1
            subtitleApplied = nil
            if engine.activeSubtitleTrackIndex != nil { engine.clearSubtitle() }
            subtitleApplied = -1
            refreshSubtitle()
            return true
        }
        guard (request.source.mediaStreams ?? []).contains(where: { $0.type == "Subtitle" && $0.index == index })
        else { return false }
        subtitleIndex = index
        subtitleApplied = nil
        checkTracks()
        return true
    }

    // MARK: Subtitle text drawn by the app

    /// The cues on screen now. With "use the file's subtitle style" off the text is flattened: the app's
    /// look (size, colour, outline) applies to all of it, as with the other engines. With it on, ASS / SSA
    /// cues keep the file's style (colours with opacity, outline, shadow, bold, italic, override tags) and
    /// SRT keeps its colour and italic tags; the saved look fills the rest.
    ///
    /// **Back-to-back cues chain** (the core decides, `subtitle_chain_ends`): a cue that is followed by another one
    /// within the core's chain gap (500 ms) stays until that one starts, so the text swaps at once, with no blank
    /// frame between them and no fade. A longer pause keeps the fade of the overlay.
    private func refreshSubtitle() {
        guard !stopped else { return }
        var line: String?
        var styled: [ASSRun] = []
        var images: [(id: Int, cgImage: CGImage, position: CGRect, canvas: CGSize)] = []
        if subtitleIndex >= 0 {
            let time = engine.clock.sourceTime - Double(subtitleDelay.milliseconds) / 1000
            let keep = overlay.keepsFileStyle
            let sheet = keep ? activeStyleSheet() : nil
            var pieces: [ASSRun] = []
            for cue in engine.subtitleCues where cue.startTime <= time && time < (chainEnds[cue.id] ?? cue.endTime) {
                var runs: [ASSRun]
                switch cue.body {
                case .text(let text):
                    if keep, sheet != nil || activeTrackIsASS {
                        runs = ASSCue.runs(eventLines: text, sheet: sheet)
                    } else if markupPreserved {
                        // The switch went off while playing: the cue is still a raw event line; its words only.
                        let words = ASSCue.runs(eventLines: text, sheet: nil).map(\.text).joined()
                        runs = [ASSRun(text: words)]
                    } else {
                        runs = [ASSRun(text: text.replacingOccurrences(of: "\\N", with: "\n"))]
                    }
                case .richText(let parts):
                    runs = keep
                        ? parts.map { ASSRun(text: $0.text, primary: $0.color.map { SubtitleColour(red: $0.r, green: $0.g, blue: $0.b) },
                                             bold: $0.isBold ? true : nil, italic: $0.isItalic ? true : nil) }
                        : [ASSRun(text: parts.map(\.text).joined())]
                case .image(let image):
                    images.append((cue.id, image.cgImage, image.position, image.canvasSize))
                    continue
                }
                guard !runs.isEmpty else { continue }
                if !pieces.isEmpty { pieces.append(ASSRun(text: "\n")) }
                pieces += runs
            }
            if !pieces.isEmpty {
                line = pieces.map(\.text).joined()
                if keep, pieces.contains(where: \.isStyled) { styled = pieces }
            }
        }
        overlay.displayScale = hostScale
        overlay.show(images: images, in: surface.bounds, picture: pictureRect)
        overlay.show(line, styled: styled, in: surface.bounds, picture: pictureRect)
        // A new line under the controls goes up with them at once; the move itself belongs to `subtitleLiftChanged`.
        applyLift(spring: nil)
        #if DEBUG
        overlayLine = line
        Self.subtitleProbe?(engine.clock.sourceTime, line)
        #endif
    }

    /// The end each cue is shown until, by cue id: the core's answer for the whole list, made when the list changes.
    private var chainEnds: [Int: Double] = [:]

    /// The engine's ends, with those of picture cues it closed at their own packet put right (`PictureCueEnds`).
    private static func trueEnds(_ cues: [SwiftlyAether.SubtitleCue]) -> [Double] {
        PictureCueEnds.repaired(starts: cues.map(\.startTime), ends: cues.map(\.endTime), pictures: cues.map {
            if case .image = $0.body { return true } else { return false }
        })
    }

    private static func shownEnds(ids: [Int], starts: [Double], ends: [Double]) -> [Int: Double] {
        let shown = subtitleChainEnds(starts: starts, ends: ends)
        return Dictionary(zip(ids, shown), uniquingKeysWith: { first, _ in first })
    }

    #if DEBUG
    /// The live run's window into the subtitle: called on every refresh with the media time and the line on screen.
    nonisolated(unsafe) static var subtitleProbe: ((Double, String?) -> Void)?
    #endif

    #if DEBUG
    /// For the running-app matrix (`LiveRun`): the text on screen and the engine's active subtitle track.
    private var overlayLine: String?
    var liveSubtitleState: [String: Any] {
        ["engineTrack": engine.activeSubtitleTrackIndex ?? -1, "line": overlayLine ?? "", "cues": engine.subtitleCues.count]
    }
    #endif

    /// The styles of the active ASS / SSA track: the header of an embedded track, or of the sidecar the
    /// engine decoded. Parsed once per header.
    private func activeStyleSheet() -> ASSStyleSheet? {
        let embedded = engine.activeSubtitleTrackIndex.flatMap { id in
            engine.subtitleTracks.first { $0.id == id }?.assHeader
        }
        guard let header = embedded ?? engine.sidecarASSHeader, !header.isEmpty else { return nil }
        if let cached = styleSheetCache, cached.header == header { return cached.sheet }
        // A header made by a converter (SRT turned into ASS) is no style of the file: the saved look applies.
        let parsed = ASSStyleSheet.parse(header)
        let sheet = parsed.isConverterDefault ? nil : parsed
        styleSheetCache = (header, sheet)
        return sheet
    }

    private var activeTrackIsASS: Bool {
        guard let id = engine.activeSubtitleTrackIndex else { return false }
        return engine.subtitleTracks.first { $0.id == id }?.codec.lowercased() == "ass"
    }

    /// The scale of the screen the player view is on, for the overlay (nil until the view has a screen).
    private var hostScale: CGFloat? {
        #if canImport(UIKit)
        let scale = host?.traitCollection.displayScale ?? 0
        #else
        let scale = host?.window?.backingScaleFactor ?? 0
        #endif
        return scale > 0 ? scale : nil
    }

    /// Where the video really is inside the surface, for the subtitle margin.
    private var pictureRect: CGRect {
        let size = videoSize
        guard !fillOn, zoomNow().scale == 1, size.width > 1, size.height > 1 else { return surface.bounds }
        return AVMakeRect(aspectRatio: size, insideRect: surface.bounds)
    }

    // MARK: Picture in picture

    #if os(iOS) || os(macOS)
    /// PiP is built from whatever the engine shows now: its AVPlayer layer on the native route,
    /// the sample-buffer layer on the software route. A reload swaps both, so the controller is
    /// rebuilt when the source changed.
    private func rebuildPiP() {
        guard !stopped, AVPictureInPictureController.isPictureInPictureSupported() else { return }
        let controller: AVPictureInPictureController?
        let source: ObjectIdentifier?
        if let layer = engine.nativePlayerLayer {
            source = ObjectIdentifier(layer)
            guard source != pipSource else { return }
            controller = AVPictureInPictureController(playerLayer: layer)
            #if os(iOS)
            controller?.canStartPictureInPictureAutomaticallyFromInline = true
            #endif
        } else if let software = engine.softwarePiPSource {
            source = ObjectIdentifier(software)
            guard source != pipSource else { return }
            controller = software.makePictureInPictureController()
        } else {
            return
        }
        pipSource = source
        pip?.delegate = nil
        controller?.delegate = self
        pip = controller
        pipWatch = controller?.observe(\.isPictureInPicturePossible, options: [.new]) { [weak self] controller, _ in
            let possible = controller.isPictureInPicturePossible
            Task { @MainActor [weak self] in
                self?.host?.onPiPAvailable?(possible)
                self?.emit(.pipPossible(on: possible))
            }
        }
    }

    var pipPossible: Bool { pip?.isPictureInPicturePossible ?? false }
    func startPiP() {
        #if os(iOS)
        // Before the system decides: the engine must keep the pipeline for the window (the window may open only after the
        // app went to the background).
        pictureInPictureSubtitles(true)
        #endif
        // **On the Mac the mode is switched on only when the window really opens** (`DidStart`). The app is never suspended
        // there, so nothing needs the early switch, and a start the system never answers must not leave the engine drawing
        // every cue into the frames next to the app's own overlay (the same line twice, a little offset).
        pip?.startPictureInPicture()
        releaseUnusedPiPSubtitles()
    }

    /// **A window that never opens must not leave the picture-subtitle mode on.** `startPiP` switches it on before the system
    /// decides; when the system declines (the app is back in front, nothing playing, no capability) no delegate method follows,
    /// and the engine kept drawing every cue into the frames in the system's caption style, next to the app's own overlay
    /// (reported on the Mac and iPad: subtitles "like the native Apple ones" until the player was left and opened again).
    /// Two seconds after the start, with the app in front and no window open, the mode goes off again. In the background the
    /// system may still open the window later: its own start switches the mode on again.
    private func releaseUnusedPiPSubtitles() {
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(2))
            guard let self, !self.stopped, self.engine.pictureInPictureActive, self.pip?.isPictureInPictureActive != true else { return }
            #if canImport(UIKit)
            guard UIApplication.shared.applicationState == .active else { return }
            #endif
            AppLog.writeOut("[Untertitel] Fenster nicht geöffnet · Bildmodus der Untertitel wieder aus")
            self.pictureInPictureSubtitles(false)
        }
    }
    func stopPiP() { pip?.stopPictureInPicture() }
    func refreshPiP() { pip?.invalidatePlaybackState() }
    #endif

    /// **Subtitles in the Picture in Picture window** (contract line 15). The window shows only the picture, never the
    /// app's overlay layer, so while it is open the engine puts the subtitles into the picture itself: on the software
    /// route it draws the active cue (text and bitmap) into every frame it hands over, on the native route it switches
    /// on the WebVTT rendition of the chosen track. Both follow a track change, a delay and a seek by themselves.
    /// Off again when the window closes: the overlay draws them then.
    func pictureInPictureSubtitles(_ on: Bool) {
        engine.pictureInPictureActive = on
        engine.setNativeSubtitleRendering(on)
    }

    /// The engine itself (test seam: the bench reads the frame it hands to the Picture in Picture window).
    var aether: AetherEngine { engine }

    // MARK: End

    #if os(iOS) || os(tvOS)
    /// **A video app must not wake the audio of another app when it closes.** The engine's final teardown
    /// deactivates the shared session with `.notifyOthersOnDeactivation`, which tells whatever we interrupted
    /// (another app's player) that it may resume. Deactivating first, without that option, leaves the engine's
    /// later call with nothing to notify. Started before the engine's own release; waits a short moment at most,
    /// because on an HDMI passthrough route the call can take half a second and must not freeze the dismiss.
    private static func releaseSessionQuietly() {
        let done = DispatchSemaphore(value: 0)
        DispatchQueue.global(qos: .userInitiated).async {
            do { try AVAudioSession.sharedInstance().setActive(false) } catch {
                // `.isBusy` still deactivates; anything else is only logged.
                AppLog.writeOut("[Ton] Sitzung beim Schliessen: \(error.localizedDescription)")
            }
            AppLog.writeOut("[Ton] Sitzung beim Schliessen ohne Benachrichtigung freigegeben")
            done.signal()
        }
        _ = done.wait(timeout: .now() + .milliseconds(150))
    }
    #endif

    /// `resetDisplay: false` keeps the panel in its mode across a hand-off to the next episode.
    func stop(resetDisplay: Bool = true) {
        guard !stopped else { return }
        stopped = true
        sentry?.cancel()
        loadTask?.cancel()
        barsTask?.cancel()
        bag.removeAll()
        #if canImport(UIKit)
        if let o = foregroundObserver { NotificationCenter.default.removeObserver(o); foregroundObserver = nil }
        if let o = backgroundObserver { NotificationCenter.default.removeObserver(o); backgroundObserver = nil }
        if let o = inactiveObserver { NotificationCenter.default.removeObserver(o); inactiveObserver = nil }
        #endif
        #if os(iOS) || os(macOS)
        pipWatch = nil
        pip?.delegate = nil
        pip = nil
        engine.pictureInPictureActive = false
        #endif
        engine.unbind(view: surface)
        #if os(iOS) || os(tvOS)
        if resetDisplay { Self.releaseSessionQuietly() }
        #endif
        engine.setSoftwareVideoFrameTimeObserver(nil)
        engine.stop(resetDisplayCriteria: resetDisplay)
        forwarder?.end()
        forwarder = nil
        PlaybackWake.shared.hold(false)
        surface.removeFromSuperview()
        overlay.layer.removeFromSuperlayer()
        #if !canImport(UIKit)
        overlayHost?.removeFromSuperview()
        #endif
    }
}

#if !canImport(UIKit)
/// Carries the subtitle overlay's layer on the Mac (a layer-hosting view): above the render surface in the subview
/// order, and never in the way of a click.
final class SubtitleHostView: NSView {
    init(hosting layer: CALayer) {
        super.init(frame: .zero)
        self.layer = layer      // before `wantsLayer`: that makes it a layer-hosting view
        wantsLayer = true
    }
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
#endif

#if os(iOS) || os(macOS)
extension AetherPlayerEngine: @MainActor AVPictureInPictureControllerDelegate {
    func pictureInPictureControllerDidStartPictureInPicture(_ controller: AVPictureInPictureController) {
        // Keeps the engine's pipeline alive while the app is in the background.
        pictureInPictureSubtitles(true)
        // The system may open the window only after the app left: a pause made on leaving ends, the title plays on in it.
        #if os(iOS)
        if case .play = lifecycle.pictureStarted() { engine.play() }
        #endif
        host?.onPiPStateChanged?(true)
        emit(.pipActive(on: true))
    }

    func pictureInPictureControllerDidStopPictureInPicture(_ controller: AVPictureInPictureController) {
        pictureInPictureSubtitles(false)
        host?.onPiPStateChanged?(false)
        emit(.pipActive(on: false))
        // A stale pipeline waited for the end of the window (it is never rebuilt under it): the app is in front again, so now.
        #if os(iOS)
        if health.stale, UIApplication.shared.applicationState == .active { restoreAfterBackground(thenPlay: false) }
        #endif
    }

    func pictureInPictureController(_ controller: AVPictureInPictureController,
                                    failedToStartPictureInPictureWithError error: any Error) {
        pictureInPictureSubtitles(false)
    }

    func pictureInPictureController(_ controller: AVPictureInPictureController,
                                    restoreUserInterfaceForPictureInPictureStopWithCompletionHandler
                                    done: @escaping (Bool) -> Void) {
        emit(.pipRestoreUi)
        done(true)
    }
}
#endif

/// The first frame at or after the target of a paused-seek frame step, as the decode thread reports it
/// (`setSoftwareVideoFrameTimeObserver`); read by the step on the main actor. It also counts every frame.
final class FrameGate: @unchecked Sendable {
    private let lock = NSLock()
    private var floor = 0.0
    private var first: Double?
    private var frames: UInt64 = 0

    func arm(target: Double) {
        lock.lock(); floor = target - 0.02; first = nil; lock.unlock()
    }

    func note(_ pts: Double) {
        lock.lock(); frames += 1; if first == nil, pts.isFinite, pts >= floor { first = pts }; lock.unlock()
    }

    var frame: Double? { lock.lock(); defer { lock.unlock() }; return first }
    /// Frames handed to the display since this engine exists.
    var count: UInt64 { lock.lock(); defer { lock.unlock() }; return frames }
}
