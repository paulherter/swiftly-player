import CoreGraphics
import Foundation
import JellyfinKit
import SwiftUI
import SwiftlyCore

/// Which way a title is played. **Code and debug only, never a setting the user sees.** On the Rust beta line the
/// core's player state machine (`PlayerVm`) plays server titles; `-alterWiedergabeweg` as a launch argument goes
/// back to the old way (the screen facade drives the engine and `AppModel` sends the reports) for comparing.
enum PlayerWay {
    @MainActor static var core: Bool {
        !ProcessInfo.processInfo.arguments.contains("-alterWiedergabeweg")
    }
}

/// **The `PlaybackBackend` the screen facade gets when the core plays the title.**
///
/// The screens still talk to `VLCPlayerView` and read what they always read (position, picture, tracks); this
/// backend keeps those reads on the engine and sends every command through the core: pause, resume and seek as the
/// engine intents (`PlayerIntent.enginePause/enginePlay/engineSeek`, which report at once like the old
/// `runsReported` / `jumpReported` hooks), tempo, volume, fit, delays and the track choices as their intents. What
/// the engine reports goes to the core (`PlayerEngineDriver` over `CoreAetherPort`) and, as the old callbacks, to
/// the facade (`avRunning`, `avFailed`).
@MainActor
final class CorePlaybackBackend: PlaybackBackend {
    let label = "Aether·Kern"
    let request: EngineRequest

    private weak var host: VLCPlayerView?
    private let port: CoreAetherPort
    private let driver: PlayerEngineDriver
    private let model: PlayerModel
    private let app: AppModel
    private let ownedKey: String
    private let startAt: Double
    private let firstAudio: Int?
    private let firstSubtitle: Int
    private var observing: Task<Void, Never>?
    private var failureReported = false
    private var tempoValue: Float = 1
    private var subtitleDelayValue = Delay.null
    private var audioDelayValue = Delay.null

    /// - Throws: when the core cannot serve this account (no session): the caller plays the old way.
    init(
        host: VLCPlayerView, request: EngineRequest, url: URL, item: Item, plan: PlaybackPlan, app: AppModel,
        startAt: Double, audioIndex: Int?, subtitleIndex: Int, trackTitle: String?,
        picture: PlayerPictureMode, volume: Int32?, tempo: Float, subtitleDelay: Delay, audioDelay: Delay
    ) throws {
        guard let session = app.session, let reporter = app.reporterForCore() else {
            throw AppCore.Unavailable.account
        }
        self.host = host
        self.request = request
        self.app = app
        self.startAt = startAt
        self.firstAudio = audioIndex
        self.firstSubtitle = subtitleIndex
        self.ownedKey = StopLock.key(itemID: item.id, playSessionID: plan.playSessionID)

        let port = CoreAetherPort(host: host, request: request)
        let driver = PlayerEngineDriver(port: port)
        // What the screen asked for before the engine exists goes to the port, which hands it over at load.
        port.setPicture(picture)
        if let volume { port.setVolume(UInt8(clamping: max(0, min(100, volume)))) }
        // The speed is not carried from title to title: every title starts at normal speed (the core's rule).
        port.setSubtitleDelay(milliseconds: Int32(subtitleDelay.milliseconds))
        port.setAudioDelay(milliseconds: Int32(audioDelay.milliseconds))
        tempoValue = 1
        host.tempoWish = 1
        subtitleDelayValue = subtitleDelay
        audioDelayValue = audioDelay

        let method: PlayerMethod
        switch plan.method {
        case .directPlay: method = .directPlay
        case .directStream: method = .directStream
        case .transcode: method = .transcode
        }
        let source = request.source
        let start = PlayerStart(
            itemId: item.id, title: item.name, playSessionId: plan.playSessionID, mediaSourceId: plan.mediaSourceID,
            method: method, url: url.absoluteString, headers: [], streams: StartTracks.rows(source.mediaStreams ?? [], transcoded: plan.method == .transcode),
            runtime: source.runtimeSeconds ?? 0, startAt: startAt, audioIndex: audioIndex.map(Int64.init),
            subtitleIndex: Int64(subtitleIndex), next: nil, seriesId: item.seriesId, trackTitle: trackTitle,
            downloaded: url.isFileURL, softwareDecode: plan.softwareDecoder, frameRateMatch: false,
            bufferLevel: { switch app.bufferLevel { case .normal: .normal; case .bad: .bad; case .veryBad: .veryBad } }(),
            subtitleFiles: StartTracks.files(request.subtitleFiles), externalTrackIdBase: CoreTrackIDs.externalBase)
        // The core decides auto skip and the next episode (card countdown, end of file); the screen only shows it.
        let prefs = Self.prefs(app, networkFavorable: networkFavorable)
        let vm = try AppCore.shared.playerShared(
            session: session, start: start, prefs: prefs, engine: driver, reporter: reporter)
        self.port = port
        self.driver = driver
        self.model = vm
        // The chain of automatic episodes goes on from the model this one replaces (a switch), or starts fresh.
        vm.setAutoplayRun(app.autoplayCarry ? app.autoplayRun : 0)
        app.autoplayCarry = false
        driver.connect { [weak vm] event in
            #if DEBUG
            if case .clock = event { LiveRun.noteClock() }
            #endif
            vm?.engineEvent(event)
        }
        port.tap = { [weak self] event in self?.tapped(event) }
        port.givenUp = { [weak self] in self?.model.transport.phase == .failed }
        app.coreOwns(ownedKey)
        vm.start()
        // The core learns the delays too (its state is what it reports and persists).
        // An offset remembered for this title (in the core's memory) wins over the one carried from the last episode.
        let remembered = vm.tracks.subtitleDelayMs
        if remembered != 0 {
            subtitleDelayValue = Delay(milliseconds: Int(remembered))
            host.subtitleDelay = subtitleDelayValue
        } else if subtitleDelay != .null {
            vm.send(.carriedSubtitleDelay(milliseconds: Int64(subtitleDelay.milliseconds)))
        }
        if audioDelay != .null { vm.send(.carriedAudioDelay(milliseconds: Int64(audioDelay.milliseconds))) }
        observing = Task { @MainActor [weak self] in
            guard let model = self?.model else { return }
            await model.observe()
        }
        watchFailure()
        if !url.isFileURL { watchBreak(url) }
    }

    /// The settings the core decides by: "skip intro and outro automatically" and "next episode automatically".
    static func prefs(_ app: AppModel, networkFavorable: Bool = false) -> PlayerPrefs {
        #if DEBUG
        // A live run pins the choice (`-SwiftlyLiveNextAutomatic YES|NO`): a title's end is then judged the same on every device,
        // whatever its owner chose or synced. The stored choice is never written.
        let chosen = LiveRun.pinnedNextAutomatic ?? app.nextAutomatic
        #else
        let chosen = app.nextAutomatic
        #endif
        // The core itself counts the episodes that started without anyone there and stops after three (`AutoplayChain`).
        let nextAutomatic = chosen
        return PlayerPrefs(
            backSeconds: Int64(app.backSeconds), forwardSeconds: Int64(app.forwardSeconds),
            autoSkip: UserDefaults.standard.bool(forKey: "introAbspannAuto"),
            nextAutomatic: nextAutomatic, networkFavorable: networkFavorable, directPlay: app.alwaysDirectPlay,
            bitrateLimit: Int64(app.bitratesLimit), convertAllowed: app.convertAllowed)
    }

    /// Sends the settings again (the autoplay chain changed while the title runs).
    func refreshPrefs() { model.setPrefs(Self.prefs(app, networkFavorable: networkFavorable)) }

    /// The next episode and the sections of the running title (the lookup after the open or a switch).
    func adopt(next: Item?, sections: [JellyfinKit.Segment]?) {
        if let next { model.setNext(PlayerNext(id: next.id, title: next.name)) } else if sections == nil { model.setNext(nil) }
        if let sections {
            model.setSections(sections.map {
                PlayerSection(kind: Self.kind($0.art), from: $0.from, until: $0.until)
            })
        }
        model.setPrefs(Self.prefs(app, networkFavorable: networkFavorable))
    }

    /// Chapters and the trickplay offer of the running title (the core names the chapter and cuts the preview tile).
    func adopt(chapters: [Chapter]) {
        model.setChapters(chapters.map { PlayerChapter(name: $0.name, from: $0.from) })
    }

    func adopt(trickplay: Trickplay?) {
        model.setTrickplay(trickplay.map {
            PlayerTrickplay(
                width: Int64($0.width), height: Int64($0.height), tilesWide: Int64($0.tilesWide),
                tilesUp: Int64($0.tilesUp), count: Int64($0.count), interval: Int64($0.interval))
        })
    }

    /// The preview tile the core cut for the scrub position.
    var previewNow: PlayerPreview? { model.controls.preview }

    private static func kind(_ art: JellyfinKit.Segment.Art) -> PlayerSectionKind {
        switch art {
        case .unknown: .unknown
        case .ads: .ads
        case .preview: .preview
        case .lookBack: .lookBack
        case .credits: .credits
        case .introSegment: .intro
        }
    }

    /// Wi-Fi or cable without data saver (the screen's network monitor). The core prepares the next episode only on a good network.
    private var networkFavorable = false
    func networkChanged(_ favorable: Bool) {
        guard favorable != networkFavorable else { return }
        networkFavorable = favorable
        model.setPrefs(Self.prefs(app, networkFavorable: favorable))
    }

    /// What the core called for since the last look (`PlayerCalls`: the screens run these, nothing else decides).
    typealias Calls = PlayerCalls
    func takeCalls() -> Calls {
        let calls = model.takeCalls()
        // A subtitle on a transcoded stream: the screen reloads the title like after a quality choice, and the
        // plan it asks for next carries this track (`AppModel.plan` takes the wish).
        if let subtitle = calls.reloadSubtitle, let id = calls.switchTo?.id { app.subtitleWish[id] = subtitle }
        // The reload gets a new model (`startEngine`): the old stream's pause goes to it through the view.
        if calls.reloadPaused { host?.coreReloadPaused = true }
        // The next model (`startEngine`) takes the chain of automatic episodes over from this one.
        if calls.switchTo != nil { app.autoplayRun = model.autoplayRun(); app.autoplayCarry = true }
        return calls
    }

    /// The quality choice as an intent: the core compares with its choice, closes the layer, reloads at the position.
    func chooseQuality(_ limit: Int?) {
        model.setPrefs(Self.prefs(app, networkFavorable: networkFavorable))
        model.send(.quality(limit: limit.map(Int64.init)))
    }

    /// The model of a title reloaded after a quality choice says when the original plays.
    func afterQualitySwitch() { model.afterQualitySwitch() }

    /// The stream this model replaces was paused when the core reloaded it: pause once loaded.
    func startPaused() { model.startPaused() }

    /// The screen got no plan for the switch the core asked for: the core puts the old title back (a no-op when it
    /// asked for nothing, so a switch the screen started on its own is not touched).
    /// Someone is there (a press or touch the core does not see as an intent): the chain of automatic episodes starts again.
    /// On "Schaust du noch?" it is not the answer: closing it must not start the next episode. Only play is (`goOn`).
    func present() { if !asks { model.present() } }

    /// The app lost the screen (Apple TV asleep): no episode starts by itself until someone presses.
    func screenLost() {
        model.screenLost()
        // A switch is under way: the next model takes its run number from `app.autoplayRun`, copied before the screen
        // went. Hold it too, or the new episode would count on from a number nobody is there for any more.
        if app.autoplayCarry { app.autoplayRun = model.autoplayRun() }
    }

    /// The chain of automatic episodes for the title that plays now.
    func autoplayRun() -> UInt8 { model.autoplayRun() }

    func closing() -> PlayerClosing { model.closing() }

    func switchFailed() {
        app.autoplayCarry = false
        // No new model comes: the old title is put back by the core, nothing is left to carry over.
        host?.coreReloadPaused = false
        model.switchFailed()
    }

    /// The press on the offer and the dismissal (Back on the card/button) as core intents, so its countdown stops too.
    /// The core's chapter list. Reading the position here ties a view's body to the clock, so the running chapter follows.
    var chapterList: PlayerChapters { _ = model.transport.position; return model.chapters() }
    /// A chapter row was chosen: the core seeks to its start and closes the panel.
    func jumpToChapter(_ index: Int) {
        model.send(.jumpToChapter(index: UInt32(index)))
        let rows = model.chapters().rows
        let now = rows.first(where: \.current)
        AppLog.writeOut("[Player] Kapitel-Sprung: Zeile \(index + 1) Start \(rows.indices.contains(index) ? rows[index].start : -1) s, läuft nun Kapitel \((now?.index).map { $0 + 1 } ?? 0) ab \(now?.start ?? -1) s")
    }
    func pressOffer() { model.send(.pressOffering) }
    /// "Erneut versuchen" on a failed title: the core loads again (mid-film at the last good second).
    func retry() { model.send(.retry) }
    /// Only while the core shows one: with nothing to close, its `dismiss` goes on to the controls and then the player.
    func dismissOffer() {
        if case .hidden = model.offer { return }
        model.send(.dismiss)
    }

    /// Lock screen, Control Center and headphone buttons: every play/pause command is the opposite of what the
    /// core's transport says now (the system's own word for it is only a suggestion).
    func remoteToggle() { if !goOn() { model.send(.togglePlay) } }

    /// "Schaust du noch?" stands: the episode is over and the core waits for someone. The screen keeps it up to date.
    var asks = false
    /// Play on that question means the next episode; `false` when it does not stand. A plain play would start the ended
    /// episode over. While the switch is on its way the question still stands, and a second press changes nothing.
    func goOn() -> Bool {
        guard asks else { return false }
        AppLog.writeOut("[Kette] weiter")
        model.send(.nextEpisode)
        return true
    }

    /// Where the picture goes, and the AirPlay start decision (live title, picture on this screen, file fits).
    var surface: PlayerSurface { model.surface }
    func surfaceEvent(_ event: PlayerSurfaceEvent) { model.surfaceEvent(event) }
    func airplayStart(source: MediaSource) -> AirPlayStartDecision? {
        guard let data = try? JSONEncoder().encode(source), let json = String(data: data, encoding: .utf8) else { return nil }
        return model.airplayStart(sourceJSON: json)
    }

    // MARK: Old callbacks, fed from the engine's events

    private func tapped(_ event: PlayerEngineEvent) {
        switch event {
        case .state(let state):
            // On the error page the engine's states are the core's doing, not the viewer's.
            if model.transport.phase != .failed {
                switch state {
                case .playing: port.told.engine(plays: true, at: Date().timeIntervalSince1970)
                case .paused: port.told.engine(plays: false, at: Date().timeIntervalSince1970)
                default: break
                }
            }
            switch state {
            case .playing: host?.avRunning(true)
            case .paused, .ended: host?.avRunning(false)
            case .error(let message, _): failed(message)
            default: break
            }
        case .loadFailed(_, let message, _):
            failed(message)
        default:
            break
        }
    }

    private func failed(_ reason: String) {
        guard !failureReported else { return }
        failureReported = true
        host?.avFailed(reason)
    }

    /// The core's own verdict (no picture within 30 s): the screen shows its start error like before.
    private func watchFailure() {
        Task { @MainActor [weak self] in
            while let self, self.host != nil, !Task.isCancelled {
                if self.model.transport.phase == .failed, let failure = self.model.transport.failure {
                    self.failed(failure.text.isEmpty ? failure.header : failure.text)
                    return
                }
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
    }

    private var breakWatch: Task<Void, Never>?
    private var comeBack = PlayerComeBack()
    /// The core's error page stands (kept to notice the moment it comes up).
    private var broken = false
    /// The title had a picture (the engine forgets it with every load).
    private var pictured = false

    /// **A film whose stream broke off plays on where it was once its server answers again** (F-651), unless it was paused:
    /// the core only offers "Erneut versuchen". Also the page of a failed start whose picture came late after all: the film
    /// must not run under it.
    private func watchBreak(_ stream: URL) {
        breakWatch = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                // Asked again after the answer: meanwhile the viewer may have paused, closed or pressed the button.
                if self?.goesOn(at: Date().timeIntervalSince1970) == true, await StreamServer.answers(stream), !Task.isCancelled,
                   self?.goesOn(at: Date().timeIntervalSince1970) == true { self?.playOn() }
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
    }

    /// Follows the core's phase; `true` while a broken film may try again now.
    private func goesOn(at now: Double) -> Bool {
        let failed = model.transport.phase == .failed
        if failed, !broken { port.told.broke(at: now) }
        broken = failed
        if pictureShown { pictured = true }
        let shown: PlayerComeBack.Shown =
            if failed { port.told.plays && pictured ? .broken : .other } else if model.transport.phase == .playing { .plays } else { .other }
        return comeBack.due(shown, at: now) && watched
    }

    /// The viewer left the app (Apple TV): a broken film does not start by itself when they are back.
    func viewerLeft() { port.told.leave() }

    /// Whether anyone can be looking: a locked phone or an app in the background starts nothing by itself, its small window does.
    /// An app on its way back waits until it is in front: the engine first settles what the rest in the background left.
    /// On the Mac a film plays on behind other windows, so it goes on there too.
    private var watched: Bool {
        #if os(macOS) || targetEnvironment(macCatalyst)
        true
        #else
        UIApplication.shared.applicationState == .active || engine?.inSmallWindow == true
        #endif
    }

    private func playOn() {
        comeBack.tried(at: Date().timeIntervalSince1970)
        AppLog.writeOut("[Player] Server antwortet wieder: der Film läuft von selbst weiter ab \(Int(lastGood)) s")
        // Nobody was there for this: the count of episodes in a row stays.
        let run = model.autoplayRun()
        model.send(.retry)
        model.setAutoplayRun(run)
    }

    /// The core's transport (the tick rules run in the core: restoring, since-start, push, leap).
    var transportNow: PlayerTransport { model.transport }

    // MARK: Reads (the engine, as before)

    private var engine: AetherPlayerEngine? { port.current }
    /// The running engine (test seam for the playback bench).
    var runningEngine: AetherPlayerEngine? { engine }

    #if DEBUG
    /// For the running-app matrix (`LiveRun`).
    var liveSubtitleState: [String: Any]? { engine?.liveSubtitleState }
    func debugClockBurst(_ count: Int) { port.debugClockBurst(count) }
    #endif

    var audioIndex: Int? { engine?.audioIndex ?? firstAudio }
    var subtitleIndex: Int { engine?.subtitleIndex ?? firstSubtitle }
    var position: Double { engine?.position ?? startAt }
    var durationSeconds: Double { engine?.durationSeconds ?? 0 }
    var isPlaying: Bool { engine?.isPlaying ?? false }
    var startSettled: Bool { engine?.startSettled ?? false }
    var pictureShown: Bool { engine?.pictureShown ?? false }
    var videoSize: CGSize { engine?.videoSize ?? .zero }
    var lastGood: Double { engine?.lastGood ?? startAt }

    // MARK: Commands (through the core)

    var tempo: Float {
        get { tempoValue }
        set { tempoValue = newValue; model.send(.tempo(tempo: newValue)) }
    }

    // MARK: Hold to fast-forward

    /// The rate while a finger is held on the picture.
    static let holdRate: Float = 2
    private var holdActive = false

    /// The speed the person chose, as the core's menu marks it. The core owns it (a new title resets it),
    /// so it is read from there, never from a copy kept here.
    private var chosenTempo: Float { playerMenu().speeds.first(where: \.selected)?.value ?? tempoValue }

    /// Hold on the picture: the engine runs at `holdRate`, and on release at the chosen speed again.
    /// **Straight to the port, not through the core**: the temporary rate must not become the chosen speed
    /// (menu mark, memory, position estimate). Returns whether the state changed (false: already at
    /// `holdRate` or faster, or nothing to restore).
    @discardableResult
    func holdBoost(_ on: Bool) -> Bool {
        if on {
            let chosen = chosenTempo
            guard !holdActive, chosen < Self.holdRate else { return false }
            holdActive = true
            port.setRate(Self.holdRate)
            AppLog.writeOut("[Player] Halten: \(Self.holdRate)x an (gewaehlt \(chosen)x)")
            return true
        }
        guard holdActive else { return false }
        holdActive = false
        let chosen = chosenTempo
        port.setRate(chosen)
        AppLog.writeOut("[Player] Halten: aus, zurueck auf \(chosen)x")
        return true
    }

    var subtitleDelay: Delay {
        get { subtitleDelayValue }
        set { subtitleDelayValue = newValue; model.send(.subtitleDelay(milliseconds: Int64(newValue.milliseconds))) }
    }

    /// The speed and subtitle-offset rows, all from the core (`PlayerVm.menu`).
    /// The core's player, for the menus' model.
    var playerModel: PlayerModel { model }
    func playerMenu() -> PlayerMenu { model.menu(language: AppCore.language) }

    /// A press on an offset button of the menu: the core adds the step, clamps it, remembers it for the title and
    /// tells the engine; the host only keeps its copy (carried to the next episode) in step.
    func offsetStep(_ stepMs: Int32) {
        model.send(.subtitleOffsetStep(stepMs: stepMs))
        followCoreOffset()
    }

    func offsetReset() {
        model.send(.subtitleOffsetReset)
        followCoreOffset()
    }

    private func followCoreOffset() {
        // Read from the core itself: `model.tracks` is a mirror that follows the core a moment later.
        subtitleDelayValue = Delay(milliseconds: Int(playerMenu().offsetMs))
        host?.subtitleDelay = subtitleDelayValue
    }

    var audioDelay: Delay {
        get { audioDelayValue }
        set { audioDelayValue = newValue; model.send(.audioDelay(milliseconds: Int64(newValue.milliseconds))) }
    }

    func move(to seconds: Double) {
        model.send(.engineSeek(seconds: seconds))
        // A jump on "Schaust du noch?" is an answer. The core counts this seek as the engine's own: the chain would stay held and
        // the episode stop at its end without a word. First the jump, then the answer, or the next episode starts in between.
        if asks { asks = false; model.present() }
    }

    /// A user skip (key, button, double tap) as the core's own intent, so its rules apply (an ended title ignores
    /// Forward, p5-fwd1). The core skips by the seconds it was given at load (`backSeconds` / `forwardSeconds`);
    /// any other amount is not a configured skip and seeks directly. Returns whether the core took it.
    func skip(seconds: Int32) -> Bool {
        if seconds > 0, Int(seconds) == app.forwardSeconds { model.send(.forward); return true }
        if seconds < 0, Int(-seconds) == app.backSeconds { model.send(.back); return true }
        return false
    }

    /// The slider as intents, so the core's own state (`atPush`, preview, hide timer) follows the finger. `scrubEnd`
    /// is the seek itself (same path as `move`), so the screen sends it instead of, not after, a seek.
    func scrubStart() { model.send(.scrubStart) }
    func scrubMove(_ seconds: Double) { model.send(.scrubMove(seconds: seconds)) }
    func scrubEnd(_ seconds: Double) { model.send(.scrubEnd(seconds: seconds)) }
    func pause() { model.send(.enginePause) }
    /// The sleep timer is the core's: the shell only sends the choice and shows what the core holds.
    func sleep(minutes: UInt32?) { model.send(.sleep(minutes: minutes)) }
    var sleepMinutes: UInt32? { model.controls.sleepMinutes }
    var sleepDeadlineMs: Int64? { model.controls.sleepDeadlineMs }
    func resume() { model.send(.enginePlay) }
    func volume(_ percent: Int) { model.send(.volume(percent: Int32(percent))) }
    func fill(_ on: Bool) { picture(on ? .fill : .original) }
    func picture(_ mode: PlayerPictureMode) { model.send(.picture(mode: mode)) }
    func place(in bounds: CGRect) {
        port.place(PlayerRect(x: bounds.origin.x, y: bounds.origin.y, width: bounds.width, height: bounds.height))
    }
    func subtitleLiftChanged(spring: Spring?) { port.subtitleLiftChanged(spring: spring) }
    func switchAudio(to index: Int) { model.send(.selectAudio(index: Int64(index))) }

    /// The engine answers through the next `tracks` event if it cannot show the track (the port says so), so the
    /// answer here is optimistic; the core keeps the track lists and the reports right.
    @discardableResult func selectSubtitle(_ index: Int) -> Bool {
        model.send(.selectSubtitle(index: Int64(index)))
        return true
    }

    /// What must not be taken away by the end of the title (open menu, marker on the bar, a group's choice of the next
    /// episode): the core closes the player at the end only without it. Told once per change.
    private var keptOpen = false
    func keepOpen(_ on: Bool) {
        guard on != keptOpen else { return }
        keptOpen = on
        model.send(.keepOpen(on: on))
    }

    /// The screen is closing for good: the core learns it before the engine goes (it reports the one stop and ends
    /// every later report). After the core's own close at the end of a title it only takes the last picture away.
    /// Not part of an episode switch, which stops the old backend with `stop(resetDisplay:)` only.
    func close() { model.send(.close) }

    func stop(resetDisplay: Bool) {
        observing?.cancel()
        breakWatch?.cancel()
        port.tap = nil
        port.stop(resetDisplay: resetDisplay)
        driver.finish()
        app.coreReleased(ownedKey)
    }

    #if os(iOS) || os(macOS)
    var pipPossible: Bool { engine?.pipPossible ?? false }
    func startPiP() { port.pip(.start) }
    func stopPiP() { port.pip(.stop) }
    func refreshPiP() { port.pip(.refresh) }
    #endif
}

extension VLCPlayerView {
    /// What the core shows for the running title (position, leap, picture, running), with the identity of the
    /// backend so the screen can ignore the old title's model while an episode switch is in flight.
    /// `nil` when the old way plays (`-alterWiedergabeweg`).
    var coreTransport: (id: ObjectIdentifier, value: PlayerTransport)? {
        guard let core = avEngine as? CorePlaybackBackend else { return nil }
        return (ObjectIdentifier(core), core.transportNow)
    }
}

extension CorePlaybackBackend {
    /// What the core offers now (nothing, a button, the "Next episode" card with its fill).
    var offerNow: PlayerOffer { model.offer }
}

extension VLCPlayerView {
    /// **The one place the screens take the card from.** What the screen's `OfferingLayer` is fed with while the core
    /// plays the title: the card is open exactly when the core's offer is the card (the core's rule: an outro to the end
    /// of the file opens it with the outro; every other episode, long or short, shows it for the last seven seconds),
    /// with the fill the core runs (`SectionLogic.countdown(position:duration:)`, the same seven seconds or what is left of
    /// the file). The skip buttons stay the sections' rule (`base`). `nil` when the old way plays: the screen then keeps its
    /// own rule.
    func coreOfferFeed(base: ButtonOffering, position: Double, duration: Double)
        -> (offering: ButtonOffering, cardDue: Bool, countdown: Double)? {
        guard let core = avEngine as? CorePlaybackBackend else { return nil }
        let countdown = SectionLogic.countdown(position: position, duration: duration)
        guard case .card = core.offerNow else { return (base, false, countdown) }
        return (.nextEpisode, true, countdown)
    }

    /// What the screen counts as offered: "Next episode" as soon as the core offers it, else the sections' rule (`base`). That
    /// rule alone knows nothing of the last seven seconds of an episode of five minutes or less without an outro, and a
    /// screen that shows the card only while its own rule offers something kept it hidden there (F-317).
    func coreOffering(base: ButtonOffering) -> ButtonOffering {
        switch (avEngine as? CorePlaybackBackend)?.offerNow {
        case .card, .button(_, nextEpisode: true): .nextEpisode
        default: base
        }
    }

    /// `true` when the core decides auto skip and the next episode for this title (so the screen must not).
    var coreDecides: Bool { avEngine is CorePlaybackBackend }
    func coreAdopt(next: Item?, sections: [JellyfinKit.Segment]?) {
        if let next { corePendingNext = next }
        if let sections { corePendingSections = sections }
        (avEngine as? CorePlaybackBackend)?.adopt(next: next, sections: sections)
    }
    /// A new episode starts: what was found for the old one is void.
    func coreForgetLookup() { corePendingNext = nil; corePendingSections = nil; corePendingChapters = nil; corePendingTrickplay = nil }
    func coreNetworkChanged(_ favorable: Bool) { (avEngine as? CorePlaybackBackend)?.networkChanged(favorable) }
    func coreRefreshPrefs() { (avEngine as? CorePlaybackBackend)?.refreshPrefs() }
    func coreTakeCalls() -> CorePlaybackBackend.Calls? { (avEngine as? CorePlaybackBackend)?.takeCalls() }
    func coreKeepOpen(_ on: Bool) { (avEngine as? CorePlaybackBackend)?.keepOpen(on) }
    /// The plan for the switch the core asked for did not come: the old title plays on (see `CorePlaybackBackend.switchFailed`).
    func corePresent() { (avEngine as? CorePlaybackBackend)?.present() }
    /// The core's chain of automatic episodes for the title that plays now (0 when no core model is there).
    func coreAutoplayRun() -> UInt8 { (avEngine as? CorePlaybackBackend)?.autoplayRun() ?? 0 }
    /// The place to report for a title the screen shows at `position`, and whether it may count as finished. On a broken
    /// stream the core decides: a jump that never showed a picture is neither watched nor finished.
    func coreClosing(at position: Double) -> PlayerClosing {
        let own = PlayerClosing(seconds: position, counts: true)
        guard let closing = (avEngine as? CorePlaybackBackend)?.closing(), !closing.counts else { return own }
        return closing
    }
    func coreViewerLeft() { (avEngine as? CorePlaybackBackend)?.viewerLeft() }
    func coreScreenLost() { (avEngine as? CorePlaybackBackend)?.screenLost() }
    func coreSwitchFailed() { (avEngine as? CorePlaybackBackend)?.switchFailed() }
    func coreChooseQuality(_ limit: Int?) { (avEngine as? CorePlaybackBackend)?.chooseQuality(limit) }
    func coreAdopt(chapters: [Chapter]) {
        corePendingChapters = chapters
        (avEngine as? CorePlaybackBackend)?.adopt(chapters: chapters)
    }
    func coreAdopt(trickplay: Trickplay?) {
        corePendingTrickplay = trickplay
        (avEngine as? CorePlaybackBackend)?.adopt(trickplay: trickplay)
    }
    /// The core's scrub preview tile: `nil` when the old way plays (the screen then computes it), `.some(nil)` for none.
    var corePreview: PlayerPreview?? { (avEngine as? CorePlaybackBackend).map { $0.previewNow } }
    var coreChapters: PlayerChapters? { (avEngine as? CorePlaybackBackend)?.chapterList }
    func coreJump(toChapter index: Int) { (avEngine as? CorePlaybackBackend)?.jumpToChapter(index) }
    func corePressOffer() { (avEngine as? CorePlaybackBackend)?.pressOffer() }
    func coreDismissOffer() { (avEngine as? CorePlaybackBackend)?.dismissOffer() }
    func coreAsks(_ on: Bool) { (avEngine as? CorePlaybackBackend)?.asks = on }
    func coreGoOn() -> Bool { (avEngine as? CorePlaybackBackend)?.goOn() ?? false }
    func coreRemoteToggle() { (avEngine as? CorePlaybackBackend)?.remoteToggle() }
    func coreSleep(_ minutes: Int?) { (avEngine as? CorePlaybackBackend)?.sleep(minutes: minutes.map(UInt32.init)) }
    var coreSleepMinutes: UInt32? { (avEngine as? CorePlaybackBackend)?.sleepMinutes }
    var coreSleepDeadlineMs: Int64? { (avEngine as? CorePlaybackBackend)?.sleepDeadlineMs }
    func coreSurfaceEvent(_ event: PlayerSurfaceEvent) { (avEngine as? CorePlaybackBackend)?.surfaceEvent(event) }
    func coreAirplayStart(source: MediaSource) -> AirPlayStartDecision? { (avEngine as? CorePlaybackBackend)?.airplayStart(source: source) }
}

/// **The one start timeout**: no picture after this many seconds is a failed start, for the engine watchdog and the
/// screen's start veil alike. The core's `START_WATCHDOG_SECONDS` (swiftly-playback) is pinned to the same number by a test.
enum PlayerStartTimeout {
    static let seconds = 30
}

extension VLCPlayerView {
    /// The core's retry for the title it plays; nothing on the old way.
    func coreRetry() { (avEngine as? CorePlaybackBackend)?.retry() }
}

extension PlayerPhase {
    /// A stall after the first picture: the loader takes the play/pause spot.
    var stalls: Bool { if case .waiting = self { true } else { false } }
    /// The stall lasts (the core's 8 s): the connection hint joins the loader.
    var stallsLong: Bool { self == .waiting(stall: .hint) }
}
