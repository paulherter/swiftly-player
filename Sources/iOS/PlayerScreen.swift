import JellyfinKit
import SwiftlyCore
import OSLog
import SwiftUI
import SwiftlyDesign
import VideoToolbox
import AVFAudio

/// The player.
///
/// Layout: controls centered between the title bar and the scrubber, with a
/// scrim behind them so white symbols stay visible in bright scenes.
/// Double-tap left/right seeks, a single tap toggles the controls.
struct PlayerScreen: View {
    let model: AppModel
    let startAt: Double
    /// Live mode: the channel the live session plays instead of a title. The picture is the live store's surface, the menus are
    /// the live player's; everything that belongs to a title (seeking, chapters, next episode, progress, segments, preview
    /// images) stays out.
    let live: LiveStore?
    private var isLive: Bool { live != nil }
    /// Display only: built once ahead by ``FirstOpenPrewarm``; every entry that starts, loads, reports or touches
    /// shared state returns at once, and no video surface is made.
    private var prewarm = false
    /// The frame this page was shown in.
    private final class Home { weak var frame: PlayerFrame? }
    @State private var home = Home()

    @Environment(\.dismiss) private var dismiss
    /// `.regular` means portrait on iPhone.
    @Environment(\.verticalSizeClass) private var heightClass
    /// With VoiceOver or Switch Control the controls stay visible: someone who
    /// cannot see them could not find them again after they fade out, since the
    /// surface underneath has no button to bring them back.
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOverAn
    @Environment(\.accessibilitySwitchControlEnabled) private var toggleAn

    // Current title; changes when switching to the next episode.
    @State private var item: Item
    /// The sheet behind "Problem melden" in the settings layer.
    @State private var seerrMenu = SeerrTitleMenu()
    /// The Seerr account has been read (the core's `titleMenu()` knows the rights only after that read).
    @State private var seerrRead = false
    @State private var plan: PlaybackPlan

    @State private var surface: VLCPlayerView?
    /// Counts only while the badge is on, see `TechBadge`.
    @AppStorage("technikschild") private var techBadge = false
    @State private var playValues: PlayValues?
    /// Counts how often CoreAnimation actually calls us; runs only while the badge is on.
    @State private var screenTick = ScreenTick()
    /// Fill the screen instead of showing the whole picture. Persists across episodes;
    /// whoever removes the bars once usually wants that afterwards too.
    @State private var pictureMode = PictureModeStore.load()
    /// Keeps a single drag gesture from toggling several times.
    @State private var zoomAlreadySwitched = false

    /// The core's phase for the title it plays (`PlayerTransport.phase`): after the first picture it carries the stall
    /// (`.waiting`: the loader at the play/pause spot, from 8 s with the connection hint) and the failure of a stream
    /// that broke off (`.failed`: the status page over the dimmed last picture). Stays `.loading` on the old way.
    @State private var phase: PlayerPhase = .loading
    /// Currently playing in the small window.
    @State private var smallWindow = false
    @State private var firstImagePresent = false
    /// Start failed (VLC error or timeout without a picture). The start scrim
    /// then shows "Das startet nicht" with two ways out.
    @State private var startFailed = false
    /// Counts start attempts; keyed into the timeout so "try again" restarts it.
    @State private var startAttempt = 0
    /// The picture is currently being sent as a card to another device.
    @State private var handoverRuns = false
    /// Is a rotation applied on open? Must be known beforehand: if the orientation
    /// is already right, no transition fires at all.
    @State private var rotationWaits = false
    @State private var rotationReady = false
    /// When the rotation was requested, only to measure its duration on device.
    /// The simulator reports 300 ms animation time and 349 ms until `completion`;
    /// this logs whether a phone does the same.
    @State private var rotationRequested: Date?
    @State private var sinceStart = Date()
    /// "Skip intro and outro automatically" (settings). Off by default.
    @AppStorage("introAbspannAuto") private var autoSkip = false
    /// Sections already skipped on their own in this episode (by start second): once
    /// per section, so rewinding into one does not jump again.
    /// Once per title: apply the track preselection.
    @State private var tracksSet = false
    /// The server has been told this title started.
    /// Reset on episode change, see `PlaybackTick.newTitle`.
    @State private var startReported = false
    /// Incremented on every title change. The loop then resets its state via
    /// `PlaybackTick.newTitle`; doing it by hand would also work, but then the
    /// rule would live in two places again.
    @State private var titleSwitch = 0
    /// Start position of an episode from the episode list, until the loop has picked up the switch.
    @State private var startPostSwitch: Double?
    @State private var hint: String?
    /// "Schaust du noch?" stands with the controls until it is answered (`PlaybackTick.asksToGoOn`).
    @State private var question: String?

    /// Position and duration live in the clock, not in `@State`: the screen's body never reads them (see ``PlaybackClock``).
    @State private var clock: PlaybackClock
    private var position: Double {
        get { clock.position }
        nonmutating set { clock.position = newValue }
    }
    private var duration: Double {
        get { clock.duration }
        nonmutating set { clock.duration = newValue }
    }
    /// The running offer, stored once and refreshed when its inputs change (see `refreshOffering`), not recomputed per read.
    @State private var offering: ButtonOffering = .nobody
    @State private var running = true
    /// **The tap's wish, until the engine confirms it.** The button flips the moment it is tapped (`togglePlaying`); the
    /// engine's report (`runsReported`) is the truth and overwrites it, so a failed pause rolls the button back. While the
    /// wish is open the half-second tick keeps its hands off `running`: it would otherwise read the engine's old state in
    /// the ~40 ms before the report and flip the button back for one tick. A wish nobody confirms expires after a second.
    @State private var runWish: RunWish?
    private struct RunWish { let on: Bool; let at: Date; var open: Bool { Date().timeIntervalSince(at) < 1 } }
    /// Live: the channel list sheet (the bar's first button).
    @State private var atPush = false
    /// The relative seek by swiping across the picture (``RelativeSeek``).
    @State private var swipeSeek: SwipeSeekPhase = .idle
    @GestureState private var swipeTouching = false
    @State private var swipeArea: CGSize = .zero
    private enum SwipeSeekPhase { case idle, refused, engaged(from: Double) }
    @State private var scrubThrottle = ScrubThrottle()
    @State private var controlsVisible = true
    /// A pointer is over the player (see `onContinuousHover`).
    @State private var pointerInside = false
    /// Where the pointer was at the last hover phase that counted (see `onContinuousHover`).
    @State private var lastPointer: CGPoint?
    /// Top edge of the footer (timeline) in window coordinates, measured: the subtitles keep above it while the controls are up.
    @State private var footerTop: CGFloat?
    /// Does the control layer still accept taps? Stays set while fading out until
    /// the fade is done, see `controlsGripBarCatchUp`.
    @State private var controlsGripBar = true
    @State private var lastTap: Date?
    /// Finger or pointer: what the last press on the picture was (`PlayerPress`).
    @State private var pressSource = PlayerPressSource()
    /// The clicks on the picture; only the Mac counts them (`PlayerClicks`).
    @State private var clicks = PlayerClicks()
    /// Is a seek chain running (double tap and every further quick tap on the same side)?
    @State private var inSeekChain = false
    @State private var lastPage = 0

    /// Visible means: wanted, picture is up, no menu in front.
    ///
    /// Not on tvOS: `AVPlayerViewController` provides the controls there, and two
    /// stacked control layers would hit each other.
    /// **Hittable while they fade.** SwiftUI does not hit-test a view whose opacity is 0, and the model value is 0 from the
    /// first frame of the fade-out: a tap on the episodes button during the 340 ms fade went nowhere (test
    /// `testFolgenDuringFadeOut`). While the grip still holds, the fade ends just above
    /// `SwiftlyPresence.gone` (0.01) instead of at 0, so nothing is left to see when the grip goes.
    private var fadeFloor: Double { controlsGripBar ? 0.012 : 0 }

    private var controlsPresent: Bool {
        scrimPresent && !layerOpen
    }

    /// **The top bar (title, context line, capsule, X) is one thing from the first frame to playback.**
    /// Everything in it is known before the stream answers, so it is already up over the start veil and simply stays
    /// when the picture arrives: no fade out and in, no move. Only the centre (loader, then play/pause) and the footer
    /// wait for the picture (`controlsPresent`). While the rotation to landscape is still running it waits too, the
    /// same rule the veil's X had, so it never sits at the portrait position first.
    ///
    /// The rule itself (the bar is up whenever the controls are wanted, the veil included) is the core's
    /// (`playerTopBarUp`, `playerVeilUp`); what stays here is this screen's own state: small window, AirPlay, an open
    /// layer, the episode switch card and the rotation.
    private var topBarPresent: Bool {
        guard playerTopBarUp(controlsWanted: controlsVisible), !smallWindow, airplayPlan == nil, !layerOpen else {
            return false
        }
        let veilOnScreen = playerVeilUp(pictureShown: imageFree, failed: false) && cardsSwitch == nil
        return imageFree || (veilOnScreen && (!rotationWaits || rotationReady))
    }

    /// The start veil is up: the controls' idle timer does not run (the core's rule, `playerVeilUp`).
    private var veilHoldsControls: Bool { playerVeilUp(pictureShown: imageFree, failed: false) }

    /// Restarts the idle task of the controls: on every mark, and when the picture becomes free (the four seconds
    /// start from the picture, not from the open).

    /// One of the three layers: audio & subtitles, episodes, settings.
    private var layerOpen: Bool { openLayer != nil }

    /// Is something on screen that follows the position? Otherwise the full tick (`observe`) is enough.
    private var timeVisible: Bool {
        scrimPresent || layerOpen || offeringPresent || cardsSwitch != nil
            || techBadge || atPush || !firstImagePresent
    }

    /// **The offer button at the bottom right**: one rule whether or not the controls
    /// are open. Skip shows for the first six seconds of the segment, afterwards only
    /// with the controls (`OfferingLayer.buttonDuration`); the "next episode" card shows
    /// while the controls are closed (`OfferingLayer.display`), and with the controls
    /// open the normal button takes its place.
    private var offeringPresent: Bool {
        // Yields to the preview above the bar while scrubbing.
        guard offering.visible, imageFree, !layerOpen, !smallWindow, !atPush,
              airplayPlan == nil, !switches else { return false }
        // A menu counts like open controls: the card steps aside, the button stays (dimmed) and the countdown waits (design frame 16).
        return layer.display.visible || ((controlsPresent || menu.isOpen) && offering == .nextEpisode && !PlayerNextButton.hidden)
    }

    /// The scrim sits on the picture: with the controls open, and while the
    /// next-episode card is up so that it reads in the foreground.
    private var dimmed: Bool {
        scrimPresent || (cardPresent && cardsSwitch == nil)
    }

    /// The next-episode card is showing (or currently zooming).
    private var cardPresent: Bool {
        cardsSwitch != nil || (offeringPresent && countdownShare != nil)
    }

    /// The button at the bottom right, but not while the card is there.
    private var buttonPresent: Bool {
        offeringPresent && countdownShare == nil && cardsSwitch == nil
    }

    /// The pill that only comes with the controls waits like them for the second click (`PlayerClicks`); one that stood there
    /// by itself is hit at once.
    private var buttonHittable: Bool {
        buttonPresent && (layer.display.visible || !clicks.holdsButtons)
    }

    /// Springs of the draft, critically damped (``EpisodeCard``).
    private static func spring(_ omega: Double) -> Animation {
        if Theme.motionReduced { return Theme.fadeReduced }
        let f = EpisodeCard.spring(omega)
        // lint-motion: allow EpisodeCard spec (JellyfinKit, shared with Android)
        return .interpolatingSpring(mass: 1, stiffness: f.stiffness, damping: f.damping)
    }

    private var countdownShare: Double? {
        if case let .card(share) = layer.display { return share }
        return nil
    }

    /// **The dimming stays under the playback menu.**
    ///
    /// It used to hang off `!zeigeEinstellungen`, so it was gone under the sheet and
    /// had to fade back in on close. During that window undimmed video showed,
    /// brighter than before *and* after.
    ///
    /// Visually this changes nothing while the sheet is open: at 0.97 opacity it covers
    /// everything below anyway. Header, footer and center controls still yield, since
    /// they would shine through the sheet (see below).
    private var scrimPresent: Bool {
        playerMiddleUp(controlsWanted: controlsVisible, veilUp: playerVeilUp(pictureShown: imageFree, failed: false))
            && !smallWindow && airplayPlan == nil && !brokeOff
    }

    /// The stream broke off after its first picture: `midFailure` brings its own dim and buttons, so the controls' dim, centre
    /// and footer stay away (F-259: they lay over the page). The top bar with the X stays.
    private var brokeOff: Bool {
        guard !isLive, firstImagePresent, case .failed = phase else { return false }
        return true
    }

    /// **The picture is free once it is still and correctly oriented.**
    ///
    /// Since the player opens paused and jumps immediately, the first frame arrives at
    /// about +0.9 s. The rotation to landscape takes 300 ms and only starts with
    /// `onAppear`; before, the first second of the film's start masked it.
    ///
    /// `rotationReady` comes from `RotationListener`, i.e. the transition coordinator, the
    /// only signal that reports the **end** of the rotation. Geometry and
    /// `interfaceOrientation` jump to the final values after about thirty
    /// milliseconds and are no use for this (measured, see `RotationListener`).
    ///
    /// Without an expected rotation the condition is exactly the old one.
    private var imageFree: Bool {
        (isLive ? livePictureShown : firstImagePresent) && (!rotationWaits || rotationReady)
    }

    /// Live: the picture is there once the session plays and the engine has drawn a frame (the core's `waitingForPicture`).
    /// **Keyed on the phase, latched on the first frame.** A short rebuffer flips `waitingForPicture` while playing;
    /// following it remounted the veil and its loader on every flip (the stutter). Only a new tune (phase leaves
    /// `.playing`) brings the veil back.
    @State private var liveFrameSeen = false
    private var livePictureShown: Bool {
        guard let live, case .playing = live.phase else { return false }
        return liveFrameSeen || !live.waitingForPicture
    }

    /// The failed state's heading, for the one VoiceOver announcement.
    private var errorTitle: String {
        if let live, let failure = liveFailure { return live.failureText(failure).text }
        return String(localized: "Das startet nicht")
    }

    /// Live: the tune failed; the veil then shows the core's words and a retry.
    private var liveFailure: LiveTuneFailure? {
        guard let live, case .failed(_, let failure) = live.phase else { return nil }
        return failure
    }

    /// Observes whether audio was switched to an AirPlay device.
    @State private var remoteTarget = RemoteTarget()
    /// Set while the movie plays on the TV via `AVPlayer`.
    @State private var airplayPlan: PlaybackPlan?
    /// The position where VLC handed over.
    @State private var airplayOff: Double = 0
    @State private var jumpDisplay: (bearing: Int, seconds: Int)?
    /// Clears the seek indicator; per seek, so in a seek chain the first tap does not remove the indicator of the last.
    @State private var jumpDisplayTask: Task<Void, Never>?
    @State private var handOverTask: Task<Void, Never>?
    @State private var switchTask: Task<Void, Never>?
    @State private var cardGuardTask: Task<Void, Never>?
    @State private var cardHandOverTask: Task<Void, Never>?
    /// Fetches the plan for AirPlay. Cancellable: whoever switches back or closes the
    /// player before the server answers would otherwise still get switched to the TV.
    @State private var airplayTask: Task<Void, Never>?

    /// Count the triggers per direction, so the button rotates a bit further on every press instead of once.
    @State private var tickBack = 0
    @State private var tickPre = 0
    /// The controls' idle clock. Its mark is not state of this screen: a menu opening or closing restarts the clock without
    /// re-evaluating the whole player (a full pass cost 40 to 100 ms frames on every open and close).
    @State private var hideClock = PlayerHideClock()
    /// A seek where VLC has not arrived yet; until then the timeline shows the target.
    /// The rule lives in `PlaybackTick.Jump`.
    @State private var leap: PlaybackTick.Jump?
    /// The card's fill as a continuous motion (`FillClock`).
    @State private var fillClock = FillClock()

    @State private var openLayer: PlayerLayer?
    /// The boxes behind "Ton & Untertitel" and "Optionen" (the other layers stay as they are).
    @State private var menu = PlayerMenuSession()
    #if targetEnvironment(macCatalyst)
    /// The app's own volume behind the speaker button (F-576).
    @State private var macVolume = PlayerMacVolume()
    #endif
    @State private var menuAnchors = PlayerMenuAnchors()
    /// The season list that hangs from the season button of the open Folgen box: a second box over the first (the Folgen box
    /// itself is a kind of `menu`, so one menu turns into it like into any other).
    @State private var seasonMenu = PlayerMenuSession()
    private var folgenOpen: Bool { menu.isOpen && menu.kind == .folgen }
    /// The seasons of the running series: the episodes panel fills it, the season box reads it.
    @State private var seasonPicker = SeasonPicker()
    /// "Bildschirm sperren": every touch is swallowed until it is held.
    @State private var screenLocked = false
    /// Hold on the picture: 2x while the finger stays down (`holdFast`). The speed itself is not touched, see
    /// `CorePlaybackBackend.holdBoost`.
    @State private var holdBoost = false
    @GestureState private var holding = false
    @State private var holdEnded: Date?
    /// Counts up to open the system AirPlay list (the menu's AirPlay row).
    @State private var airPlayShow = 0
    /// The subtitle search opens from the menu's magnifier.
    @State private var searchFirst = false
    /// The most recently opened layer; stays on close so the title also lies above
    /// the episodes during their fade-out.
    @State private var lastOpened: PlayerLayer?
    /// The next plan comes from a quality choice, for the hint.
    @State private var qualitySwitched = false
    /// No button for this in the player anymore; kept for the lock screen and Control
    /// Center, which want a rate reported.
    @State private var tempo: Float = 1.0
    /// Preview images while scrubbing (Jellyfin trickplay).
    @State private var trickplay = TrickplayImages()
    /// Comes from the settings, no longer from the player.
    @AppStorage("querformatFest") private var landscapeFixed = true

    @State private var nextEpisode: Item?
    /// The card was tapped: the core's switch that follows is a card switch (zoom).
    @State private var cardTapped = false
    /// Intro, recap, outro; empty if the server knows nothing.
    ///
    /// With an empty list **nothing** changes from before: the remaining-time rule
    /// alone decides when "next episode" appears.
    // Spelled out as `JellyfinKit.` because `Abschnitt` is already a view in `BrowseViews.swift`.
    @State private var sections: [JellyfinKit.Segment] = []
    /// The file's chapters; they split the bar. Empty: one piece.
    @State private var chapter: [Chapter] = []
    /// "Skip intro" and "next episode" above the picture without the controls
    /// having to open. What applies when is in `OfferingLayer`. The next-episode
    /// card waits while the controls are open; it is dismissed with the X or a swipe
    /// (``EpisodeNextLayer``).
    @State private var layer: OfferingLayer = {
        var e = OfferingLayer()
        e.cardWaitsControls = true
        return e
    }()
    /// Mirrors the latch of `episodesSwitch` for the view.
    @State private var switches = false
    /// Episode change motion: the old picture shrunk and dimmed, the blur the new one comes in from, the id it left, and the head's 3 s.
    @State private var changeShrunk = false
    @State private var changeBlur: CGFloat = 0
    @State private var changeFrom = ""
    @State private var headFlash = false
    @State private var headTask: Task<Void, Never>?
    /// Plan and file start of the next episode, fetched in the last minutes.
    @State private var preparation = EpisodePreparation()
    /// Since when the next episode is being loaded, for the switch time in the log.
    @State private var switchStart: Date?
    /// **The next-episode card** (``EpisodeCard``, variant C): held while it zooms
    /// into the picture, with the episode and countdown state from before, so nothing
    /// flashes when the switch removes the offer.
    @State private var cardsSwitch: CardsSwitch?
    @State private var cardsEpisode: Item?
    @State private var cardsClock: FillClock?
    @State private var cardsZoom: Double = 0
    @State private var cardImage: Double = 1
    /// The last visible offer: the button keeps its label while fading out instead of dropping out of the tree empty.
    @State private var shownOffering: ButtonOffering = .nobody

    /// Can be turned off in the measuring run (`Wechsellauf -ohnevorpuffer`) to compare the switch time with and without.
    private var prebufferAllowed: Bool {
        #if DEBUG
        return !SwitchRun.withoutPrebuffer
        #else
        return true
        #endif
    }
    @State private var episodesSwitch = EpisodeSwitch()
    /// Lock screen, Control Center, headphone buttons and calls.
    @State private var hub = PlaybackHub()

    /// Width of the window. In split screen only 320 remain, and a control layer
    /// built for 844 runs off the screen.
    @State private var windowWidthValue: CGFloat = 0
    /// The window's safe area, for the header's grid (`PlayerMetric.headTop`): the X sits where the menu's X sits.
    @State private var safeInsets = EdgeInsets()

    /// **Watch together.** Set on open when the title is the one the group is
    /// watching. The group itself is held by ``SharedModel``.
    @State private var sharedAn = false
    /// The group's title has a next episode. Nobody advances by themselves there, someone picks it for all in the player:
    /// its end does not close the player.
    @State private var groupHasNext = false
    @State private var bridge = SharedPlayer()
    private var gemeinsam: SharedModel { .shared }
    /// Is this player currently in a group? Then pause, resume and seek go as a
    /// request to the server, not to VLC.
    private var inGroup: Bool { sharedAn && gemeinsam.group != nil }

    /// From here on the controls move closer together.
    private var narrow: Bool { windowWidthValue > 0 && windowWidthValue < 500 }

    /// In a window, the iPadOS traffic lights sit over the top left corner, where
    /// the close button is.
    ///
    /// The player must account for this itself: it is a `fullScreenCover` and does not
    /// hang under `MainView`, so that view's safe-area inset never reaches it.
    private var inWindow: Bool {
        WindowButtons.inWindow(windowWidthValue: windowWidthValue)
    }

    /// Tracks sent by another device with the first title, see ``PlayRequest/tracks``.
    private let ordered: (itemID: String, tracks: TrackIndices)?
    /// The subtitle the search added to this title: the core names its stream index, the reload starts with it switched on.
    @State private var searchedSubtitle: (itemID: String, index: Int)?

    init(model: AppModel, item: Item, plan: PlaybackPlan, startAt: Double,
         tracks: TrackIndices? = nil) {
        self.model = model
        self.startAt = startAt
        self.live = nil
        self.ordered = tracks.map { (item.id, $0) }
        // Do not start at zero: otherwise the slider briefly sits at the start and visibly jumps forward once the stream has its position.
        _clock = State(initialValue: PlaybackClock(position: startAt))
        _item = State(initialValue: item)
        _plan = State(initialValue: plan)
    }

    /// Display only, for ``FirstOpenPrewarm``: a stand-in title, no surface, nothing starts.
    init(prewarmModel model: AppModel) {
        self.init(model: model, item: Item(id: "prewarm", name: "", type: "Episode"),
                  plan: PlaybackPlan.fromSlab(URL(string: "about:blank")!, container: nil), startAt: 0)
        prewarm = true
    }

    /// Live mode: the player of the open live session. The channel list is the first button of the bar.
    init(model: AppModel, live: LiveStore) {
        self.model = model
        self.startAt = 0
        self.live = live
        self.ordered = nil
        _clock = State(initialValue: PlaybackClock(position: 0))
        _item = State(initialValue: Item(id: "live", name: "", type: "TvChannel"))
        _plan = State(initialValue: PlaybackPlan.fromSlab(URL(string: "about:blank")!, container: nil))
        _surface = State(initialValue: live.surface)
    }

    /// The artwork behind the backdrop: the title's landscape image, else its poster.
    private var backdropURL: URL? {
        model.playerBackdropURL(item, fallback: model.landscapeImageURL(for: item, width: 320)
                                ?? model.imageURL(for: item, maxHeight: 320, portrait: true))
    }

    /// Covers the time until VLC outputs the first frame and the stream is at its
    /// position.
    ///
    /// The blurred, dimmed artwork stands under the loader (the same ground as in portrait), so a long start is not a
    /// black wall.
    private var startScrim: some View {
        ZStack(alignment: .top) {
            ZStack {
                Color.black
                if !isLive, !startFailed, liveFailure == nil { PlayerBackdrop(url: backdropURL, stand: model.playerBackdropStand(item)) }
                if !startFailed, liveFailure == nil { Loader() }
            }
            .ignoresSafeArea()
            .modifier(PlayerErrorGround(failed: liveFailure != nil || startFailed, title: errorTitle))
            .allowsHitTesting(false)
            // **A timeout instead of endless black.** If no picture arrives after `PlayerStartTimeout` seconds
            // (a NAS that has to spin up takes longer than 10), the start has failed. Runs
            // only while the scrim is up; a new attempt restarts it.
            .task(id: startAttempt) {
                guard !prewarm else { return }
                try? await Task.sleep(for: .seconds(PlayerStartTimeout.seconds))
                guard !isLive, !Task.isCancelled, !firstImagePresent, !startFailed,
                      airplayPlan == nil, !smallWindow else { return }
                AppLog.writeOut("[Player] Start gescheitert: \(PlayerStartTimeout.seconds) s ohne erstes Bild")
                startFailed = true
            }

            if let live, let failure = liveFailure {
                let text = live.failureText(failure)
                SwiftlyStatusPage(.error, symbol: "exclamationmark.triangle",
                            verbatimTitle: text.text,
                            verbatimText: text.detail,
                            primary: ("Erneut versuchen", { live.retry() }),
                            secondary: endOther(live, failure),
                            quiet: ("Schließen", { close() }))
                    .modifier(PlayerErrorPlace(head: errorHead))
                    .transition(.opacity)
            } else if startFailed {
                SwiftlyStatusPage(.error, symbol: "exclamationmark.triangle",
                            title: "Das startet nicht",
                            text: "Die Datei oder der Server liefert kein Bild. Prüf die Verbindung und versuch es noch einmal.",
                            primary: ("Erneut versuchen", { startNewTry() }),
                            quiet: ("Schließen", { close() }))
                    .modifier(PlayerErrorPlace(head: errorHead))
                    .transition(.opacity)
            }

            // **Closing works before the picture is there**: the real top bar (with its X) is up over this
            // veil, see `topBarPresent`; the veil carries no buttons of its own.
        }
        .transition(.opacity)
    }

    /// The room the top bar takes; an error page stays below it.
    private var errorHead: CGFloat { mass.headTop + mass.button + SwiftlyTokens.Spacing.xs }

    /// The tuner is taken and the core says the other stream can be ended: the way out Mac and Apple TV already have.
    private func endOther(_ live: LiveStore, _ failure: LiveTuneFailure) -> SwiftlyStatusPage.Action? {
        guard case .tunerBusy(_, let canEnd) = failure, canEnd, let other = live.busy?.candidates.first else { return nil }
        return (title: "Anderen Stream beenden", perform: { live.endOtherSession(other.sessionId) })
    }

    /// "Try again" in the start veil: same episode, same position,
    /// fresh setup.
    private func startNewTry() {
        AppLog.writeOut("[Player] Start erneut versucht")
        startFailed = false
        startAttempt += 1
        surface?.buffer = model.bufferLevel
        surface?.trackRequest = trackRequest(item, plan)
        surface?.play(url: plan.url, offSeconds: startPostSwitch ?? startAt,
                      container: plan.container,
                      subtitle: model.subtitleFiles(plan),
                      softwareDecoder: plan.softwareDecoder)
    }

    /// Not an error but an intermediate state, so calm and without a button. It disappears by itself once the connection
    /// is up. It joins the stall loader (`holdLayer`) after 8 s and sits below it; the loader is that one, not its own.
    private var connectionHint: some View {
        VStack(spacing: SwiftlyTokens.Spacing.railTitle) {
            Text("Verbindung unterbrochen")
                // Before: `.subheadline.weight(.medium)`. 15 Medium is on no ladder; a line that says something is 15 Semibold.
                .font(Theme.listTitle)
            Text("Läuft weiter, sobald das Netz zurück ist.")
                // Before: `.caption`; 12 Regular is called `small` here.
                .font(Theme.small)
                .foregroundStyle(Theme.fontQuiet)
        }
        // Reads `font`, not raw white (before: `.white`).
        .foregroundStyle(Theme.font)
        .padding(.horizontal, SwiftlyTokens.Spacing.xl)
        .padding(.vertical, SwiftlyTokens.Spacing.rowPadH)
        .background(SwiftlyPending.scrimNotice.color, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
        .transition(.opacity)
        .allowsHitTesting(false)
    }

    /// What stands over the picture once it is there, straight from the core's phase: a stall shows the loader at the
    /// play/pause spot (the core waits 400 ms, so a plain jump never flickers) and from 8 s the connection hint below it;
    /// a stream that broke off shows the same status page as a failed start, over the dimmed last picture.
    @ViewBuilder private var holdLayer: some View {
        ZStack {
            switch phase {
            case .waiting(let stall):
                Loader()
                    .overlay(alignment: .top) {
                        if stall == .hint {
                            connectionHint
                                .fixedSize()
                                .offset(y: Theme.stallHintGap)
                        }
                    }
                    // Same centre as `centerControls`: the screen's, not the safe area's.
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                    .transition(.opacity)
            case .failed:
                if let failure = surface?.coreTransport?.value.failure { midFailure(failure) }
            default:
                EmptyView()
            }
        }
        .swiftlyAnimation(Motion.select, value: phase)
    }

    /// The status page of a broken stream is up: the last subtitle must not stand over it (F-389).
    private var brokenOff: Bool {
        if case .failed = phase { true } else { false }
    }

    /// A stream that broke off after the first picture: the start's status page with the core's words for it.
    /// "Erneut versuchen" asks the core to load again at the last good second.
    private func midFailure(_ failure: PlayerFailure) -> some View {
        ZStack {
            // The controls' own dim, so the last picture stays readable behind the page.
            PlayerScrim()
                .ignoresSafeArea()
                .modifier(PlayerErrorGround(failed: true, title: String(localized: String.LocalizationValue(failure.header))))
                .allowsHitTesting(false)
            SwiftlyStatusPage(.error, symbol: "exclamationmark.triangle",
                              title: LocalizedStringKey(failure.header),
                              text: LocalizedStringKey(failure.text),
                              primary: (LocalizedStringKey(failure.primary), { midRetry() }),
                              quiet: (LocalizedStringKey(failure.quiet), { close() }))
                .modifier(PlayerErrorPlace(head: errorHead))
        }
        .onAppear {
            AccessibilityNotification.Announcement(String(localized: String.LocalizationValue(failure.header))).post()
        }
        .transition(.opacity)
    }

    private func midRetry() {
        AppLog.writeOut("[Player] Wiedergabe erneut versucht ab \(Int(surface?.goodPoint ?? 0)) s")
        surface?.coreRetry()
    }

    /// The player with fades, keys and cleanup. Pulled out of `body` because the chain would otherwise be too long for the type checker.
    private var reasonArea: some View {
        ZStack {
            // The phone held upright only: the artwork backdrop; landscape playback stays black. The iPad and the Mac are
            // "upright" by size class in every position, and their bars above and below the picture showed the blurred
            // cover: black there.
            ZStack {
                Color.black
                if heightClass != .compact, !Theme.roomy, live == nil { PlayerBackdrop(url: backdropURL, stand: model.playerBackdropStand(item)) }
            }
            .ignoresSafeArea()

            if let live {
                LiveSurfaceHost(view: live.surface)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .ignoresSafeArea()
                    .transaction { $0.animation = nil }
            } else if !prewarm {
            VideoSurfaceHost(url: plan.url, startAt: startAt, container: plan.container,
                             buffer: model.bufferLevel,
                             subtitle: model.subtitleFiles(plan),
                             softwareDecoder: plan.softwareDecoder,
                             tracks: trackRequest(item, plan)) {
                surface = $0
                $0.onPiPStateChanged = { [weak view = $0] on in
                    smallWindow = on
                    view?.coreSurfaceEvent(.pip(on: on))
                }
                // **The engine's report is the truth for the button.** The tap flips the button at once
                // (`togglePlaying`, `runWish`); this report confirms it or rolls it back. Until 12/2026 the button
                // waited for this report alone: on the simulator that was 40-50 ms for a pause plus a frame, with
                // outliers of 180 and 620 ms when the report or the main thread came late (proof/playtap/vorher2).
                let reporter = model
                $0.runsReported = { [weak area = $0] an in
                    PlayTapProbe.mark("engine", running: an)
                    running = an
                    runWish = nil
                    reporter.runStateReported(running: an, seconds: area?.positionSeconds ?? 0)
                }
                $0.jumpReported = { target in reporter.jumpReported(target: target) }
                $0.tracksReported = { tracks in reporter.tracksSelected(tracks) }
                $0.fileFailed = { reason in
                    // **A downloaded file that does not open: play the stream instead** (same episode, same position).
                    guard plan.url.isFileURL, !firstImagePresent, !inGroup, !switches,
                          reporter.client != nil, !reporter.downloads.playFailed.contains(item.id) else { return false }
                    AppLog.writeOut("[Player] Datei lässt sich nicht öffnen (\(reason)): spiele den Stream")
                    reporter.downloads.playFailed.insert(item.id)
                    toNextEpisode(item, since: position)
                    return true
                }
                $0.startErrorReported = { reason in
                    guard !firstImagePresent else { return }
                    AppLog.writeOut("[Player] Start gescheitert: \(reason)")
                    startFailed = true
                }
            }
            // After returning from picture-in-picture the surface still reported the size
            // of the small window. The stack followed it and the whole control layer stuck at
            // the top in a narrow strip.
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .ignoresSafeArea()
            // The controls' animation sat on the whole stack and took the video surface
            // with it: it visibly grew from small to large on every fade-in.
            .transaction { $0.animation = nil }
            // **Episode change** (v2): the old picture goes to 94 % and half bright, the new one comes in from a 4 pt blur.
            .scaleEffect(changeShrunk ? SwiftlyPending.playerChangeScale : 1)
            .brightness(changeShrunk ? -SwiftlyPending.playerChangeDim : 0)
            .blur(radius: changeBlur)
            .playerTypeBoundary()
            }

            // While the small window plays, the player here is only a black surface, so
            // nothing should be hittable either. Otherwise you seek blindly in the background.
            tapAreas
                .allowsHitTesting(!smallWindow)
                // Invisible surfaces without a name: VoiceOver has the controls' buttons for
                // this, which stay up with VoiceOver. Play and pause also work with the
                // two-finger double tap (magic tap).
                .accessibilityHidden(true)

            // If the card zooms into the picture it covers the switch, so no loading screen on top.
            if !imageFree, cardsSwitch == nil { startScrim }

            // Invisible; only listens for the end of the rotation.
            RotationListener {
                if let since = rotationRequested {
                    let ms = Int(Date().timeIntervalSince(since) * 1000)
                    AppLog.writeOut("[Drehung] fertig nach \(ms) ms")
                }
                rotationReady = true
            }
                .frame(width: 0, height: 0)
                .allowsHitTesting(false)
            // Only once the picture is still, otherwise the controls lie over the loading
            // screen and it looks like two screens at once.
            // Not in addition to the playback menu: otherwise the player's header and footer
            // shine through and overlap its title bar.
            // Own layer because it answers its own question, see `scrimPresent`. Same curves as
            // the controls.
            scrim
                .swiftlyVeilFade(dimmed)
                .swiftlyAnimation(dimmed ? Motion.select : Motion.sheet,
                                  value: dimmed)

            // While picture in picture runs, the system draws its own placeholder in the empty player; we add nothing.
            // Above the dim: below it, open controls greyed the loader and the connection hint (F-390).
            if !isLive, firstImagePresent { holdLayer }

            // **Subtitles above the dim**: they live in a layer of the picture surface, below this scrim, so the controls' dim
            // greyed them (Pruefer Mac 4c). The layer is carried by a clear view here instead: white with its outline, as in the preview.
            if !isLive { SubtitleAboveScrim(surface: surface).frame(maxWidth: .infinity, maxHeight: .infinity).ignoresSafeArea().allowsHitTesting(false).opacity(smallWindow || brokenOff ? 0 : 1) }

            // **Above the scrim**: with the card up, it dims the picture as with open controls, and the card sits in front.
            cardsLayer

            // **The tech badge.** Information, not a control: it accepts nothing.
            // **Directly on the film**: above the scrim so it stays readable, but below
            // title, buttons and bar, hence also below the layers. **It slides with the
            // controls**: with them open it sits below the title bar, closed it moves to the
            // top edge where they were, so it is never in the way. Motion instead of a
            // fade, same curve as the controls; with reduced motion it jumps.
            if techBadge {
                TechBadge(plan: plan, values: playValues, area: surface,
                              screenHertz: screenTick.hertz)
                    .padding(.leading, mass.page)
                    .padding(.top, mass.top + mass.button + Theme.tileSpacing)
                    .offset(y: controlsPresent ? 0 : -(mass.button + Theme.tileSpacing))
                    .animation(Theme.motionReduced ? nil
                               : Self.curve(present: controlsPresent, layer: layerOpen),
                               value: controlsPresent)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .ignoresSafeArea(edges: mass.topSkip)
                    .allowsHitTesting(false)
                    .transition(.opacity)
            }

            Group {
                // Own layer instead of stacked between header and footer: the footer is taller
                // than the header, so the middle between them sat visibly above the picture
                // center.
                // **Center of the screen, not of the safe area.**
                // In landscape the safe area is 21 pt taller at the bottom than at the top, so
                // the buttons sat slightly above the picture center.
                // **The buttons are an overlay of an empty, deaf, unlisted full-screen box, never
                // wrapped in a full-screen frame.** With `.frame(maxWidth/maxHeight: .infinity)`
                // around them, after a sheet or the menu the play button was listed with the whole
                // screen as its frame (0, 0, 874, 402): a tap anywhere resolved onto it. The box only
                // finds the centre; the buttons keep their own size.
                Color.clear
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                    .overlay {
                        // While scrubbing only the bar counts; the center yields.
                        centerControls
                            .id(transportEpoch)
                            .fixedSize()
                            .swiftlyFollowsFade()
                            .swiftlyFade(controlsPresent ? (atPush ? 0 : 1) : fadeFloor)
                            .modifier(PlayerMenuStepBack(menu: menu))
                            .allowsHitTesting(controlsGripBar)
                            .allowsHitTesting(!atPush)
                    }
                VStack(spacing: 0) {
                    // The top bar has its own presence (`topBarPresent`): it is up during loading already.
                    header.playerTypeBoundary()
                        .swiftlyFadeOverVeil(topBarPresent)
                        .allowsHitTesting(topBarPresent || controlsGripBar)
                        .animation(Self.curve(present: topBarPresent, layer: layerOpen), value: topBarPresent)
                    Spacer(minLength: 0)
                    footer
                        .swiftlyFadeOverVeil(controlsPresent ? 1 : fadeFloor)
                        .modifier(PlayerMenuStepBack(menu: menu))
                        .allowsHitTesting(controlsGripBar)
                }
                // **At the bottom inside the safe area, at the top not.**
                //
                // The bar used to lie outside it, at the height of the home indicator, and was
                // confused with it when grabbed. Now it sits `mass.bottom` above. At the top,
                // landscape keeps nothing free anyway; horizontally the safe area matters, since
                // the notch sits there.
                .ignoresSafeArea(edges: mass.topSkip)
            }
            // Mac: what a click just brought up is not hit by the second click of the same double click.
            .allowsHitTesting(!clicks.holdsButtons)
            // Fade in, do not insert and remove.
            //
            // The controls used to sit in an `if`, so they were rebuilt and torn down on every
            // tap. Building up and down costs a layout pass, and the transition started
            // visibly hard; exactly what AVPlayerViewController avoids: there the controls
            // stay and only fade their opacity. Fade in fast, fade out leisurely: appearing
            // should answer the finger, disappearing may take its time.
            // (Opacity and hit testing sit on the single parts: header on `topBarPresent`, centre and footer on `controlsPresent`.)
            // **Hittable as long as visible.** Before, the controls were deaf from the first
            // frame of the fade-out: whoever still saw the button and hit it landed in the tap
            // area underneath.
            .task(id: controlsPresent) { if !prewarm { await controlsGripBarCatchUp() } }
            // **Springs so a second tap does not have to wait.** The asymmetry stays (fast
            // in, leisurely out), but a fixed duration cannot be redirected: whoever taps
            // twice in quick succession saw the fade start over.
            .animation(Self.curve(present: controlsPresent, layer: layerOpen), value: controlsPresent)
            .playerTypeBoundary()

            // **The overlay, and the same button with the controls open.**
            // A tap on it executes; a tap beside it opens the controls as usual. Both sit at
            // exactly this one spot: before, with the controls open the button sat in the
            // title bar, ten points higher, and jumped when fading in. The footer only keeps
            // the space free for it. Skip shows by itself for six seconds, afterwards it comes
            // and goes with the controls (`OfferingLayer.buttonDuration`), always with the same
            // curves.
            //
            // Right-aligned directly above the bar, with the same measures as the footer, so
            // it never overlaps it whether the controls are open or not.
            // **Soft exit, not abrupt.** Removal from the tree ran hard despite a transition.
            // So the button stays in the tree as long as there is an offer and comes and goes
            // via opacity; the transition now applies only at the start and end of the
            // segment.
            // **Stays in the tree and goes via opacity and offset.** Removed from the tree it
            // vanished in one frame, on tapping as on episode switch. The label stays the last
            // one shown. The countdown to the next episode is carried by the card.
            if shownOffering.visible {
                VStack(spacing: 0) {
                    Spacer(minLength: 0)
                    HStack(spacing: 0) {
                        Spacer(minLength: 0)
                        OfferingPill(offering: shownOffering,
                                      fillContent: layer.skipShare != nil ? fillClock : nil, // no fill without automatic skipping (core rule)
                                      rest: layer.skipShare.map { Int(((1 - $0) * OfferingLayer.buttonDuration).rounded(.up)) },
                                      action: offeringRun,
                                      dismiss: offeringDismiss)
                            // VoiceOver: a two-finger scrub (Z) dismisses.
                            .accessibilityAction(.escape) { if layer.close() { surface?.coreDismissOffer() } }
                    }
                }
                .padding(.horizontal, mass.page)
                // The fixed slot at the right end of the button row (frame A); on a narrow window the row has no room
                // beside its three pills, so the pill sits above the timeline there.
                .padding(.bottom, narrow ? mass.bottom + mass.rowBlock + mass.bar + mass.overBar
                                         : mass.rowBottom + mass.bottom)
                .ignoresSafeArea(edges: mass.topSkip)
                .offset(y: buttonPresent || Theme.motionReduced ? 0 : SwiftlyPending.playerSlotRise)
                // With a menu open the button steps back to 0.3 with the bar (design: "Intro überspringen / Nächste Folge, Menü offen").
                .swiftlyFade(buttonPresent)
                .modifier(PlayerMenuStepBack(menu: menu))
                .allowsHitTesting(buttonHittable)
                .accessibilityHidden(!buttonPresent)
                // v2: the slot's parts rise 8 pt in 0.25 s and leave in 0.18 s.
                .animation(Theme.motionReduced ? Theme.fadeReduced
                           : SwiftlyMotion.easeOut(buttonPresent ? SwiftlyPending.playerSlotIn : SwiftlyPending.playerSlotOut),
                           value: buttonPresent)
            }

            if let jumpDisplay { jumpBackMessage(jumpDisplay) }

            // **What happens in the group, briefly at the top**, so nobody wonders why the film stopped.
            if inGroup, let event = gemeinsam.event {
                GroupsEvent(symbol: event.symbol, text: event.text)
                    .padding(.top, mass.top + mass.button + SwiftlyTokens.Spacing.sm)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    .ignoresSafeArea(edges: mass.topSkip)
                    .allowsHitTesting(false)
                    .transition(.opacity)
                    .id(event.id)
                    .zIndex(4)
            }
            if inGroup, let error = gemeinsam.error {
                SwiftlyToast(text: error) { gemeinsam.error = nil }
                    .zIndex(4)
            }
            if switches, cardsSwitch == nil { Loader() }

            // **The three layers.** Full screen above the video, the controls beneath yield
            // (`controlsPresent`), the hide timer rests.
            //
            // Mounted only while one is open: the track columns read `surface?.audioTracks` and
            // `?.subtitleTracks` directly from VLCKit, and mounted permanently that would
            // happen on every tick.
            if let openLayer {
                layersView(openLayer)
                    .transition(.opacity)
                    .zIndex(5)
            }

            // **The menu boxes** grow from their button; the picture and the other buttons stay where they are. The Folgen box is
            // one of them (same container, same motion when a menu turns into it); the season list hangs over it.
            PlayerOptionsLayer(session: menu, anchors: menuAnchors, host: menuHost, canReport: reportProblem != nil, hidesSpeed: isLive, sheet: true,
                            folgen: { tab in isLive ? AnyView(channelBox) : AnyView(episodesPanel(startTab: tab, boxed: true, sheet: true)) },
                            folgenTitle: isLive ? Text("Sender") : nil)
                .zIndex(5)
            PlayerOptionsLayer(session: seasonMenu, anchors: menuAnchors, host: menuHost, canReport: false)
                .zIndex(6)
            // **The system's route list opens at this view.** It stood in the middle of the stack, so on the Mac the list came
            // up in the middle of the screen. It
            // stands under the hand-over button now: left of the X (and of the Mac's speaker and full-screen buttons), the header's grid.
            AirPlayPickerTrigger(show: airPlayShow).frame(width: 1, height: 1)
                #if DEBUG
                // Proof: `SWIFTLY_PROOF_AIRPLAY_SPOT` marks the spot, so a window picture shows where the list will hang.
                .overlay { if ProcessInfo.processInfo.environment["SWIFTLY_PROOF_AIRPLAY_SPOT"] != nil { Circle().fill(.red).frame(width: 6, height: 6) } }
                #endif
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                .padding(.trailing, mass.headTrailing + SwiftlyTokens.Size.playerGlass / 2
                         + CGFloat(ProcessInfo.processInfo.isMacCatalystApp ? 3 : 1) * (SwiftlyTokens.Size.playerGlass + SwiftlyPending.playerControlGap))
                .padding(.top, mass.headTop + SwiftlyTokens.Size.playerGlass)
                .ignoresSafeArea(edges: mass.topSkip)
                .allowsHitTesting(false)
            // Only a label while the hold runs: nothing to hit, the finger is still on the picture.
            holdPillLayer.zIndex(4)
            if screenLocked {
                ScreenLockOverlay { screenLocked = false }
                    .transition(.opacity)
                    .zIndex(30)
            }

            // Above the layers only for the episodes, where it stays. Otherwise below
            // them, so it disappears with the meta line under the blur, not after it.
            stateTitle
                .zIndex(lastOpened == .episodes ? 6 : 3)

            // **Above everything, because it replaces everything.** While the TV is
            // connected the VLC surface below is just background; tapping and control happen
            // here.
            if let airplayPlan {
                AirPlayArea(
                    url: airplayPlan.url,
                    offSeconds: airplayOff,
                    state: { spot, length in
                        position = spot
                        if length > 0 { duration = length }
                        notifyProgress()
                    },
                    ended: {
                        // The same rule as on the device: the setting, then the core's chain of automatic episodes
                        // (three in a row, then it asks), never an unconditional start.
                        if let nextEpisode, model.nextAutomatic,
                           let run = playerAutoplayRunAfterAutomatic(run: surface?.coreAutoplayRun() ?? 0) {
                            model.autoplayRun = run
                            model.autoplayCarry = true
                            toNextEpisode(nextEpisode)
                        } else {
                            // The core still stands where the TV took over, and its stop report is the one that counts:
                            // it learns the end first, so the title is marked as watched.
                            if duration > 0 { surface?.seek(toSeconds: duration) }
                            close()
                        }
                    },
                    error: { text in
                        // **Back to the device, do not stay black.** If the receiver does not take the
                        // stream, a black picture on the TV is the worst outcome: the film plays nowhere.
                        // So continue on the phone, with an announcement.
                        hint = String(localized: "Der Fernseher kann diesen Film nicht abspielen (\(text)). Er läuft auf dem iPhone weiter.")
                        airplayToggle(false)
                    }
                )
                .ignoresSafeArea()
                .transition(.opacity)
                .zIndex(10)
            }
        }
        .playerTypeBoundary()
        .swiftlyAnimation(Theme.reveal, value: techBadge)
        .swiftlyAnimation(Theme.reveal, value: gemeinsam.event)
        // Two seconds is fast enough to watch a stutter, and slow enough that the numbers stay readable.
        .task(id: techBadge) {
            guard techBadge else { screenTick.halt(); return }
            // Count only while someone is looking, and only one second in thirty: a counter
            // that asks for 120 Hz holds the display at 120 Hz (see `ScreenTick`).
            defer { screenTick.halt() }
            var round = 0
            while !Task.isCancelled {
                if round % 15 == 0 { screenTick.sample() }
                round += 1
                // The rate comes from the difference to the last time, see `PlayValues`.
                playValues = PlayValues(surface?.statistics, spot: surface?.positionSeconds ?? 0,
                                        running: surface?.isPlaying ?? false, before: playValues)
                try? await Task.sleep(for: .seconds(2))
            }
        }
        // Going to the TV and back swaps the whole area, so the area-switch token. Before, a hand-written easeInOut 0.2.
        .swiftlyAnimation(Theme.sectionSwitch, value: airplayPlan?.url)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        // Measured on the stack, not the video surface: after returning from picture-in-picture the surface still reports the small window's size.
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { new in
            windowWidthValue = new
            if PlayerLayoutLog.path != nil { PlayerLayoutLog.stackWidth = new; PlayerLayoutLog.write("stack width \(Int(new))") }
        }
        .onGeometryChange(for: EdgeInsets.self) { $0.safeAreaInsets } action: { safeInsets = $0 }
        // A pointer (Mac, iPad with trackpad) works as in a desktop player: moving shows the
        // controls and restarts the idle clock, leaving the picture hides them a moment later. Touch never sends these.
        .onContinuousHover { phase in
            switch phase {
            case .active(let point):
                pointerInside = true
                // A hover phase also arrives when the view under a resting pointer changes (the controls leaving does that):
                // only a real movement shows the controls again, otherwise they never stayed away and the pointer stayed.
                if let last = lastPointer, abs(last.x - point.x) < 2, abs(last.y - point.y) < 2 {
                    #if targetEnvironment(macCatalyst)
                    if !controlsVisible, running, !layerOpen, !pictureCovered { MacPointer.rest() }
                    #endif
                    return
                }
                lastPointer = point
                if !controlsVisible { controlsVisible = true }
                hideMove()
            case .ended:
                // `lastPointer` stays: hiding the pointer can end the hover and begin it again at the same spot, which is no
                // movement either.
                pointerInside = false
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(700))
                    guard !pointerInside, running, !layerOpen, !pictureCovered, !atPush else { return }
                    controlsVisible = false
                }
            }
        }
        #if DEBUG
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.hideControls)) { _ in controlsVisible = false }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.showControls)) { _ in controlsVisible = true }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.openTracks)) { _ in unfoldLayer(.tracks) }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.chooseQuality)) { note in
            surface?.coreChooseQuality(note.object as? Int)
            pollCoreSwitch()
        }
        #endif
        .onAppear {
            guard !prewarm else { return }
            clock.moved = { refreshOffering() }
            clock.lengthChanged = { hubReport(); refreshOffering() }
            refreshOffering()
            model.remoteCommand = execute
            // The poll rests while a player is open; the player asks for "Übergeben an …" itself, every few seconds.
            PlayOutputs.shared.watch(model)
            if gemeinsam.belongsGroup(item.id) {
                bridgeCatchUp()
                gemeinsam.plugIn(bridge)
                sharedAn = true
            }
            // **Check on open too, not only on change.** If the target is already on the TV
            // because music played there before, no notification arrives at all, and the film
            // would be audio without picture again.
            remoteTarget.switched = { airplayToggle($0) }
            remoteTarget.lookUp()
            if remoteTarget.airPlay { airplayToggle(true) }
        }
        .onDisappear {
            guard !prewarm else { return }
            model.remoteCommand = nil
            PlayOutputs.shared.stopWatching()
            // The clock closures capture this view's state, which owns the clock: break the cycle.
            clock.moved = nil
            clock.lengthChanged = nil
            // Same cycle through the bridge closures (they capture this view's state).
            bridge.jumpShow = { _ in }
            bridge.switchTitle = { _, _, _ in }
            bridge.area = nil
            // Closing means leaving.
            if sharedAn { gemeinsam.detach() }
            sharedAn = false
            remoteTarget.quit()
        }
        .accessibilityAction(.magicTap) { togglePlaying() }
        // Tastatur am iPad — siehe `keysAbbreviation`.
        .background { keysAbbreviation }
    }

    /// The area plus the live-only watchers (split from `body` so the type checker copes).
    private var liveWatched: some View {
        // Type boundary (see `PlayerTypeDepthTests`): the player's full view type grew past what the iPhone's main
        // stack can decode in one go; each part is built as its own type.
        AnyView(reasonArea)
        .onChange(of: live?.waitingForPicture) { _, waiting in
            if let live, case .playing = live.phase, waiting == false { liveFrameSeen = true }
        }
        .onChange(of: live?.phase) { _, phase in
            if case .playing = phase {} else { liveFrameSeen = false }
        }
        .background { if let live { LiveSessionEnd(live: live) { close() } } }
        #if DEBUG
        .task {
            // Proof hook: `-SwiftlyLiveMenu episodes|settings` (live mode) opens that box of the player menu once the channel is tuned.
            let args = ProcessInfo.processInfo.arguments
            guard live != nil, let at = args.firstIndex(of: "-SwiftlyLiveMenu"), at + 1 < args.count else { return }
            try? await Task.sleep(for: .seconds(9))
            openMenu(args[at + 1] == "settings" ? .settings : .folgen)
        }
        #endif
    }

    #if DEBUG
    /// The concrete view types of the player's parts, for the nesting gate (`PlayerTypeDepthTests`).
    var typeProbe: [(String, Any.Type)] {
        [("reasonArea", type(of: reasonArea)), ("liveWatched", type(of: liveWatched)), ("playerChain", type(of: playerChain)),
         ("body", type(of: body))]
    }
    #endif

    /// Screen, overlays, gestures and layer reactions; `body` adds the lifecycle. Two halves so each type-checks in time.
    private var playerChain: some View {
        AnyView(liveWatched)
        // While one of the player's sheets is up, the player is gone for VoiceOver and the test runner: its controls
        // and gestures otherwise stay in the accessibility order above the card, and the card's cancel row resolved
        // to a hit point on the player (the tap landed at x 137 while the row spans 62 to 812).
        .accessibilityHidden(playerSheetOpen)
        .overlay { playerSheets }
        // Live-test probe: the states the sheet tests judge the player by, one line per change (`events.jsonl`).
        .onChange(of: playerSheetOpen) { _, now in
            // The player comes back for VoiceOver: its transport is built anew (see `transportEpoch`).
            if !now { transportEpoch += 1 }
            sheetProbe("sheet", now)
            coveredChanged()
        }
        .onChange(of: controlsVisible) { _, now in sheetProbe("controls", now) }
        // The menu's state is read by this small watcher, not by the player's body: opening or closing a menu must not
        // re-evaluate the whole player (40 to 100 ms frames on every open and close).
        .background {
            PlayerMenuWatch(menu: menu) { now in sheetProbe("menu-open", now) } covered: { coveredChanged() }
        }
        .onChange(of: controlsGripBar) { _, now in sheetProbe("grip", now) }
        .background { PlayerHideTimer(clock: hideClock, imageFree: imageFree) { await hideWhenIdle() } }
        #if targetEnvironment(macCatalyst)
        .background { PlayerPointerRest(hidden: !controlsVisible && running && !layerOpen && !playerSheetOpen, menu: menu) }
        .background {
            PlayerMacWheel(allowed: { volumeReach.given }) { points in
                volumeKey(points / PlayerMacVolume.scrollPerStep * PlayerMacVolume.step)
            }
        }
        .background { PlayerMacKeys(take: macKey) }
        #else
        .background { PlayerPressWatch(source: pressSource) }
        #endif
        .onChange(of: running) { _, now in sheetProbe("running", now) }
        // Before: easeInOut 0.15, which sits between two steps. The badge shows only 700 ms, hence the shorter toggle 0.10.
        .swiftlyAnimation(Theme.toggle, value: jumpDisplay?.bearing)
        .animation(Self.layersCurve, value: openLayer)

        // Renew the handles too: otherwise `toggle` keeps calculating with the old
        // state.
        // Pause also stops the card's fill immediately, not only on the tick.
        .onChange(of: running) { _, _ in hideClock.mark += 1; hubAdopt(); fillSet() }
        // **After closing, the clock starts over.**
        //
        // The latch above (`!layerOpen`) rightly keeps the controls open while the panel
        // is up, but it sits *after* the sleep. The task then ends without removing
        // anything, and without a new mark no second one starts: the controls would have
        // stayed up permanently after closing.
        .onChange(of: layerOpen) { _, opened in if !opened { hideClock.mark += 1 } }
        // The overlay listens to the wanted controls, not the visible ones: on open
        // they are already "on" before the picture is there, and their first fade-out is
        // not a look at the controls that would be allowed to send "skip recap" away.
        .onChange(of: offering, initial: true) { _, new in
            if new.visible { shownOffering = new }
        }
        .onChange(of: cardPresent) { _, present in
            guard cardsSwitch == nil else { return }
            AppLog.writeOut(present ? "[Karte] erscheint bei \(Int(position)) s von \(Int(duration)) s"
                                 : "[Karte] geht (abgesagt oder Steuerung)")
        }
        // The subtitles rise above the controls and come back down with them, on the controls' own spring.
        .background(SubtitleLiftWatch(present: controlsPresent, layer: layerOpen, footerTop: footerTop, lift: liftSubtitles))
        .onChange(of: controlsVisible, initial: true) { _, opened in
            guard !prewarm else { return }
            layer.controls(opened: opened || menu.isOpen || playerSheetOpen)
            fillSet()
        }
        // A menu opened without the controls (or kept open while they hide) still covers the card: countdown pauses, resumes on close.
        // A sheet of the player (report, "Gemeinsam schauen") covers it the same way: before, the next episode started under
        // the open sheet, and its switch card covered the player at the moment the sheet was cancelled.
        .onChange(of: tempo) { _, new in surface?.tempo = new }
        #if DEBUG
        // Proof: `-SwiftlyProofLocalToggle <seconds>` does what a tap on play/pause does, that long after the player opened
        // (a pause made on this device, for a run that then sends "play" from another one).
        .task {
            let args = ProcessInfo.processInfo.arguments
            guard !prewarm, let at = args.firstIndex(of: "-SwiftlyProofLocalToggle"), at + 1 < args.count, let wait = Double(args[at + 1]) else { return }
            try? await Task.sleep(for: .seconds(wait))
            NSLog("LocalToggle: was running %d", running ? 1 : 0)
            togglePlaying()
        }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.openLayer)) { note in
            switch note.object as? String {
            case "settings": openMenu(.settings)
            case "tracks": openMenu(.tracks)
            case "chapters": openMenu(.folgen, panel: .chapters)
            case "time": menu.press(.open(level: .timeAdjust(tab: .subtitles)))
            case "episodes": openMenu(.folgen, panel: .episodes)
            case "pill": toggleFolgen()
            case "seasons": openMenu(.seasons)
            case "sleep": menu.press(.open(level: .sleep))
            case "sleep15":
                // Live run only: what a finger does on the "15" chip of the open Schlafzeit page.
                if let choice = menu.model?.menus.sleep.minutes.first(where: { $0.label.text.contains("15") }) { menu.press(choice.action) }
            case "quality": menu.press(.open(level: .quality))
            case "look": menu.press(.open(level: .subtitleLook))
            case "audio":
                // What a finger does: open "Ton & Untertitel" (root level), then the "Ton" segment.
                if !(menu.isOpen && menu.kind == .tracks) { openMenu(.tracks) }
                withAnimation(SwiftlyMenuMotion.open) { menu.tab = .audio }
            case "handoffbusy": menu.handoffBusy = LiveRun.demoDeviceIDs.first
            case "together": menu.press(.open(level: .together))
            case "kapitel": menu.press(.open(level: .episodes(tab: .chapters)))
            case "scroll": NotificationCenter.default.post(name: Notification.Name("swiftly.debug.menuScrollEnd"), object: nil)
            case "season2":
                if seasonPicker.seasons.count > 1 { performMenu(.selectSeason(id: seasonPicker.seasons[1].id)) }
            case "handoff": openLayer = nil; openMenu(.handoff)
            default: menu.close(); seasonMenu.close(); openLayer = nil
            }
        }
        #endif
        .playerTypeBoundary()
        .onChange(of: landscapeFixed) { _, fixed in
            Orientierung.shared.playerOpened(landscapeFixed: fixed)
        }
        // **Pinching in and out switches the aspect.**
        //
        // Two states, as in Netflix and Apple's own video app: the whole picture with
        // bars, or fill with cropping. A third would only be a stretch, and nobody wants
        // that.
        //
        // **No label.** There used to be a faded-in word saying what applies. It came on
        // every gesture, sat in the picture and had to be tapped away; what happens is
        // visible anyway.
        //
        // **And no animation following the gesture.** An attempt to let the picture follow
        // the gesture via `scaleEffect` made it worse: the zoom no longer ran fully
        // through, and the accompanying `clipped()` sat outside `ignoresSafeArea` and
        // cropped the picture at the safe area instead of the screen edge. Reverted: a
        // hard, correct switch beats a soft one that is off.
        //
        // `simultaneousGesture` so that tapping and seeking underneath keep working. The
        // latch is needed because `onChanged` fires dozens of times during a gesture:
        // without it a single pinch would have flickered between both states.
        // Any touch on the player is someone being there: the core's chain of automatic episodes starts again.
        .simultaneousGesture(DragGesture(minimumDistance: 0).onEnded { _ in
            menu.systemMenu(open: false, fromPlayerTouch: true)
            if !isLive { surface?.corePresent() }
        })
        // Live: swipe up = the next channel, down = the previous (the core zaps and debounces).
        .simultaneousGesture(DragGesture(minimumDistance: 40).onEnded { value in
            guard let live, !layerOpen, !menu.isOpen, abs(value.translation.height) > abs(value.translation.width) * 1.5 else { return }
            if value.translation.height < -60 { live.zap(up: false) }
            else if value.translation.height > 60 { live.zap(up: true) }
        })
        // Swipe across the picture = relative seek, shown through the scrubber's own time row (see `RelativeSeek`).
        .onGeometryChange(for: CGSize.self) { $0.size } action: { swipeArea = $0 }
        .simultaneousGesture(
            DragGesture(minimumDistance: RelativeSeek.engageDistance)
                .updating($swipeTouching) { _, state, _ in state = true }
                .onChanged { swipeSeekChanged($0) }
                .onEnded { _ in swipeSeekEnded() }
        )
        // A cancelled gesture never calls `onEnded`; a normal release has by now (hence the hop), so only a cancel is still engaged.
        .onChange(of: swipeTouching) { _, touching in
            if !touching { Task { @MainActor in swipeSeekCancelled() } }
        }
        .simultaneousGesture(
            MagnifyGesture(minimumScaleDelta: 0.05)
                .onChanged { value in
                    endHold()
                    guard !zoomAlreadySwitched, !smallWindow, !layerOpen, !pictureCovered else { return }
                    if value.magnification > 1.15, pictureMode != .fill {
                        zoomAlreadySwitched = true
                        pictureMode = .fill
                        PictureModeStore.save(.fill)
                        surface?.pictureFormat(.fill)
                    } else if value.magnification < 0.85, pictureMode != .original {
                        zoomAlreadySwitched = true
                        pictureMode = .original
                        PictureModeStore.save(.original)
                        surface?.pictureFormat(.original)
                    }
                }
                .onEnded { _ in zoomAlreadySwitched = false }
        )
        // The hold ends with whatever takes the picture away from the finger: the lifecycle, a layer or menu,
        // the lock, a pause, another title.
        .modifier(HoldWatch(holding: holding, blocked: holdBlockedBesideMenus, menus: [menu, seasonMenu], itemID: item.id, start: startHold, end: endHold))
    }

    var body: some View {
        AnyView(playerChain)
        // The big player is the one place where a menu still grows out of its button instead of rising from below.
        .environment(\.swiftlyMenuFloats, true)
        .swiftlyGlassOverVideo()
        // Set up the remembered state on open and on episode change.
        .onChange(of: surface == nil) { _, _ in surface?.pictureFormat(pictureMode) }
        // **Leaving the foreground, as three different things.** The engine glue (`AetherPlayerEngine.enteredBackground`,
        // `becameActive`, state `LifecyclePause`) owns the rule; this screen only logs and reports:
        // - inactive (`willResignActive`: Notification Center, Control Center, an alert): nothing is touched;
        // - background (`didEnterBackground`): a playing title is paused unless Picture in Picture or AirPlay carry it;
        // - active again: what the app paused itself plays again; what the user paused stays paused.
        // Why the return must resume: a Notification Center pulled down can arrive as a real background transition
        // (`willResignActive` -> `didEnterBackground`), so a plain "pause in the background" left the film
        // stopped after the glance (jellyfin/Swiftfin#871 against #2175: a swiped-away episode must not run on and count as watched).
        //
        // The lifecycle is still logged: that costs nothing in the shipped build (`AppLog.write` is compiled out there).
        .onReceive(NotificationCenter.default.publisher(
            for: UIApplication.didEnterBackgroundNotification)) { _ in
            AppLog.writeOut("[Lebenslage] didEnterBackground · Zustand \(StatusWord.now) · PiP \(smallWindow) · laeuft \(running)")
            // The screen is gone: no episode starts by itself until someone touches the player again.
            surface?.coreScreenLost()
            // Report the position now: if the app gets frozen anyway, the server would otherwise hold a position up to ten seconds old.
            if startReported, !switches {
                model.backgroundReport(item: item, plan: plan, seconds: position, paused: !running)
            }
        }
        .onReceive(NotificationCenter.default.publisher(
            for: UIApplication.willEnterForegroundNotification)) { _ in
            AppLog.writeOut("[Lebenslage] willEnterForeground · Zustand \(StatusWord.now)")
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.willResignActiveNotification)) { _ in endHold() }
        .task { if prewarm { return }; if isLive { hideMove() } else { await observe() } }
        // Check once per title whether the server has preview images.
        .task(id: item.id) {
            guard !isLive, !prewarm else { return }
            await trickplay.load(model: model, item: item, plan: plan)
            surface?.coreAdopt(trickplay: trickplay.detail)
        }
        // **Per version, not per title**: a director's cut has different chapters. Until they arrive the bar shows none from other versions.
        .task(id: [item.id, plan.mediaSourceID]) {
            guard !isLive, !prewarm else { return }
            chapter = []   // also when the version changes without a new title
            let found = await model.chapter(for: item.id, source: plan.mediaSourceID)
            guard !Task.isCancelled else { return }
            chapter = found
            surface?.coreAdopt(chapters: found)
        }
        // The next-episode image is ready for a possible handover; the sender's card needs it in the first frame (``Uebergabeabgang``).
        .task(id: item.id) { if !isLive, !prewarm { await HandoffExit.preload(item, model: model) } }
        .task(id: item.id) {
            if !prewarm, item.type == "Episode" { await EpisodesLayer.preload(model: model, item: item) }
        }
        // Only then is it known whether a "continue" button may exist.
        .task { if !isLive, !prewarm { await lookUp(for: item) } }
        .task { await autoMenuProbe() }
        .onChange(of: sections.count) { _, _ in refreshOffering() }
        .onChange(of: nextEpisode?.id) { _, _ in refreshOffering() }
        .onChange(of: switches) { _, now in refreshOffering(); changeMotion(starting: now) }
        .onChange(of: imageFree) { _, now in if now, !switches { changeRelease(blurred: true) } }
        // Proof line for the letterbox (the blurred cover above the picture on the iPad): which layer stands.
        .onChange(of: imageFree, initial: true) { _, now in
            AppLog.writeOut("[Player] Bild frei=\(now) erstesBild=\(firstImagePresent) roomy=\(Theme.roomy) hoch=\(heightClass != .compact) Wechsel=\(cardsSwitch != nil)")
        }
        .onChange(of: item.id) { _, _ in headShow() }
        .onAppear {
            guard !prewarm else { return }
            model.playerOpen = true
            home.frame = PlayerFrame.active
            PlayerFrame.active?.dismissalWatcher = model
            // "Wer schaut?" asks at launch only when more than one profile watched here lately (element-16).
            if let account = model.session?.userID { AskAtLaunchRule.noteWatched(account: account) }
            if let live {
                live.vm.sendSession(intent: .visible(on: true))
                Task { await PlayOutputs.shared.refresh(model) }
            }
            // Ask **before** requesting: afterwards the orientation is already landscape.
            // In its own frame UIKit rotates along while presenting, so the player appears
            // landscape right away and there is nothing to wait for.
            let inFrame = PlayerFrame.active != nil
            rotationWaits = !inFrame && Orientierung.rotationWaits(landscapeFixed: landscapeFixed)
            rotationRequested = Date()
            AppLog.writeOut("[Drehung] angeordnet · erwartet=\(rotationWaits) · Sperre=\(landscapeFixed) · Rahmen=\(inFrame)")
            Orientierung.shared.playerOpened(landscapeFixed: landscapeFixed, demand: !inFrame)
        }
        // **Emergency exit.** If the transition never comes (rotation lock in Control
        // Center, rejected request, a case we do not know), the loading screen would hang
        // until someone leaves the player. The bug it hides is one second of crooked
        // picture; the bug it would create is a player that never opens.
        //
        // Deliberately **without** `guard rotationWaits`: `.task` and `.onAppear` have
        // no guaranteed order. If the task runs first it would still read `false`, the
        // exit would bail out immediately, and it would be missing in exactly the case it
        // exists for. Without an expected rotation `imageFree` ignores the result anyway.
        .task {
            try? await Task.sleep(for: .milliseconds(1500))
            guard !prewarm, !Task.isCancelled, !rotationReady else { return }
            if rotationWaits {
                AppLog.writeOut("[Dreh] kein Uebergang binnen 1,5 s — Ladeschirm faellt trotzdem")
            }
            rotationReady = true
        }
        .onDisappear { if !prewarm { closePlayer() } }
    }

    /// Everything the player does on close; a method so the long view chain above stays cheap to type-check.
    private func closePlayer() {
        #if targetEnvironment(macCatalyst)
        MacFullScreen.playerClosed()
        #endif
        hideClock.mark += 1
        jumpDisplayTask?.cancel()
        airplayTask?.cancel()
        handOverTask?.cancel()
        switchTask?.cancel()
        cardGuardTask?.cancel()
        cardHandOverTask?.cancel()
        // If the small window is playing, `stop()` is exactly what picture-in-picture is
        // meant to prevent. The stream then stays up and is ended when the window closes.
        if let live {
            live.vm.sendSession(intent: .visible(on: false))
            if Orientierung.shared.playerPageGone(of: home.frame) { model.playerOpen = false }
            return
        }
        if !smallWindow {
            // Capture the position **before** stopping. It would still be right here, because
            // `position` is the view's state and not VLC's time, but that is an accident of
            // ordering, not a guarantee. After `stop()` VLC's time is zero, and swapping the
            // two lines would lose exactly what "continue watching" is about.
            let closing = surface?.coreClosing(at: position)
            let spot = closing?.seconds ?? position
            if closing?.counts != false { model.doneWatch(position: spot, duration: duration) }
            surface?.stop()
            hub.handIn()
            // Over the switch: if one is running it aborts, and if the new episode's start is under way the stop goes afterwards.
            let ongoing = (item: item, plan: plan)
            episodesSwitch.close {
                await model.reportStopped(item: ongoing.item, plan: ongoing.plan,
                                          seconds: spot)
            }
        }
        HandoffStage.shared.playerDistance(item.id)
        // In its own frame the transition has already rotated back.
        if Orientierung.shared.playerPageGone(of: home.frame) { model.playerOpen = false }
    }

    /// **One fade for layer and controls.** When a layer opens, the controls beneath
    /// fade out in the **same tempo** in which the blur fades in. Before, they kept
    /// going with their leisurely fade-out (0.34 s) while the layer stood after 0.2 s,
    /// and parts shimmered through the blur late.
    ///
    /// **A spring, not a fixed duration**, like the controls: whoever opens a layer and
    /// closes it right away redirects the running fade instead of seeing it restart.
    /// With reduced motion, the short crossfade from `Theme`.
    static var layersCurve: Animation {
        Motion.select
    }

    /// The spring behind ``curve(present:layer:)`` (the motion tokens select and emphasized), for what
    /// must move with the controls but is not a SwiftUI view. `nil` with reduced motion: it then does not move, it jumps.
    /// Keep the numbers equal to `curve`.
    static func controlsSpring(present: Bool, layer: Bool) -> Spring? {
        if Theme.motionReduced { return nil }
        let select = SwiftlyTokens.Motion.select, sheet = SwiftlyTokens.Motion.sheet
        if present || layer { return Spring(response: select.response, dampingRatio: select.damping) }
        return Spring(response: sheet.response, dampingRatio: sheet.damping)
    }

    /// Tells the engine where the controls start, so a subtitle never sits under the timeline.
    private func liftSubtitles(spring: Spring?) {
        guard let surface else { return }
        let top = controlsPresent ? footerTop.map { surface.convert(CGPoint(x: 0, y: $0), from: nil).y } : nil
        surface.setSubtitleLift(controlsTop: top, spacing: Theme.tileSpacing, spring: spring)
    }

    /// Fade in springy and fast, out leisurely, unless a layer takes its place; then at the layer's tempo.
    static func curve(present: Bool, layer: Bool) -> Animation {
        if Theme.motionReduced { return Theme.fadeReduced }
        if present { return Motion.select }
        return layer ? layersCurve : Motion.sheet
    }

    /// How long the fade-out from `kurve` runs.
    static func fadeOutDuration(layer: Bool) -> Duration {
        if Theme.motionReduced { return .milliseconds(140) }
        return layer ? .milliseconds(200) : .milliseconds(340)
    }

    /// Fading in makes it hittable immediately, fading out only after the fade. If
    /// the controls return before that, `task(id:)` cancels the wait.
    private func controlsGripBarCatchUp() async {
        guard !controlsPresent else { controlsGripBar = true; return }
        try? await Task.sleep(for: Self.fadeOutDuration(layer: layerOpen))
        guard !Task.isCancelled, !controlsPresent else { return }
        controlsGripBar = false
    }

    /// Carries the current state into the bridge to the group and gives it the tick;
    /// see ``Gemeinsamspieler`` for why an object and not a closure.
    private func bridgeCatchUp() {
        bridge.area = surface
        bridge.titleID = item.id
        bridge.isReady = (surface?.startReady ?? false) && imageFree && !switches
        bridge.jumpShow = { target in jumped(on: target) }
        bridge.switchTitle = { episode, _, since in toNextEpisode(episode, since: since) }
        gemeinsam.playerTick()
    }

    /// **Playback moves to another device** (``Uebergabeabgang``). The position goes
    /// to the server immediately (the other side waits for it), the controls go, the
    /// picture stops at 0.12 s and leaves as a card.
    private func handIn(an target: String, area: VLCPlayerView) {
        guard !handoverRuns else { return }
        handoverRuns = true
        let spot = position
        Task { await model.reportStopped(item: item, plan: plan, seconds: spot) }
        var without = Transaction()
        without.disablesAnimations = true
        withTransaction(without) { controlsVisible = false }
        HandoffExit.start(area: area, target: target, title: item, model: model,
                                halt: { area.pause() },
                                done: { area.stop(); close() })
    }

    /// On iPhone the own frame (`PlayerFrame`) closes; UIKit rotates back to portrait in the same transition.
    private func close() {
        live?.stop()
        AppLog.writeOut("[Player] Schließen · Wechsel \(episodesSwitch.phase) · Karte \(cardsSwitch != nil) · Rahmen \(PlayerFrame.active != nil)")
        if let frameRect = PlayerFrame.active {
            frameRect.close()
        } else {
            Orientierung.shared.playerClosed()
            dismiss()
        }
    }

    /// **Keyboard on iPad, as in the Mac player:** space pauses and plays, the arrows
    /// seek by the configured amount. With a layer open the keys belong to it; someone
    /// moving through the audio tracks should not pause the film. Own property because
    /// `body` would otherwise be too long for the type checker.
    private var keysAbbreviation: some View {
        Group {
            Button(running ? "Anhalten" : "Abspielen") { togglePlaying() }
                .keyboardShortcut(.space, modifiers: [])
            Button("\(model.backSeconds) Sekunden zurück") {
                scrub(Int32(-model.backSeconds))
            }
            .keyboardShortcut(.leftArrow, modifiers: [])
            Button("\(model.forwardSeconds) Sekunden vor") {
                scrub(Int32(model.forwardSeconds))
            }
            .keyboardShortcut(.rightArrow, modifiers: [])
        }
        .disabled(layerOpen || menu.isOpen || seasonMenu.isOpen)
        .opacity(0)
        .accessibilityHidden(true)
        // Hardware keyboard: Esc closes the open menu first (the menus are `menu`/`seasonMenu` and the layers), and only
        // with nothing open the player. One layer decides, so a single Esc never closes both (Pruefer Mac, Esc).
        .swiftlyEscapeLayer {
            if layerOpen || menu.isOpen || seasonMenu.isOpen { menu.close(); seasonMenu.close(); openLayer = nil; return }
            // An automatic skip that counts down is called off first, like Back on the Apple TV.
            if buttonPresent, layer.skipShare != nil { offeringDismiss(); return }
            // Mac, full screen: the first Esc leaves full screen, the next one closes the player.
            #if targetEnvironment(macCatalyst)
            if MacFullScreen.isOn { MacFullScreen.leave(); return }
            #endif
            close()
        }
    }

    #if targetEnvironment(macCatalyst)
    private func volumeKey(_ delta: Double) {
        macVolume.change(by: delta, on: surface)
        volumeShown()
    }

    /// The controls come with a change by key or wheel, so the slider is seen moving.
    private func volumeShown() {
        controlsVisible = true
        hideMove()
    }

    /// The keys of the desktop player (`PlayerKey`). With a menu, a sheet or the lock over the picture they are not the
    /// player's; only T closes the menu it opened.
    private func macKey(_ key: PlayerKey) -> Bool {
        if key == .tracks, !prewarm, !playerSheetOpen, menu.isOpen, menu.kind == .tracks, !seasonMenu.isOpen {
            openMenu(.tracks)
            return true
        }
        guard volumeReach.given else { return false }
        switch key {
        case .playPause: togglePlaying()
        case .back: scrub(Int32(-model.backSeconds))
        case .forward: scrub(Int32(model.forwardSeconds))
        case .louder: volumeKey(PlayerMacVolume.step)
        case .quieter: volumeKey(-PlayerMacVolume.step)
        case .mute:
            macVolume.toggleMute(on: surface)
            volumeShown()
        case .fullScreen: MacFullScreen.playerToggle()
        case .tracks: openMenu(.tracks)
        case .offering:
            // Return presses what stands there to be pressed: the pill, or the card of the next episode.
            if buttonPresent { offeringRun(); return true }
            guard !inGroup, cardPresent, cardsSwitch == nil, let episode = cardsEpisode ?? nextEpisode else { return false }
            cardRun(episode)
        }
        return true
    }

    private var volumeReach: PlayerMacVolumeReach {
        PlayerMacVolumeReach(
            free: !prewarm && !layerOpen && !playerSheetOpen && !screenLocked && !smallWindow && airplayPlan == nil,
            menus: [menu, seasonMenu])
    }
    #endif

    // MARK: - Veil

    private var scrim: some View { PlayerScrim() }

    // MARK: - Tap areas

    private var tapAreas: some View {
        ZStack {
            HStack(spacing: 0) {
                area(bearing: -1)
                area(bearing: 1)
            }

            // Where the pause button sits, tapping should also pause when it is faded out.
            // Whoever taps the middle means the button, not "show me the controls". A click means the picture (`PlayerPress`).
            //
            // Deliberately below the controls: when they are visible, the real button catches
            // the tap. Narrow enough that the two seek buttons beside it stay free.
            Color.clear
                .frame(width: SwiftlyPending.playerSeekDisc, height: SwiftlyPending.playerCenterTapHeight)
                .contentShape(Rectangle())
                .onTapGesture { onTap(bearing: nil) }
                .holdFast($holding)
        }
        .ignoresSafeArea()
        // Off in Live TV for now: up/down there zaps channels.
        .modifier(PlayerEdgeSwipeUnlessMenu(menu: menu, enabled: !isLive && !layerOpen && !smallWindow))
    }

    /// One tap toggles the controls, two seek. (A finger's; a mouse or trackpad: `PlayerPress`.)
    ///
    /// Not via `onTapGesture(count: 2)` plus `onTapGesture`: the single tap would have
    /// to wait until the double has failed (`require(toFail:)`), and that scant third
    /// of a second feels sluggish.
    ///
    /// **Two earlier versions were worse than this one.** First the first tap toggled
    /// immediately and the second undid it, so on every double tap the controls opened
    /// and closed once. Then the single tap waited `doubleTap` long: no more
    /// flicker, but the player felt sluggish since nothing happened for a quarter
    /// second after the touch.
    ///
    /// **Now the first tap toggles immediately and nothing is undone.** The second tap
    /// seeks and leaves the controls as the first set them. The UI is there at once and
    /// still nothing bobs: it opens **or** closes, never both in sequence.
    private func area(bearing: Int) -> some View {
        Color.clear
            .contentShape(Rectangle())
            .onTapGesture { onTap(bearing: bearing) }
            .holdFast($holding)
    }

    // MARK: - Hold for 2x

    /// Where a hold must not start: something covers the picture, the controls are locked, nothing plays.
    ///
    /// **Not `@Environment(\.scenePhase)`:** inside this screen it reads `.background` all the time (the log showed
    /// `scene=background` on a playing, visible player), so every hold was refused. The app's own state
    /// (`UIApplication.applicationState`, checked at the start) and `willResignActive` (ends the hold) carry the rule.
    private var holdBlocked: Bool { holdBlockedBesideMenus || menu.isOpen || seasonMenu.isOpen }

    /// `holdBlocked` without the menus: `HoldWatch` reads those itself, so an open menu does not re-evaluate the player.
    private var holdBlockedBesideMenus: Bool {
        isLive || layerOpen || screenLocked || smallWindow || airplayPlan != nil || !running
    }

    /// A tap that comes with the release of a hold is not a tap: it would pop the controls up.
    private var justHeld: Bool { holdEnded.map { Date().timeIntervalSince($0) < 0.4 } ?? false }

    private func startHold() {
        // One line per hold: it started, or which guard refused it (a hold that does nothing leaves no other trace).
        if holdBlocked {
            AppLog.writeOut("[Player] Halten: abgelehnt, gesperrt (layer=\(layerOpen) menu=\(menu.isOpen) season=\(seasonMenu.isOpen) lock=\(screenLocked) small=\(smallWindow) airplay=\(airplayPlan != nil) running=\(running))")
            return
        }
        if holdBoost { return }
        guard UIApplication.shared.applicationState == .active else {
            AppLog.writeOut("[Player] Halten: abgelehnt, App nicht aktiv (\(StatusWord.now))")
            return
        }
        guard surface?.isPlaying == true else {
            AppLog.writeOut("[Player] Halten: abgelehnt, spielt nicht")
            return
        }
        guard surface?.holdBoost(true) == true else {
            AppLog.writeOut("[Player] Halten: abgelehnt, Engine")
            return
        }
        holdBoost = true
        Theme.jerk(.lightweight)
    }

    private func endHold() {
        guard holdBoost else { return }
        holdBoost = false
        holdEnded = Date()
        surface?.holdBoost(false)
    }

    private var holdPillLayer: some View {
        VStack {
            if holdBoost { AppParts.holdBadge().transition(.opacity) }
            Spacer(minLength: 0)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(.top, SwiftlyTokens.Spacing.sm)
        .swiftlyAnimation(Motion.select, value: holdBoost)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// A press on the bare picture: the left or right half, or the middle (`nil`). What it does is `PlayerPress`'s to say.
    private func onTap(bearing: Int?) {
        if bearing != nil { sheetProbe("area-tap", true) }
        guard !justHeld else { return }
        #if targetEnvironment(macCatalyst)
        let ownsWindow = true
        #else
        let ownsWindow = false
        #endif
        let now = Date()
        let second: Bool
        if ownsWindow {
            // A double click may land anywhere; a double tap and its chain stay on one half.
            second = clicks.click(at: ProcessInfo.processInfo.systemUptime, controlsShown: controlsVisible)
            if clicks.holdsButtons {
                Task { @MainActor in
                    while clicks.holdsButtons {
                        try? await Task.sleep(for: .seconds(PlayerPress.doubleClick))
                        clicks.pass(at: ProcessInfo.processInfo.systemUptime)
                    }
                }
            }
        } else {
            let window = inSeekChain ? Self.chainTap : Self.doubleTap
            second = bearing != nil && lastPage == bearing && lastTap.map { now.timeIntervalSince($0) < window } ?? false
        }
        let action = PlayerPress.action(pointer: pressSource.pointer, ownsWindow: ownsWindow,
                                        zone: bearing == nil ? .centre : .side, live: isLive, second: second)
        if !ownsWindow, let bearing, !isLive {
            // **A chain, not a pair.** Before, `lastTap = nil` was set here, and every
            // third quick tap toggled the controls instead of continuing to seek. Now every
            // tap extends the chain.
            lastTap = now
            lastPage = bearing
            inSeekChain = second
        }
        switch action {
        case .toggleControls: controlsToggle()
        case .showControls:
            controlsVisible = true
            hideMove()
        case .playPause: togglePlaying()
        case .seek:
            // The first tap has already toggled. That stays; what is shown once is not taken back.
            if controlsVisible { hideMove() }
            scrub(Int32((bearing ?? 1) < 0 ? -model.backSeconds : model.forwardSeconds))
        case .fullScreen:
            #if targetEnvironment(macCatalyst)
            MacFullScreen.playerToggle()
            #endif
        }
    }

    /// How long a tap waits for its second.
    private static let doubleTap: Double = 0.26
    /// How long a running seek chain waits for the next tap; longer than the double
    /// tap because when seeking you tap at your own pace while watching the seek
    /// indicator.
    private static let chainTap: Double = 0.5

    // MARK: - Header, center, footer

    /// Measures for iPhone and iPad, shared with the layers so their X sits exactly on the player's X.
    private var mass: PlayerMetric {
        // Asked of the window, not the device: an iPad in Split View 1/3 or a small Stage Manager window gets the phone's
        // measures. Unmeasured (0) counts as wide, so full screen is unchanged.
        // The iPad is the iPhone with more room: the phone's measures everywhere, so the header's X sits on the
        // menu's X; only the room differs.
        let pad = false
        return PlayerMetric(pad: pad, inWindow: inWindow,
                   portrait: !pad && heightClass == .regular, safe: safeInsets)
    }

    /// For an episode the series, otherwise the title itself.
    private var titleLine: String {
        if let live {
            let row = live.tunedId.flatMap { live.row(of: $0) }
            return row?.now?.title ?? row?.channel.name ?? ""
        }
        if item.type == "Episode", let series = item.seriesName, !series.isEmpty { return series }
        return item.name
    }

    /// "Season 1 · Episode 3"; for live the channel and the time left; a movie has none.
    private var metaText: String? {
        if let live {
            guard let row = live.tunedId.flatMap({ live.row(of: $0) }) else { return nil }
            return [row.channel.number + " " + row.channel.name, row.remainingText].compactMap { $0 }.joined(separator: " \u{00B7} ")
        }
        if item.type == "Episode" {
            if let season = item.parentIndexNumber, let episode = item.indexNumber {
                return String(localized: "S\(season) · F\(episode)")
            }
            return item.contextLine
        }
        // A film shows only its title (year, runtime and genre belong to the title page), like the Apple TV app.
        return nil
    }

    /// Only episodes of a series have an episode list.
    private var hasEpisodes: Bool { item.type == "Episode" && item.seriesId != nil }

    /// **Title top left, only symbols top right.**
    ///
    /// No picture-in-picture button anymore: the small window starts by itself on
    /// swiping up. No rate, no info; both lived in the old playback menu and go with
    /// it. While scrubbing only the title remains; the symbols yield to the preview.
    /// The buttons at the top right, also as an invisible placeholder in
    /// `stateTitle` so the title gets the same width there.
    private var iconRail: some View {
        // With a menu open only the X stays (it closes the menu, `SwiftlyPlayerFullMenu`); hand over steps back with the bar.
        BarTop(close: { close() }) {
            handOverMenu.modifier(PlayerMenuStepBack(menu: menu, deaf: true))
            #if targetEnvironment(macCatalyst)
            PlayerMacVolumeEntry(volume: macVolume, surface: surface, reachable: topBarPresent && !atPush) { hideMove() }
                .modifier(PlayerMenuStepBack(menu: menu, deaf: true))
            #endif
        }
    }

    /// **The row of glass buttons above the timeline** (frame A): Folgen or Sender, Untertitel & Ton, Einstellungen, and the
    /// fixed slot at the right end that the skip and next-episode offers will take.
    private var buttonRow: some View {
        BarRow(showFolgen: isLive || hasEpisodes || !chapter.isEmpty,
               listSymbol: isLive ? "list.bullet" : "rectangle.stack.fill",
               listLabel: playerListLabel(live: isLive, episode: hasEpisodes),
               folgen: { if isLive { openMenu(.folgen) } else { toggleFolgen() } },
               tracks: { openMenu(.tracks) },
               settings: { openMenu(.settings) },
               anchors: $menuAnchors) { EmptyView() }
            .padding(.horizontal, mass.page)
            .padding(.top, mass.rowTop)
            .padding(.bottom, mass.rowBottom + mass.bottom)
    }

    /// **"Übergeben an …"**: the TVs a film can be sent to, see ``PlayOutputs``.
    /// Not in a group: the group watches here, and handing over would leave it
    /// without a word.
    @ViewBuilder private var handOverMenu: some View {
        if isLive {
            // The same button as the film player's, always there (Live gets AirPlay and the film's layout): the
            // menu lists AirPlay and, when the server has TVs, the devices.
            routeMenu
        } else if !inGroup {
            if surface?.playerModel != nil {
                // One button for the small window, AirPlay and the TVs: the system menu (no pop-up of our own).
                routeMenu
            } else {
                oldHandOverMenu
            }
        }
    }

    /// **"Übergeben an …" as the system menu**: its own small view, so the player's body (which re-runs on every position
    /// tick) neither reads the core's pages nor builds the rows.
    @ViewBuilder private var routeMenu: some View {
        if let core = live?.player ?? surface?.playerModel {
            PlayerRouteRows(menu: menu, core: core, isLive: isLive, surface: surface).disc
        }
    }

    /// Without the core (the old way plays): the system menu of the TVs.
    @ViewBuilder private var oldHandOverMenu: some View {
        let targets = PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:))
        if !targets.isEmpty {
            SwiftlyPopupMenu {
                Section {
                    ForEach(targets, id: \.deviceID) { target in
                        Button { handOver(to: target) } label: {
                            Label { Text(verbatim: target.name) } icon: { Image(icon: "tv") }
                        }
                    }
                } header: {
                    Text("Übergeben an …")
                }
            } label: {
                // glyph.control, the size of the bar glyphs beside it.
                Image(icon: "display", size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSize))
                    .font(.app(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSize), weight: Theme.overlayWeight))
                    .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                    .scaleEffect(Theme.motionReduced ? 1 : SwiftlyTokens.State.playerGlyphScale)
                    .frame(width: SwiftlyTokens.Size.playerGlass, height: SwiftlyTokens.Size.playerGlass)
                    .swiftlyGlass(.knopf, in: Circle())
                    .contentShape(Circle())
            }
            .buttonStyle(Theme.PressButton())
            .accessibilityLabel(Text("Übergeben an …"))
        }
    }

    /// **Send the running title to the TV and leave**, at this position, with these
    /// tracks. Paused at once so the TV does not start behind where this device has
    /// got to; if the TV does not take it, it plays on here. The exit is the
    /// takeover's (``HandoffExit``).
    private func handOver(to target: PlayOutput, done: @escaping () -> Void = {}) {
        guard !handoverRuns, let area = surface else { done(); return }
        let spot = position
        let wasRunning = running
        area.pause()
        handOverTask?.cancel()
        handOverTask = Task {
            let taken = await PlayOutputs.shared.handOver(item, plan: plan, at: spot,
                                                          tracks: model.playingTracks,
                                                          to: target, model: model)
            guard !Task.isCancelled else { return }
            guard taken else {
                if wasRunning { resume() }
                done()
                return
            }
            done()
            handIn(an: target.name, area: area)
        }
    }

    /// **The title top left, one layer above everything.** With the episode layer
    /// open it stays exactly here; if it lived in the header it would fade out with the
    /// controls and back in within the layer, flickering.
    /// **Wide (iPad, Mac): a title with no line under it** (a film outside a group). It hung at the top edge of the button
    /// row, 10 pt above the buttons' middle, and read small beside them: it stands on their middle, one step larger.
    private var soloTitleWide: Bool {
        Theme.roomy && !narrow && !hasEpisodes && metaText == nil && !(inGroup && gemeinsam.group != nil)
    }

    private var stateTitle: some View {
        let present = topBarPresent || openLayer == .episodes || headFlash
        return HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.lg) {
            VStack(alignment: .leading, spacing: SwiftlyPending.playerTitleGap) {
            Text(verbatim: titleLine)
                // 20 Semibold, the row heading from the ladder. Before: 19 (iPhone) and 22 (iPad)
                // in Bold, a size on no ladder, and Bold appears exactly once, at the page title.
                // Rationale is at `Playermass`.
                .font(.app(size: mass.head + (soloTitleWide ? 4 : 0), weight: .semibold))
                // Before: raw `.white`; `font` is read.
                .foregroundStyle(Theme.font)
                .lineLimit(1)
                .truncationMode(.tail)
                // In a narrow window the invisible rail takes nearly the row: the title keeps a readable floor and
                // is cut with "…" instead of collapsing to nothing.
                .frame(minWidth: narrow ? SwiftlyPending.playerTitleMinWidth : nil, alignment: .leading)
                .layoutPriority(1)
            // The episode that just started, while the real meta line is not up.
            if headFlash, !topBarPresent, let meta = metaText {
                Text(verbatim: meta)
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.bodyDefault))
                    .foregroundStyle(SwiftlyPending.playerTitleSub.color)
                    .lineLimit(1)
            }
            }
            // A title alone (a film) stands on the buttons' middle; with its line under it the block is as tall as they are.
            .frame(height: soloTitleWide ? SwiftlyTokens.Size.playerGlass : nil, alignment: .leading)
            Spacer(minLength: 0)
            iconRail
                .hidden()
                .accessibilityHidden(true)
        }
        .padding(.leading, mass.headLeading)
        .padding(.trailing, mass.headTrailing)
        .padding(.top, mass.headTop)
        .frame(maxHeight: .infinity, alignment: .top)
        .ignoresSafeArea(edges: mass.topSkip)
        .allowsHitTesting(false)
        .opacity(present ? 1 : 0)
        .animation(Self.curve(present: present, layer: layerOpen), value: present)
    }

    /// **What sits under the title** (design "Weg C"), 26 high in every case so the title never jumps: the pill for a
    /// series (opens Folgen) or a film with chapters (opens Kapitel); a quiet line for a film without; in a group the
    /// group.
    private var barLine: some View {
        HStack(spacing: SwiftlyTokens.Spacing.xs) {
            if inGroup, let group = gemeinsam.group {
                GroupsLine(name: group.name, withWhom: gemeinsam.withWhom, size: mass.meta)
            } else if hasEpisodes {
                // The quiet context line ("S1 · F3 · Episode name"); the episode list lives behind the Folgen symbol.
                Text(verbatim: pillText)
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.bodyDefault))
                    .foregroundStyle(SwiftlyPending.playerTitleSub.color)
            } else if let metaText {
                Text(verbatim: metaText)
                    .font(.swiftlyFixed(SwiftlyTokens.TypeScale.bodyDefault))
                    .foregroundStyle(SwiftlyPending.playerTitleSub.color)
            }
        }
        .lineLimit(1)
        // Top-aligned in its fixed row, so the small line hugs the title as one block instead of floating in the middle.
        .frame(height: SwiftlyPending.playerMetaRowHeight, alignment: .topLeading)
    }

    /// The Folgen symbol opens its box at its own tab: Folgen for a series, Kapitel for a film (the tab bar of the box itself
    /// comes from the core's `menus.episodes.tabs`). Pressed again it closes. With a menu open one tap turns that menu into the
    /// box, the same motion as one menu into the next (the box is a menu of the same session).
    private func toggleFolgen() {
        openMenu(.folgen, panel: hasEpisodes ? .episodes : .chapters)
    }

    /// "S1 · F3 · Episode name"; the "S1 · F3" part is the same text the meta line had.
    private var pillText: String {
        guard let metaText else { return item.name }
        return metaText + " · " + item.name
    }

    private var header: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.Spacing.lg) {
            VStack(alignment: .leading, spacing: SwiftlyPending.playerTitleGap) {
                // Placeholder only: what shows is the title from `stateTitle`, which stays while the episode layer is open.
                Text(verbatim: titleLine)
                    .font(.app(size: mass.head, weight: .semibold))
                    .lineLimit(1)
                    .opacity(0)
                    .accessibilityHidden(true)
                barLine
            }
            .swiftlyFollowsFade()
            // Before: raw `.white`; `font` is read. The meta line below sets its own `schriftLeise`.
            .foregroundStyle(Theme.font)

            Spacer(minLength: 0)

            iconRail
            .swiftlyFade(!atPush)
            .allowsHitTesting(!atPush)
        }
        // The menu's grid: title and X where the menu's title and X are.
        .padding(.leading, mass.headLeading)
        .padding(.trailing, mass.headTrailing)
        .padding(.top, mass.headTop)
        .overlay(alignment: .bottom) {
            // Below the header, centered: there it gets in the way of neither the bar nor the skip button.
            if let hint {
                Text(hint)
                    // Before: `.caption2` (11 Regular). 11 exists only as Semibold on the ladder; a sentence is a statement, so 12.
                    .font(Theme.small).foregroundStyle(Theme.font)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, mass.page)
                    .offset(y: 22)
                    .swiftlyFollowsFade()
                    .task(id: question) {
                        guard question == nil else { return }
                        try? await Task.sleep(for: .seconds(5))
                        guard !Task.isCancelled else { return }
                        self.hint = nil
                    }
            }
        }
    }

    /// The button again closes its box; another button swaps it.
    private func openMenu(_ kind: PlayerMenuKind, panel: PlayerMenuPanelTab = .episodes) {
        sheetProbe("open-\(kind)", true)
        // The season list is a second box over the Folgen box; every other button takes the place of what is open.
        let session = kind == .seasons ? seasonMenu : menu
        if kind != .seasons { seasonMenu.close() }
        if session.isOpen, session.kind == kind { session.close(); hideClock.mark += 1; return }
        hideClock.mark += 1
        // Without the core (the old way plays) the old layers stay.
        guard let core = live?.player ?? surface?.playerModel else {
            if kind == .tracks { unfoldLayer(.tracks) } else if kind == .settings { unfoldLayer(.settings) }
            return
        }
        if kind == .handoff { Task { await PlayOutputs.shared.refresh(model) } }
        session.open(kind, player: core, panel: panel)
    }

    /// Live: the channel list, the channels of the open group; picking one tunes it. It is the box of the "Folgen"
    /// button (`PlayerMenuKind.folgen`), drawn with the menu's own rows, so it opens, switches and closes like
    /// every other player menu instead of as a sheet of its own.
    private var channelBox: some View {
        let tuned = live?.tunedId
        let rows = (live?.menuChannels() ?? []).map {
            SwiftlyMenuRowSpec.check(id: $0.id, label: $0.name, detail: $0.number, selected: $0.id == tuned)
        }
        return SwiftlyMenuLevelView(spec: SwiftlyMenuLevelSpec(id: "channels", rows: rows, startsAt: tuned)) { action in
            guard case let .select(id) = action else { return }
            menu.close()
            if id != tuned { live?.select(id) }
        }
    }

    // MARK: Menu host

    /// What the menus need from the screen: the inputs only it knows and the host actions.
    private var menuHost: PlayerMenuHost {
        var host = PlayerMenuHost()
        host.inputs = { menuInputs() }
        host.perform = { performMenu($0) }
        host.quality = { limit in qualitySelection?.select(limit.map(Int.init)) }
        host.fill = { PictureModeStore.save($0 ? .fill : .original) }
        host.picture = { mode in
            PictureModeStore.save(mode)
            pictureMode = mode
        }
        host.afterPlayerAction = { pollCoreSwitch() }
        host.sleepDeadlineMs = { surface?.coreSleepDeadlineMs }
        if !isLive, surface?.isPiPPossible == true { host.openSmallWindow = { surface?.startPiP() } }
        return host
    }

    private func menuInputs() -> PlayerMenusInputs {
        let group = inGroup ? gemeinsam.group.map { current in
            PlayerMenuGroup(name: current.name,
                            members: gemeinsam.participants.map { PlayerMenuGroupMember(name: $0, me: false, status: .watching) })
        } : nil
        var devices = PlayOutputs.shared.targets.map {
            PlayerMenuHandoffDevice(id: $0.id, name: PlayTargets.name(of: $0), kind: .tv, detail: nil)
        }
        #if DEBUG
        // Live run only (`-SwiftlyLiveDemoDevices`): the fixture server has no takeover devices, so the box would only show its empty text.
        if LiveRun.demoDevices {
            devices = zip(LiveRun.demoDeviceIDs, ["Wohnzimmer", "Schlafzimmer"]).map { PlayerMenuHandoffDevice(id: $0, name: $1, kind: .tv, detail: "Apple TV") }
        }
        #endif
        let seasons = seasonPicker.seasons.map { SeasonRow(id: $0.id, name: $0.shownSeasonName, number: $0.indexNumber.map(Int64.init)) }
        return PlayerMenusInputs(language: AppCore.language,
                                 techBadge: UserDefaults.standard.bool(forKey: "technikschild"), group: group,
                                 look: model.subtitleLook.info, seasons: seasons, shownSeason: seasonPicker.selected?.id,
                                 handoff: menu.handoffBusy.map { .handing(devices: devices, busy: $0) } ?? .devices(devices: devices),
                                 system: .here)
    }

    /// The actions the core hands back: only the screen can do them.
    private func performMenu(_ action: PlayerMenuAction) {
        switch action {
        case let .look(info): model.subtitleLook = SubtitleLook(info)
        case let .techBadge(on): UserDefaults.standard.set(on, forKey: "technikschild")
        case .leaveGroup: menu.close(); close()
        case .startTogether: menu.close(); gemeinsam.openCreate(for: item, on: .player)
        case .lockScreen:
            menu.close()
            withTransaction(Transaction(animation: nil)) { controlsVisible = false }
            withAnimation(Motion.select) { screenLocked = true }
        case .reportProblem: menu.close(); reportProblem?()
        case .searchSubtitles: menu.close(); searchFirst = true; unfoldLayer(.tracks)
        case let .selectSeason(id): AppLog.writeOut("[Staffel] perform selectSeason \(id)"); seasonPicker.chosen = id; seasonMenu.close()
        case let .handoff(sessionId):
            guard let session = PlayOutputs.shared.targets.first(where: { $0.id == sessionId }),
                  let target = PlayOutput(session: session) else { return }
            menu.handoffBusy = sessionId
            if let live { live.handOver(deviceId: target.deviceID, name: target.name); menu.handoffBusy = nil; menu.close(); return }
            handOver(to: target) { menu.handoffBusy = nil }
        case .airPlay: menu.close(); airPlayShow += 1
        // Run by the core. No `default`: a new action of the core has to be answered here.
        case .player, .open: break
        }
    }

    /// The core's season button of the episodes panel (the open season); `nil` for a film or without the core. Read while
    /// the panel draws, so the menus' model is not made here: `episodesPanel` does that when the player changes.
    private var seasonButton: PlayerMenuValueRow? {
        guard !isLive, surface?.playerModel != nil else { return nil }
        menu.host = menuHost
        return menu.model?.menus.episodes.seasonButton
    }

    private func unfoldLayer(_ target: PlayerLayer) {
        hideClock.mark += 1
        lastOpened = target
        openLayer = target
    }

    private func layerClose() {
        openLayer = nil
    }

    /// **Every sheet that starts from the player lives here, on the player.** On iPhone the player is a UIKit frame
    /// (`PlayerFrame`, `.fullScreen`) over the pages: a sheet hosted by the page below (`SharedFlows` in `MainView`) is
    /// drawn UNDER the frame, unseen and unreachable, and the player behind its invisible scrim took no taps
    /// So the player hosts its own copies of those sheets, above all its layers
    /// (the overlay on `liveWatched`), and opens them on its stage (`SharedModel.SheetStage.player`). Adding a sheet:
    /// put it here, never assign `createFor` / `sheet` from the player (Werkzeuge/check-player-sheets.sh guards both);
    /// LiveTests/PlayerSheetHostTests proves each one on top and the player answering afterwards.
    private var playerSheets: some View {
        ZStack {
            SeerrTitleMenuSheets(menu: seerrMenu, model: model, deleted: {})
            SharedCreateSheet(stage: .player)
        }
        // The report row needs the core to know the account's rights; nothing else in the player reads the account,
        // so without this the row stayed away until some other screen had done it.
        .task(id: model.seerr.connected) {
            await model.seerr.start.wait()
            seerrRead = model.seerr.connected ? await model.seerr.hub.ready() : false
        }
    }

    /// A menu or a sheet started or stopped covering the picture: the hide clock starts over after it, and the card's countdown
    /// pauses while covered and resumes on close. A menu opened without the controls (or kept open while they hide) still
    /// covers the card. A sheet of the player (report, "Gemeinsam schauen") covers it the same way: before, the next episode
    /// started under the open sheet, and its switch card covered the player at the moment the sheet was cancelled.
    private func coveredChanged() {
        let open = pictureCovered
        if !open { hideClock.mark += 1 }
        layer.controls(opened: open || controlsVisible)
        fillSet()
    }

    /// The controls go away after a few idle seconds (run by `PlayerHideTimer` on every mark of `hideClock`).
    private func hideWhenIdle() async {
        // Remove nothing while standing: whoever paused is not looking at the picture but wants to see the controls.
        // Nor under the start veil: the top bar stays up while the stream is still answering (the core's rule,
        // `playerVeilUp`), the four seconds start when the picture is free (see the `imageFree` change below).
        guard !prewarm, controlsVisible, running, !voiceOverAn, !toggleAn, !veilHoldsControls else { return }
        var hideAfter = 4.0
        #if DEBUG
        // UI test only: the controls go away sooner, so the slot is seen with them away.
        let args = ProcessInfo.processInfo.arguments
        if let at = args.firstIndex(of: "-SwiftlyHideAfter"), at + 1 < args.count, let t = Double(args[at + 1]) { hideAfter = t }
        #endif
        try? await Task.sleep(for: .seconds(hideAfter))
        guard !Task.isCancelled, !atPush, !layerOpen, !pictureCovered else { return }
        #if targetEnvironment(macCatalyst)
        // Not while the volume slider is out: its closing starts the clock over.
        guard !macVolume.open else { return }
        #endif
        controlsVisible = false
    }

    /// Proof hook (DEBUG, `-SwiftlyAutoMenu folgen|tracks|settings`): pauses, then opens the menu four times by itself and
    /// logs the longest frame of the second after each opening, with no XCUITest attached (Folgen opened in
    /// 111-129 ms under XCUITest; a test app without our code took 17-29 ms alone and 33-50 ms with XCUITest polling).
    private func autoMenuProbe() async {
        #if DEBUG
        let args = ProcessInfo.processInfo.arguments
        guard !prewarm, let at = args.firstIndex(of: "-SwiftlyAutoMenu"), at + 1 < args.count else { return }
        let kind: PlayerMenuKind = switch args[at + 1] { case "tracks": .tracks; case "settings": .settings; default: .folgen }
        try? await Task.sleep(for: .seconds(6))
        if running { togglePlaying() }
        for round in 1...4 {
            try? await Task.sleep(for: .seconds(2))
            let meter = FrameMeter()
            openMenu(kind)
            let longest = await meter.longest(over: 1)
            AppLog.writeOut("[Probe] auto-menu \(args[at + 1]) open\(round) longest=\(String(format: "%.1f", longest)) ms")
            menu.close()
        }
        #endif
    }

    /// `-SwiftlyLiveDir` only: one `player-state` line per change of the states the sheet tests judge the player by.
    private func sheetProbe(_ what: String, _ now: Bool) {
        #if DEBUG
        guard ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveDir") else { return }
        LiveRun.event(["kind": "player-state", "changed": what, "to": now, "sheet": playerSheetOpen, "controls": controlsVisible,
                       "running": running, "layer": openLayer.map { "\($0)" } ?? "-", "locked": screenLocked, "imageFree": imageFree,
                       "veil": veilHoldsControls, "menu": menu.holdsPlayback, "covered": pictureCovered])
        #endif
    }

    /// Raised when a player sheet closes. While a sheet is up the whole player is `accessibilityHidden`; when it comes back,
    /// the centre play/pause button was listed in half the runs with the whole player as its frame (0, 0, 874, 402):
    /// the accessibility node kept the frame of the wrapper it was rebuilt under. A new identity gives it a fresh node.
    @State private var transportEpoch = 0

    /// One of `playerSheets` is open (the player hides for accessibility meanwhile).
    private var playerSheetOpen: Bool {
        seerrMenu.sheetOpen || (gemeinsam.createFor != nil && gemeinsam.createStage == .player)
    }

    /// Something covers the picture: a menu (ours or Apple's) or one of the player's sheets. The next-episode countdown,
    /// the hide timer and the pinch rest meanwhile. The sheets start from the menu and close it (`performMenu`): without
    /// them here, the menu's hold ended the moment the sheet rose, the 12 s fixture episode ended under the sheet and the
    /// next one started beneath it; at cancel the switch card still covered the player (PlayerSheetHostTests).
    private var pictureCovered: Bool { menu.holdsPlayback || playerSheetOpen }

    /// "Problem melden": only for an account that may report to Seerr. The layer closes, the sheet opens with the
    /// season, episode and the position the player is at now.
    private var reportProblem: (() -> Void)? {
        guard model.seerr.connected, seerrRead,
              model.seerr.hub.titleMenu().contains(where: { $0.kind == .reportProblem }) else { return nil }
        return {
            layerClose()
            let now = surface?.positionSeconds
            Task { await seerrMenu.start(.reportProblem, model: model, item: item, seconds: now) }
        }
    }

    /// The server has a new subtitle track for this title: reload it at the position (the same path as a quality
    /// change), so the track list and the picture pick it up.
    private func subtitleAdded(_ index: Int?) {
        AppLog.writeOut("[Untertitel] Suche: neuer Titel-Stand (Spur \(index.map(String.init) ?? "-")), neu laden bei \(Int(position)) s")
        if let index { searchedSubtitle = (item.id, index) }
        layerClose()
        preparation.forget()
        toNextEpisode(item, since: position)
    }

    @ViewBuilder
    private func layersView(_ which: PlayerLayer) -> some View {
        switch which {
        case .tracks:
            TracksLayer(surface: surface, mass: mass,
                        search: model.session.flatMap { session in
                            AppCore.shared.subtitleSearch(session: session, itemID: item.id, language: model.subtitleLanguage) == nil
                                ? nil
                                : SubtitleSearchLink(
                                    make: { AppCore.shared.subtitleSearch(session: session, itemID: item.id, language: model.subtitleLanguage) },
                                    added: subtitleAdded)
                        },
                        startsInSearch: searchFirst,
                        close: { searchFirst = false; layerClose() })
        case .settings:
            SettingLayer(surface: surface, mass: mass, sleepMinutes: surface?.coreSleepMinutes.map(Int.init), sleepDeadlineMs: surface?.coreSleepDeadlineMs, onSleep: { surface?.coreSleep($0) },
                              quality: qualitySelection,
                              gemeinsam: inGroup ? gemeinsam : nil,
                              groupLeave: { close() },
                              report: reportProblem,
                              close: layerClose)
        case .chapters:
            episodesPanel(startTab: .chapters)
        case .episodes:
            episodesPanel(startTab: .episodes)
        }
    }

    private func episodesPanel(startTab: PlayerMenuPanelTab, boxed: Bool = false, sheet: Bool = false) -> some View {
        let given = menu.model?.menus.episodes.tabs ?? []
        let tabs = !given.isEmpty ? given : (hasEpisodes ? (chapter.isEmpty ? [.episodes] : [.episodes, .chapters]) : [.chapters])
        return EpisodesLayer(model: model, item: item, title: titleLine, mass: mass, picker: seasonPicker,
                          seasonButton: seasonButton, anchors: $menuAnchors,
                          openSeasons: { openMenu(.seasons) },
                          tabs: tabs, startTab: startTab, chapters: surface?.coreChapters,
                          chapterPreview: { trickplay.image(at: $0, model: model, core: .some($1)) },
                          jumpToChapter: { surface?.coreJump(toChapter: $0) },
                          boxed: boxed, sheet: sheet, position: position,
                          close: { boxed ? menu.close() : layerClose() }) { episode in
                if boxed { menu.close() } else { layerClose() }
                // Tapping the running episode means: keep watching.
                guard episode.id != item.id else { return }
                // In a group nobody switches alone: the choice sets the queue, and everyone loads the episode.
                if inGroup { gemeinsam.bitTitle(episode.id); return }
                toNextEpisode(episode, since: episode.resumeFrom ?? 0)
            }
            .preparesMenus(menu, for: isLive ? nil : surface?.playerModel)
    }

    /// Centered in the picture, not at the bottom edge, so the thumb is near in both orientations and the symbols do not sit in the subtitles.
    @ViewBuilder private var centerControls: some View {
        if !isLive { seekControls }
    }

    private var seekControls: some View {
        // Both sides draw the same way: the bare arrow (mirror twins) with the number set by the part. The 10 s icons with a
        // drawn-in number made back and forward look unlike as soon as the two jumps differed.
        func arrow(_ base: String, _ seconds: Int) -> (symbol: String, seconds: Int) {
            AppIcon.asset(for: base) != nil ? (base, seconds) : ("\(base).\(seconds)", 0)
        }
        let back = arrow("gobackward", model.backSeconds)
        // Forward further than backward: forward skips intro and ads, backward you look for a sentence.
        let forward = arrow("goforward", model.forwardSeconds)
        return SwiftlyPlayerTransport(
            mode: .video, compact: narrow, running: running, waiting: phase.stalls,
            backSymbol: back.symbol, backSeconds: back.seconds,
            forwardSymbol: forward.symbol, forwardSeconds: forward.seconds,
            tickBack: tickBack, tickForward: tickPre,
            labels: (Text("\(model.backSeconds) Sekunden zurück"), Text("Anhalten"), Text("Abspielen"),
                     Text("\(model.forwardSeconds) Sekunden vor")),
            icon: playerIcon,
            onBack: { scrub(Int32(-model.backSeconds)) },
            onToggle: { togglePlaying() },
            onForward: { scrub(Int32(model.forwardSeconds)) })
        .appParts()
        .onChange(of: running) { _, new in PlayTapProbe.shown(running: new) }
    }

    /// Only the bar, full width: elapsed time on the left, remaining on the right. The title now sits at the top.
    @ViewBuilder private var footer: some View {
        VStack(spacing: 0) {
            Group { if let live { liveFooter(live) } else { titleFooter } }
                .swiftlyFollowsFade()
            buttonRow
        }
    }

    /// Live: no timeline to grab. The programme's range, how far it is, and the time left (all from the core's channel row).
    private func liveFooter(_ live: LiveStore) -> some View {
        let row = live.tunedId.flatMap { live.row(of: $0) }
        return SwiftlyPlayerLiveRow(start: row?.now.map { Self.clock($0.start) } ?? "",
                                    share: Double(min(max(row?.progress ?? 0, 0), 1)),
                                    end: row?.now.map { Text(verbatim: Self.clock($0.end)) },
                                    after: row?.afterText, barHeight: mass.bar, spoken: row?.remainingText ?? "",
                                    device: mass.pad ? .pad : .phone,
                                    startReserve: PlayerTimeReserve.start, endReserve: PlayerTimeReserve.end)
        .appParts()
        .padding(.horizontal, mass.page)
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { footerTop = $0 }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { clock.barWidth = Double($0) }
    }

    private static func clock(_ utcMs: Int64) -> String {
        AppClock.text(Date(timeIntervalSince1970: Double(utcMs) / 1000))
    }

    private var titleFooter: some View {
        TimeStrip(clock: clock, atPush: atPush,
                  font: mass.time, pad: mass.pad, sliderTop: mass.sliderTop,
                  preview: { trickplay.image(at: $0, model: model, core: surface?.corePreview) },
                  // **Both boundaries, not only the start.** Where the intro starts does not say where it ends, and that is what you want to see before you grab.
                  marks: sections.flatMap { [$0.from, $0.until] },
                  chapter: chapter,
                  moved: { now in
                      // Coalesced to ~30 Hz; the release sends its own final value (`scrubEnd`).
                      if atPush, scrubThrottle.accept(at: ProcessInfo.processInfo.systemUptime) { surface?.scrubMove(to: now) }
                  }) { schiebt in
            if schiebt { scrubBegan() } else { scrubEnded() }
        }
        .frame(height: mass.bar)
        .padding(.horizontal, mass.page)
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { footerTop = $0 }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { clock.barWidth = Double($0) }
    }

    /// The finger took the scrubber (or the picture, for a relative swipe): light haptic, the time row shows the preview.
    private func scrubBegan() {
        // **The scrubber is the component where the finger rests longest**, and the whole app
        // used to have exactly one haptic, none in the player. Touching and
        // releasing are the two moments when the hand expects an answer: light on
        // grabbing, medium on letting go, because the jump then really happens.
        // Haptics stay on under Reduce Motion.
        Theme.jerk(.lightweight)
        atPush = true
        scrubThrottle.reset()
        hideClock.mark += 1
        // In a group the release is a request to the server (`scrubEnded`), so the core hears of neither.
        if !inGroup { surface?.scrubStart() }
    }

    /// The finger let go: the one seek, to the position the time row shows.
    private func scrubEnded() {
        // Reset explicitly: otherwise atPush would stay set and the time display would never be updated again.
        atPush = false
        Theme.jerk(.medium)
        if inGroup { gemeinsam.bitJump(on: position) }
        else { surface?.scrubEnd(to: position) }
        jumped(on: position)
        hideMove()
    }

    // MARK: - Relative seek by swiping across the picture

    /// Where a swipe over the picture must not seek: a menu or sheet, the lock, Picture in Picture, AirPlay, live,
    /// a covered picture and a title without a length. A paused title may be swiped.
    private var swipeSeekBlocked: Bool {
        isLive || layerOpen || screenLocked || smallWindow || airplayPlan != nil || menu.isOpen || seasonMenu.isOpen
            || pictureCovered || surface == nil || duration <= 0
    }

    private func swipeSeekChanged(_ g: DragGesture.Value) {
        if case .idle = swipeSeek {
            // Decided once, on the first move past the drag threshold: a swipe that starts vertical never turns into a seek.
            let band = g.startLocation.y > SwiftlyPending.edgeClearTop && g.startLocation.y < swipeArea.height - SwiftlyPending.edgeClearBottom
            guard band, !swipeSeekBlocked,
                  RelativeSeek.engages(translation: g.translation, startX: g.startLocation.x, width: swipeArea.width) else {
                swipeSeek = .refused
                return
            }
            swipeSeek = .engaged(from: position)
            endHold()
            controlsVisible = true
            scrubBegan()
        }
        guard case let .engaged(from) = swipeSeek else { return }
        position = RelativeSeek.target(start: from, dx: g.translation.width, width: swipeArea.width, duration: duration)
    }

    private func swipeSeekEnded() {
        defer { swipeSeek = .idle }
        guard case .engaged = swipeSeek else { return }
        scrubEnded()
    }

    /// The gesture was taken away (Control Center, a call, a system gesture): back to where it began, no jump.
    private func swipeSeekCancelled() {
        defer { swipeSeek = .idle }
        guard case let .engaged(from) = swipeSeek else { return }
        position = from
        atPush = false
        // The core has no "cancel scrub": it is closed on the position the swipe began at, so nothing moves.
        surface?.scrubEnd(to: from)
        hideMove()
    }

    private func jumpBackMessage(_ display: (bearing: Int, seconds: Int)) -> some View {
        HStack(spacing: 0) {
            if display.bearing > 0 { Spacer() }
            JumpMark(bearing: display.bearing, seconds: display.seconds)
                // Without its own identity SwiftUI does not rebuild the view on two jumps in a row, so the rotation would not happen.
                .id(display.bearing < 0 ? -tickBack : tickPre)
            if display.bearing < 0 { Spacer() }
        }
        .padding(.horizontal, (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg + SwiftlyTokens.Spacing.sm))
        .allowsHitTesting(false)
        .transition(.opacity)
    }

    /// Which button applies now: skip, advance or none.
    ///
    /// **It is the same button.** Design and place stay; only label, symbol and timing
    /// change. The rule behind it lives in the package so it is the same on all four
    /// platforms.
    private func refreshOffering() {
        let base: ButtonOffering = switches ? .nobody
            : SectionLogic.offering(position: position, duration: duration,
                                    sections: sections, hasNextEpisode: nextEpisode != nil)
        let now = switches ? base : surface?.coreOffering(base: base) ?? base
        if now != offering { offering = now }
    }

    /// The press on it.
    private func offeringRun() {
        layer.pressed()
        switch offering {
        case .nobody:
            break
        case let .skip(to, _):
            // Medium, like releasing the scrubber: skipping a segment moves the film by minutes, not seconds.
            Theme.jerk(.medium)
            AppLog.writeOut("[Angebot] Überspringen auf \(String(format: "%.1f", to)) von \(String(format: "%.1f", position)) · Auto-Überspringen \(autoSkip ? "an" : "aus")")
            // Like a manual seek: set the position, jump, and briefly keep the display from being overwritten.
            if inGroup { gemeinsam.bitJump(on: to) }
            else if surface?.coreDecides == true { surface?.corePressOffer() }
            else { surface?.seek(toSeconds: to) }
            jumped(on: to)
            hideMove()
        case .nextEpisode:
            // Light: a tick that the press arrived; the switch itself is clearly visible.
            Theme.jerk(.lightweight)
            if surface?.coreDecides == true { surface?.corePressOffer(); pollCoreSwitch() }
            else if let nextEpisode { toNextEpisode(nextEpisode) }
        }
    }

    /// **The X on the skip button**: the offer goes away and nothing is skipped, not even by "Skip intro and outro
    /// automatically" (`OfferingLayer.close` ends the countdown, `takeAutoSkip` answers no afterwards). The same step as
    /// Back / the VoiceOver escape; the desktop pill's X does the same.
    private func offeringDismiss() {
        let share = layer.skipShare
        let closed = layer.close()
        if closed { surface?.coreDismissOffer() }
        // A DEBUG/DEVLOG line, so a run can prove the X ended the countdown and no jump follows.
        AppLog.writeOut("[Angebot] X: \(closed ? "abgebrochen" : "nichts zu schließen") · Auto-Überspringen \(autoSkip ? "an" : "aus")"
            + " · Füllung \(share.map { String(format: "%.2f", $0) } ?? "-") · Position \(String(format: "%.1f", position))")
        fillSet()
    }

    /// The core decided to switch (press, auto skip, card countdown out, end of file): the screen runs the switch.
    private func pollCoreSwitch() {
        guard let calls = surface?.coreTakeCalls() else { return }
        // The title ran out and nothing follows (the core's rule): back to the page before it, as with the X.
        if calls.close {
            // The end, not the last tick before it: the page behind and the download read it on the way out.
            if let core = surface?.coreTransport?.value { position = core.position }
            // The small window goes with it; left on, the close would keep its stream.
            smallWindow = false
            close()
            return
        }
        if let chosen = calls.quality {
            model.alwaysDirectPlay = chosen.directPlay
            if !chosen.directPlay { model.bitratesLimit = Int(chosen.limit) }
            AppLog.writeOut("[Qualität] \(chosen.directPlay ? "Direct Play" : "\(chosen.limit) Mbit/s") — neu laden bei \(Int(position)) s")
            layerClose()
            surface?.coreQualityWish = true
        }
        if calls.forgetPrepared { preparation.forget() }
        // The core says when (Prebuffer, no group); the screen only fetches the plan.
        if let id = calls.prepareNext, prebufferAllowed, let episode = nextEpisode, episode.id == id {
            preparation.prepare(episode) { await model.plan(for: episode, keeping: plan.source, still: true) }
        }
        guard let call = calls.switchTo else { return }
        // The same id is the reload of a quality choice.
        guard let episode = call.id == item.id ? item : nextEpisode.flatMap({ $0.id == call.id ? $0 : nil }) else { return }
        let fromCard = call.fromCard || cardTapped
        cardTapped = false
        if call.fromCard { AppLog.writeOut("[Karte] Countdown abgelaufen") }
        toNextEpisode(episode, since: call.since, fromCard: fromCard)
    }

    // MARK: - Actions

    /// Commands from the Jellyfin dashboard.
    private func execute(_ command: RemoteCommand) {
        if inGroup {
            switch command {
            case .pause:  if running { gemeinsam.bitToggle(runningCurrently: true) }
            case .proceed: if !running { gemeinsam.bitToggle(runningCurrently: false) }
            case .toggle: gemeinsam.bitToggle(runningCurrently: running)
            case .stop: close()
            case let .jumpOn(seconds): gemeinsam.bitJump(on: seconds)
            case .forward: scrub(Int32(model.forwardSeconds))
            case .back: scrub(Int32(-model.backSeconds))
            case .next, .previous: break
            }
            controlsVisible = true
            hideMove()
            return
        }
        switch command {
        case .pause:
            surface?.pause()
            withAnimation(Theme.toggle) { running = false }
        case .proceed where surface?.coreGoOn() == true, .toggle where !running && surface?.coreGoOn() == true:
            pollCoreSwitch()
        case .proceed:
            resume()
            withAnimation(Theme.toggle) { running = true }
        case .toggle:
            if running { surface?.pause() } else { resume() }
            withAnimation(Theme.toggle) { running.toggle() }
        case .stop:
            // **Another device takes over** (hint came shortly before): the picture leaves as a card. Otherwise (dashboard, other app) as usual.
            if let target = model.handoffTargetTake(), let area = surface {
                handIn(an: target, area: area)
            } else {
                surface?.stop()
                close()
            }
        case let .jumpOn(seconds):
            surface?.seek(toSeconds: seconds)
            jumped(on: seconds)
        case .forward:
            scrub(Int32(model.forwardSeconds))
        case .back:
            scrub(Int32(-model.backSeconds))
        case .next:
            if let nextEpisode { toNextEpisode(nextEpisode) }
        case .previous:
            break
        }
        controlsVisible = true
        hideMove()
    }

    /// Pause and resume, from the center of the picture as from the button. Set the
    /// state and follow up on everything that hangs off it.
    ///
    /// `togglePlaying` inverts; that is right for the button in the picture but
    /// wrong for an external command that explicitly says "play" or "pause".
    private func runState(_ an: Bool) {
        // Same role as in `ausfuehren`, so the same token: toggle 0.10. Before: easeOut 0.12, two values for one toggle.
        withAnimation(Theme.toggle) { running = an }
        controlsVisible = true
        hub.stateCatchUp(position: position, running: an, tempo: tempo)
        hideMove()
        // Reported on VLC's callback (`runsReported`), not here.
    }

    /// Resume at the viewer's request: after a long pause a bit back
    /// (``Pausenruecksprung``). The display takes the target at the same moment so the
    /// bar does not first show the old position.
    private func resume() {
        guard let target = surface?.resume(jumpBack: !inGroup) else { return }
        jumped(on: target)
    }

    private func togglePlaying() {
        guard !isLive else { return }
        if inGroup {
            gemeinsam.bitToggle(runningCurrently: running)
            controlsVisible = true
            hideMove()
            return
        }
        // The button flips with the finger; the engine's report (`runsReported`) confirms or rolls it back. Same token as
        // the external commands in `ausfuehren`: toggle 0.10.
        if !running, surface?.coreGoOn() == true { return pollCoreSwitch() }
        let wanted = !running
        PlayTapProbe.mark("tap", running: wanted)
        if running { surface?.pause() } else { resume() }
        runWish = RunWish(on: wanted, at: Date())
        withAnimation(Theme.toggle) { running = wanted }
        controlsVisible = true
        hub.stateCatchUp(position: position, running: wanted, tempo: tempo)
        hideMove()
        // Progress reporting goes through `runsReported`, not from here.
    }

    private func scrub(_ seconds: Int32) {
        guard !isLive else { return }
        // Button **and** double tap run through here, so the feedback sits in one place.
        // Light, not medium: a ten-second seek is smaller than releasing the scrubber, and
        // the double tap is often triggered several times in a row.
        Theme.jerk(.lightweight)
        // Compute the target before the jump: from a still-open target, not from where VLC currently stands.
        let target = PlaybackTick.target(um: Double(seconds), state: displayState)
        if inGroup {
            // A request to the group; the jump happens when the command arrives.
            gemeinsam.bitJump(on: max(0, target))
        } else {
            surface?.jump(seconds: seconds)
        }
        jumped(on: target)
        if seconds < 0 { tickBack += 1 } else { tickPre += 1 }
        // **Tapped repeatedly, it counts up**: +10 s, +20 s, +30 s while the indicator of the previous jumps in the same direction is still up.
        let bearing = seconds < 0 ? -1 : 1
        let untilFrom = jumpDisplay.flatMap { $0.bearing == bearing ? $0.seconds : nil } ?? 0
        jumpDisplay = (bearing, untilFrom + Int(abs(seconds)))
        jumpDisplayTask?.cancel()
        jumpDisplayTask = Task {
            try? await Task.sleep(for: .milliseconds(700))
            guard !Task.isCancelled else { return }
            jumpDisplay = nil
        }
        if controlsVisible { hideMove() }
        // Reported via `jumpReported`, with the target position instead of the old one.
    }

    /// What the timeline currently shows, as the state for the shared rules.
    private var displayState: PlaybackTick.Snapshot {
        var state = PlaybackTick.Snapshot(position: position, duration: duration)
        state.leap = leap
        return state
    }

    /// **Every seek, whichever way:** timeline and button stand on the target
    /// immediately, not only when VLC catches up. The tick hands over to VLC's time as
    /// soon as VLC is there.
    private func jumped(on target: Double) {
        var state = displayState
        PlaybackTick.jumped(&state, target: target)
        position = state.position
        leap = state.leap
        // A seek into the outro or to the end: the card's countdown starts over (seeked to the end, continues immediately).
        layer.jumped()
        if countdownShare != nil { fillClock = FillClock() }
        offeringCatchUp(elapsed: 0)
        #if DEBUG
        if JumpRun.an || OfflineRun.an { AppLog.writeOut("[Sprung] Anzeige \(String(format: "%.1f", position)) · Angebot \(offering)") }
        #endif
    }

    /// Adjust the overlay to the displayed position. With `elapsed: 0` directly
    /// after a seek, otherwise once per tick.
    ///
    /// - Returns: `true` if the countdown has now expired.
    @discardableResult
    private func offeringCatchUp(elapsed: Double) -> Bool {
        guard !switches else { return false }
        // The core's offer can change without the clock moving.
        refreshOffering()
        var new = layer
        // "Skip intro and outro automatically": the offer shows first (button fill / card
        // countdown) and acts only when that has run out; closing it cancels the action.
        new.autoSkip = autoSkip
        let autoNext = autoSkip && SectionLogic.automatic(position: position, duration: duration,
                                                          sections: sections,
                                                          hasNextEpisode: nextEpisode != nil) != nil
        // **The core decides the card** (its offer is the card; the screen only draws it with its layer). The old
        // rule below plays only when the old way plays (`coreOfferFeed` is `nil` then).
        let fed = surface?.coreOfferFeed(base: offering, position: position, duration: duration)
        let done = new.tick(offering: fed?.offering ?? offering,
                                cardDue: fed?.cardDue ?? ((model.nextAutomatic || autoNext) && SectionLogic.cardDue(position: position, duration: duration,
                                                                           sections: sections,
                                                                           hasNextEpisode: nextEpisode != nil,
                                                                           remainingWindow: EpisodeCard.remainingWindow)),
                                running: OfferingLayer.clocksRun(playing: running && imageFree && !atPush, menuOpen: pictureCovered),
                                elapsed: elapsed,
                                countdown: fed?.countdown ?? SectionLogic.countdown(position: position, duration: duration,
                                                                     sections: sections,
                                                                     remainingWindow: EpisodeCard.remainingWindow),
                                // At the end of the file the countdown keeps running.
                                atEnd: EpisodeEnd.atEnd(position: position, duration: duration) && !atPush)
        // If the skip button fades out by itself (`buttonDuration`), it should go as softly
        // as it came: the tick runs without animation, so animate the visibility change
        // explicitly here.
        if new.display.visible != layer.display.visible {
            withAnimation(Motion.sheet) { layer = new }
        } else {
            layer = new
        }
        fillSet()
        // The core acts (`takeAutoSkip` still clears the flag so it does not pile up).
        if layer.takeAutoSkip(), surface?.coreDecides != true { offeringRun() }
        return done
    }

    /// **The episode change** (v2 "Übergang"): with the switch the old picture shrinks to 94 % and dims; once the new episode's first
    /// frame is up it grows back and comes in from a 4 pt blur, 0.45 s. Not for the card's own zoom (it has its motion), not in
    /// live, no motion under Reduce Motion.
    private func changeMotion(starting: Bool) {
        guard !isLive, !Theme.motionReduced else { return }
        if starting {
            guard cardsSwitch == nil, !changeShrunk else { return }
            changeFrom = item.id
            withAnimation(SwiftlyMotion.easeOut(SwiftlyPending.playerChangeTime)) { changeShrunk = true }
        } else if changeShrunk {
            // A failed switch keeps the old picture: it just comes back. A new one waits for its first frame.
            if item.id == changeFrom { changeRelease(blurred: false) }
            else if imageFree { changeRelease(blurred: true) }
        }
    }

    private func changeRelease(blurred: Bool) {
        guard changeShrunk else { return }
        var still = Transaction()
        still.disablesAnimations = true
        withTransaction(still) { changeBlur = blurred ? SwiftlyPending.playerChangeBlur : 0 }
        withAnimation(SwiftlyMotion.easeOut(SwiftlyPending.playerChangeTime)) {
            changeShrunk = false
            changeBlur = 0
        }
    }

    /// The head shows "S1 · F4" for 3 s when another episode starts, also with the controls away.
    private func headShow() {
        guard !isLive, !prewarm else { return }
        headTask?.cancel()
        withAnimation(SwiftlyMotion.easeOut(SwiftlyPending.playerSlotIn)) { headFlash = true }
        headTask = Task {
            try? await Task.sleep(for: .seconds(SwiftlyPending.playerChangeHead))
            guard !Task.isCancelled else { return }
            withAnimation(SwiftlyMotion.easeOut(SwiftlyPending.playerSlotOut)) { headFlash = false }
        }
    }

    private func fillSet() {
        defer {
            #if DEBUG
            LiveRun.fillClockProbe = fillClock
            LiveRun.countdownRunProbe = layer.countdownRun
            #endif
        }
        // The card's countdown, or the skip button's with automatic skipping.
        fillClock.set(share: countdownShare ?? layer.skipShare, running: OfferingLayer.clocksRun(playing: running && imageFree && !atPush, menuOpen: pictureCovered),
                             length: countdownShare != nil ? layer.countdownLength : OfferingLayer.buttonDuration)
    }

    /// Switches to the next episode in the running player instead of jumping back to
    /// the overview.
    ///
    /// **The sequence lives in the package** (`EpisodeSwitch`): latch, stop and plan
    /// side by side, cancel on close, stop exactly once. It used to exist three times
    /// by hand, on tvOS and on the Mac, and drifted apart. What remains here is what
    /// only this view knows: which of its states belong to the episode.
    /// - Parameter ab: start position, from the episode list the resume point, when
    /// advancing always the start.
    /// Direct Play or cap: only when played from the server.
    ///
    /// **And not in a group.** The switch reloads the title and reports stop and start
    /// to the server, bypassing the group: it learns nothing and you continue alone at
    /// the old position. As with advancing to the next episode, the choice is therefore
    /// omitted in a group.
    private var qualitySelection: QualitySelection? {
        // Never for a channel: nothing answers the reload there, and the choice is the stored one of films and episodes.
        guard !isLive, model.downloads.file(for: item.id) == nil, model.convertAllowed,
              !inGroup else { return nil }
        return QualitySelection(directPlay: model.alwaysDirectPlay, limit: model.bitratesLimit) { value in
            // The group can join while the layer is open.
            guard !inGroup else { return }
            // **The core decides** (changed? reload at the position, forget the prepared plan); the screen files it.
            if surface?.coreDecides == true {
                surface?.coreChooseQuality(value)
                pollCoreSwitch()
                return
            }
            let before = (model.alwaysDirectPlay, model.bitratesLimit)
            if let value {
                model.alwaysDirectPlay = false
                model.bitratesLimit = value
            } else {
                model.alwaysDirectPlay = true
            }
            guard before != (model.alwaysDirectPlay, model.bitratesLimit) else { return }
            AppLog.writeOut("[Qualität] \(model.alwaysDirectPlay ? "Direct Play" : "\(model.bitratesLimit) Mbit/s") — neu laden bei \(Int(position)) s")
            // Same path as on episode change: new plan, same position.
            layerClose()
            // A prepared plan for the next episode carries the old choice.
            preparation.forget()
            qualitySwitched = true
            toNextEpisode(item, since: position)
        }
    }

    private func toNextEpisode(_ episode: Item, since: Double = 0, fromCard: Bool = false) {
        guard !switches else { return }
        switches = true
        // **From the card: it zooms to the full picture** and covers the switch. Not in a
        // group, not under AirPlay, not for the same episode (quality choice).
        let zooms = fromCard && !inGroup && airplayPlan == nil && episode.id != item.id
        if zooms {
            cardsEpisode = episode
            cardsClock = fillClock
            cardsSwitch = CardsSwitch(episodeID: episode.id)
            AppLog.writeOut("[Karte] Start → \(episode.id)")
            withAnimation(Self.spring(EpisodeCard.zoomOmega)) { cardsZoom = 1 }
            if let beginning = cardsSwitch?.beginning { cardGuardTask = Task { await cardGuard(beginning) } }
        }
        let swapOff = zooms ? Date().addingTimeInterval(EpisodeCard.swap) : nil
        let closing = surface?.coreClosing(at: position)
        if closing?.counts != false { model.doneWatch(position: position, duration: duration) }
        let alt = (item: item, plan: plan, spot: closing?.seconds ?? position)
        // Already fetched in the last minutes (``EpisodePreparation``)? Then the switch does not wait for the server again.
        let prepared = preparation.take(episode.id)
        // Log start and first frame; the switch time can be read from that, with and without preparation.
        switchStart = Date()
        AppLog.writeOut("[Wechsel] Beginn → \(episode.id) · Plan vorbereitet: \(prepared != nil ? "ja" : "nein")")
        switchTask?.cancel()
        switchTask = Task {
            let result = await episodesSwitch.execute(.init(
                // Its own task: the stop report must still go out when the player closes and cancels this one.
                stopNow: { await Task { await model.reportStopped(item: alt.item, plan: alt.plan,
                                                                  seconds: alt.spot) }.value },
                planOut: {
                    let newPlan: PlaybackPlan?
                    if let prepared { newPlan = prepared }
                    else { newPlan = await model.plan(for: episode, keeping: alt.plan.source) }
                    // Swap only when the card covers the picture, otherwise black would show around it.
                    if let swapOff, newPlan != nil {
                        let rest = swapOff.timeIntervalSinceNow
                        if rest > 0 { try? await Task.sleep(for: .seconds(rest)) }
                    }
                    return newPlan
                },
                // Always applied: the core sends the start right after, so skipping this would leave the old episode's stop state.
                apply: { newPlan in episodeApply(episode, newPlan, since: since) },
                start: { newPlan in await model.reportStart(item: episode, plan: newPlan,
                                                           seconds: since) },
                failed: {
                    hint = String(localized: "Nächste Folge konnte nicht geladen werden.")
                    // The core asked for this switch and stopped the old title: it puts it back at its position.
                    surface?.coreSwitchFailed()
                    // The old episode keeps running, but the server already knows it as finished. The loop reports it anew.
                    startReported = false
                }))
            guard !Task.isCancelled else { return }
            AppLog.writeOut("[Wechsel] \(result) → \(episode.id)")

            // **The switch is done here, so the latch drops here.**
            //
            // While it was set, `offering` returned `.nobody`, above it lay
            // `if wechselt { Loader() }`, and the loop stayed silent. It must not sit above the
            // lookup below: if that comes late, the picture would stand with a running clock
            // and no buttons.
            switches = false
            guard result == .switched else {
                if cardsSwitch != nil { cardBack() }
                return
            }
            // From the card the controls stay closed; the picture takes over.
            if cardsSwitch == nil {
                controlsVisible = true
                hideMove()
            }
            await lookUp(for: episode)
        }
    }

    /// The new episode's first frame is up: the preview fades out, and the episode is already running underneath, at the earliest from the swap.
    private func cardHandOver() async {
        guard let k = cardsSwitch, let imageSince = k.imageSince else { return }
        let wait = EpisodeCard.fadeOff(imageSince: imageSince) - k.since
        if wait > 0 { try? await Task.sleep(for: .seconds(wait)) }
        withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: Theme.motionReduced)) { cardImage = 0 }
        try? await Task.sleep(for: .seconds(EpisodeCard.imageFade))
        guard cardsSwitch?.beginning == k.beginning else { return }
        AppLog.writeOut("[Karte] Ende nach \(Int(k.since * 1000)) ms")
        cardCleanUp()
    }

    /// The switch failed: the card returns to the corner and leaves.
    private func cardBack() {
        AppLog.writeOut("[Karte] Wechsel gescheitert, zurück")
        withAnimation(Self.spring(EpisodeCard.distanceOmega)) { cardsZoom = 0 }
        cardCleanUp()
    }

    /// **Without a first frame the card yields to the loading screen.** While it is
    /// zoomed there are neither controls nor loading screen, so no way out; if the
    /// picture does not come (``Folgenkarte/weicht``), the ordinary loading screen with
    /// close takes over. The switch keeps running underneath.
    private func cardGuard(_ beginning: Date) async {
        try? await Task.sleep(for: .seconds(EpisodeCard.atMostCovers))
        guard let k = cardsSwitch, k.beginning == beginning,
              EpisodeCard.yields(since: k.since, imageSince: k.imageSince) else { return }
        AppLog.writeOut("[Karte] kein Bild nach \(Int(k.since * 1000)) ms, Ladeschirm übernimmt")
        cardCleanUp()
    }

    private func cardCleanUp() {
        var still = Transaction()
        still.disablesAnimations = true
        withTransaction(still) {
            cardsSwitch = nil
            cardsEpisode = nil
            cardsClock = nil
            cardsZoom = 0
            cardImage = 1
        }
    }

    /// The press on the card.
    private func cardRun(_ episode: Item) {
        Theme.jerk(.lightweight)
        layer.pressed()
        if surface?.coreDecides == true { cardTapped = true; surface?.corePressOffer(); pollCoreSwitch() }
        else { toNextEpisode(episode, fromCard: true) }
    }

    /// The card at the bottom right: in the tree as long as a next episode exists, so entering and leaving are springs from the current state.
    @ViewBuilder
    private var cardsLayer: some View {
        if let episode = cardsEpisode ?? nextEpisode, !inGroup {
            EpisodeNextLayer(
                episode: episode,
                imageAddress: model.imageURL(for: episode, maxHeight: 1080)
                    ?? model.landscapeImageURL(for: episode, width: 1920),
                pad: mass.pad, page: mass.page,
                present: cardPresent, zoom: cardsZoom,
                detailsPresent: cardPresent && cardsSwitch == nil,
                image: cardImage,
                fillContent: cardsClock ?? fillClock,
                rest: layer.countdownRest,
                onTap: { cardRun(episode) },
                cancel: {
                    // Watch the outro: countdown gone, no more advancing at the end of the file (`OfferingLayer.nextCancelled`).
                    Theme.jerk(.lightweight)
                    if layer.close() { surface?.coreDismissOffer() }
                    fillSet()
                })
            // With a menu open the card (if it is up) steps back to 0.3 like the intro button; its countdown waits.
            .modifier(PlayerMenuStepBack(menu: menu))
            .allowsHitTesting(cardPresent && cardsSwitch == nil)
            .animation(cardPresent ? Self.spring(EpisodeCard.appearOmega)
                                .delay(cardsSwitch == nil ? EpisodeCard.appearLag : 0)
                               : Self.spring(EpisodeCard.distanceOmega),
                       value: cardPresent)
        }
    }

    /// Take over the new episode: everything that belonged to the old one goes back.
    ///
    /// **The one place where old becomes new.** Every switch (card, countdown, end of
    /// episode, episode list, lock screen) arrives here via `toNextEpisode` and
    /// `EpisodeSwitch`, with a finished plan. A transition between episodes hooks in
    /// here: before it the old picture still shows, with `play` the new one begins.
    /// The track choice for opening: same inputs as `wendeLanguagesAn`, only already
    /// before `play`, so VLC starts with the right track.
    /// What another device ordered for this title, with the subtitle the search added on top (it names the one track to show).
    private func orderedTracks(for title: Item) -> TrackIndices? {
        var tracks = ordered?.itemID == title.id ? ordered?.tracks : nil
        if let chosen = searchedSubtitle, chosen.itemID == title.id {
            tracks = TrackIndices(audio: tracks?.audio, subtitle: chosen.index)
        }
        return tracks
    }

    private func trackRequest(_ title: Item, _ plan: PlaybackPlan) -> VLCPlayerView.TrackRequest {
        VLCPlayerView.TrackRequest(audio: model.audioLanguage, subtitle: model.subtitleLanguage,
                                 automatic: model.subtitleAutomatic, source: plan.source,
                                 title: StartTracks.key(for: title, account: model.session?.storageAccount),
                                 ordered: orderedTracks(for: title),
                                 engine: model.engineRequest(for: title.id, plan: plan),
                                 coreStart: .init(item: title, plan: plan, model: model))
    }

    private func episodeApply(_ episode: Item, _ newPlan: PlaybackPlan, since: Double = 0) {
        if let cardsSwitch {
            AppLog.writeOut("[Karte] Tausch nach \(Int(cardsSwitch.since * 1000)) ms")
        }
        // Delay: the same series keeps it, otherwise zero.
        surface?.delayForNewTitle(oldTitle: item.id, oldSeries: item.seriesId,
                                            newTitle: episode.id, addedSeries: episode.seriesId)
        item = episode
        plan = newPlan
        // A limit was chosen but the original plays: either the file already fits or the server does not transcode. Say so instead of staying silent.
        if qualitySwitched {
            qualitySwitched = false
            if !model.alwaysDirectPlay, newPlan.method == .directPlay {
                hint = String(localized: "Läuft in Originalqualität. Der Server wandelt nichts um.")
            }
        }
        // The shared rule resets position, tracks, start report and the first frame.
        // Without the loading screen the loop would still pick up the **old** episode's
        // time on the next tick: the bar would jump to the end and advancing would fire
        // again. `startReported: true` because the switch reports the start.
        var state = PlaybackTick.Snapshot(position: position, duration: duration, running: running,
                                         firstImagePresent: firstImagePresent,
                                         tracksSet: tracksSet,
                                         startReported: startReported)
        PlaybackTick.newTitle(&state, startReported: true)
        position = state.position
        leap = state.leap
        firstImagePresent = state.firstImagePresent
        tracksSet = state.tracksSet
        startReported = state.startReported
        // **Starting mid-episode is a seek.** The display shows the start position
        // immediately and holds it until VLC is there; otherwise it would take the old
        // episode's time or the switch lock would hold it at zero. The loop sets the same
        // after its restart.
        if since > 0 {
            position = since
            leap = PlaybackTick.Jump(target: since)
            startPostSwitch = since
        }
        startFailed = false
        startAttempt += 1
        titleSwitch += 1
        // A new episode starts its own clock. If the old one stayed, the emergency brake
        // and freshness window would expire immediately; on tvOS exactly that skipped an
        // episode.
        sinceStart = Date()
        // **Nothing points at the old episode anymore**: "next episode" would
        // otherwise hold the now-running episode until the lookup, and the intro button
        // jumped to the previous episode's positions.
        nextEpisode = nil
        groupHasNext = false
        sections = []
        surface?.coreForgetLookup()
        chapter = []
        layer.newEpisode()
        hubAdopt()
        surface?.buffer = model.bufferLevel
        surface?.trackRequest = trackRequest(episode, newPlan)
        surface?.play(url: newPlan.url, offSeconds: since, container: newPlan.container,
                      subtitle: model.subtitleFiles(newPlan),
                      softwareDecoder: newPlan.softwareDecoder)
    }

    /// Next episode and segments for the running title, on open and after every
    /// switch. A result that arrives too late for its title is discarded by
    /// `EpisodeSwitch.lookUp`.
    private func lookUp(for title: Item) async {
        // **No next episode in a group.** Everyone would otherwise advance on their own and the group would drift apart.
        await episodesSwitch.lookUp(fetch: { await model.episodePost(title) },
                                         adopt: { (n: Item?) in groupHasNext = n != nil; nextEpisode = sharedAn ? nil : n; if !sharedAn { surface?.coreAdopt(next: n, sections: nil) } })
        await episodesSwitch.lookUp(fetch: { await model.sections(for: title.id) },
                                         adopt: { (g: [JellyfinKit.Segment]) in sections = g; surface?.coreAdopt(next: nil, sections: g) })
        // **Stays last.** The hub carries the "next episode" command, and that needs `nextEpisode`.
        hubAdopt()
    }

    // MARK: - To the TV and back

    /// The target has changed, so the player changes with it.
    ///
    /// **Two players, one position.** VLC hands over to `AVPlayer` and back; what is
    /// passed on is `position`, the view's state. Not VLC's time: after stopping it is
    /// no longer reliable, and resuming has failed on exactly that before.
    ///
    /// **If it does not work, say so.** Audio then still plays on the TV, just without
    /// picture, because the receiver rejects the stream. Without a message that looks
    /// like a bug in Swiftly, and it is not one.
    private func airplayToggle(_ an: Bool) {
        if an {
            guard airplayPlan == nil else { return }
            guard let client = model.client, let source = plan.source else { return }
            // The core decides first: live title, picture on this screen (not in the small window), file fits.
            // `nil` is the old way (Plex, groups, `-alterWiedergabeweg`): the client's own check answers.
            if let decision = surface?.coreAirplayStart(source: source) {
                switch decision {
                case .ignore:
                    return
                case .refused(let verdict):
                    hint = AirPlaySuitability(
                        audioTrack: nil,
                        obstacles: verdict.obstacles.map {
                            .init(art: $0.kind == .video ? .video : $0.kind == .audio ? .audio : .umpacken, codec: $0.codec)
                        }).message
                    AppLog.writeOut("[AirPlay] abgelehnt — " + verdict.obstacles.map(\.codec).joined(separator: ", "))
                    return
                case .go:
                    break
                }
            }
            airplayTask?.cancel()
            airplayTask = Task {
                do {
                    let result = try await client.airplayPlan(for: item.id, source: source)
                    guard !Task.isCancelled else { return }
                    switch result {
                    case .goesNot(let suitability):
                        surface?.coreSurfaceEvent(.airPlayRefused)
                        hint = suitability.message
                        AppLog.writeOut("[AirPlay] abgelehnt — "
                            + suitability.obstacles.map(\.codec).joined(separator: ", "))
                    case .goes(let new):
                        // **Log the reasons.** Without them only "transcode" appeared there, which does
                        // not say what the server objects to; exactly the information missing at the first
                        // black picture.
                        let grounds = new.reasons.isEmpty
                            ? "keine" : new.reasons.map(\.codec).joined(separator: ",")
                        AppLog.writeOut("[AirPlay] uebernimmt ab \(Int(position)) s"
                            + " — \(new.method.wireName), Gruende: \(grounds)"
                            + " — \(new.url.absoluteString.prefix(160))")
                        airplayOff = position
                        surface?.coreSurfaceEvent(.airPlayTaken)
                        surface?.pause()
                        // The lock screen hangs on VLC's handles, which now point nowhere. `AVPlayer` brings its own display.
                        hub.handIn()
                        airplayPlan = new
                    }
                } catch {
                    guard !Task.isCancelled else { return }
                    surface?.coreSurfaceEvent(.airPlayRefused)
                    hint = error.localizedDescription
                }
            }
        } else {
            airplayTask?.cancel()
            airplayTask = nil
            surface?.coreSurfaceEvent(.airPlayBack)
            guard airplayPlan != nil else { return }
            let spot = position
            AppLog.writeOut("[AirPlay] zurueck aufs Geraet bei \(Int(spot)) s")
            airplayPlan = nil
            surface?.seek(toSeconds: spot)
            // The core decides: the film plays on the phone only while the app is in front; a locked phone stays paused.
            if case .play = lifecycleRouteLost(appActive: UIApplication.shared.applicationState == .active) { surface?.resume() }
            hubAdopt()
        }
    }



    private func controlsToggle() {
        // "Schaust du noch?" stands with the controls: a tap into the picture hides neither, or a bare still picture is left.
        guard question == nil || !controlsVisible else { return }
        controlsVisible.toggle()
        if controlsVisible { hideMove() } else { hideClock.mark += 1 }
    }

    /// Restarts the hide timeout.
    ///
    /// Only count up a mark; the timeout itself hangs on `.task(id:)`. The earlier
    /// version held the task itself and got stuck several times, leaving the controls
    /// permanently on screen.
    private func hideMove() { hideClock.mark += 1 }

    /// A stream that broke off stands on its last picture: the controls offer play and the way out, as in the core. At a
    /// real end nothing comes up: the core closes the player (`pollCoreSwitch`).
    private func phaseAdopt(_ core: PlayerTransport) {
        phase = core.phase
        if phase == .ended, nextEpisode == nil, core.position < core.duration - 1 { controlsVisible = true }
    }

    private func observe() async {
        VLCPlayerView.log.info("Player geöffnet, Startposition \(Int(startAt)) s")
        hubAdopt()
        hideMove()

        // The rules live in `PlaybackTick`, shared with the other platforms. What
        // remains here is what only the iPhone does: hide the controls, update the lock
        // screen, catch the stuck slider.
        var state = PlaybackTick.Snapshot()
        var lastSwitch = titleSwitch
        var beats = 0
        var onlyTime = false
        // The core's own hint ("plays in the original quality" after a quality choice), shown once.
        var coreHint: String?

        while !Task.isCancelled {
            try? await Task.sleep(for: PlaybackTick.displayTick)
            guard let surface else { continue }
            // A closed player reports nothing more (no Start after the Stop).
            guard !surface.finallyStopped else { break }
            if sharedAn { bridgeCatchUp() }

            // **In between, only the time**: on the half-second tick it started late after
            // playing and counted unevenly. Same locks as in the full tick.
            onlyTime.toggle()
            // **The core runs the tick rules** (restoring, since-start, finger on the slider, jump target) for
            // a title it plays; the old computation below stays for a group, Plex and `-alterWiedergabeweg`.
            // `episodeApply` starts the new title's core in the same step it moves `titleSwitch`, so what is read here is never the old title's.
            let core = inGroup ? nil : surface.coreTransport?.value
            if onlyTime {
                guard !switches else { continue }
                // At the end the core's close is taken at once, not on the next full tick.
                if core?.phase == .ended { pollCoreSwitch() }
                // **Only when someone sees the time** (battery). `position` lives in `clock`, which
                // publishes only visible changes; each published change still redraws the time rows in the
                // controls. With the controls hidden nothing shows the half second, so it stays at
                // the full tick: half as many rebuilds, for the whole film. An open seek keeps
                // running on the half tick.
                guard timeVisible || leap != nil else { continue }
                if let core {
                    if phase != core.phase { phaseAdopt(core) }
                    if !atPush, firstImagePresent || core.leap != nil {
                        position = core.position
                    }
                    if leap?.target != core.leap { leap = core.leap.map { PlaybackTick.Jump(target: $0) } }
                    continue
                }
                state.position = position
                state.leap = leap
                state.firstImagePresent = firstImagePresent
                PlaybackTick.timeAdopt(&state,
                                               reported: surface.positionSeconds,
                                               atPush: atPush, sinceStart: sinceStart)
                position = state.position
                leap = state.leap
                continue
            }

            // No time limit on a scrub: a finger that rests keeps the bar for as long as it rests (a safety that let go after three
            // seconds, counted from the grab, made the bar vanish under a resting finger). The slider reports a touch the system
            // cancels itself (`touched` in `SwiftlyTimeSlider`), and that ends the scrub like a release.

            // Take over the view's state: it changes `position` while the finger is on the slider.
            state.position = position
            state.leap = leap
            state.duration = duration
            state.running = running
            state.firstImagePresent = firstImagePresent
            state.tracksSet = tracksSet
            state.startReported = startReported

            // A title change is announced: reset the state, via the shared rule.
            // `sinceMessage` lives only here and would otherwise have survived the switch; the
            // new episode's first report would have come immediately instead of after ten
            // seconds.
            if titleSwitch != lastSwitch {
                lastSwitch = titleSwitch
                // `true` because the switch reported the start itself.
                PlaybackTick.newTitle(&state, startReported: true)
                // From the episode list into the middle of an episode: see `episodeApply`.
                if let since = startPostSwitch {
                    startPostSwitch = nil
                    state.afterChange = false
                    state.position = since
                    state.leap = PlaybackTick.Jump(target: since)
                }
            }

            // **Arrived means arrived.** Whether VLC is at the target of a seek is decided by
            // `PlaybackTick` from `state.sprung`. A latch used to hold the display for two
            // seconds even when VLC had long been there.
            var job = PlaybackTick.WorkItem()
            if let core, core.hint != coreHint {
                coreHint = core.hint
                if let h = core.hint {
                    hint = h
                    if PlaybackTick.asksToGoOn(running: core.running, position: core.position, duration: core.duration) {
                        question = h
                        controlsVisible = true
                    }
                }
            }
            if let asked = question,
               core.map({ !PlaybackTick.asksToGoOn(running: $0.running, position: $0.position, duration: $0.duration) }) ?? true {
                question = nil
                if hint == asked { hint = nil }
            }
            surface.coreAsks(question != nil)
            if let core {
                if phase != core.phase { phaseAdopt(core) }
                // Read, do not compute: the core adopted the time, decided the jump and the report spacing.
                state.duration = core.duration
                if core.pictureShown, !state.firstImagePresent {
                    state.firstImagePresent = true
                    job.loadingScreenGone = true
                }
                if !atPush, state.firstImagePresent || core.leap != nil { state.position = core.position }
                if state.leap?.target != core.leap { state.leap = core.leap.map { PlaybackTick.Jump(target: $0) } }
                if state.firstImagePresent { state.running = core.running }
                if !state.tracksSet, state.firstImagePresent, !surface.audioTracks.isEmpty {
                    state.tracksSet = true
                    job.tracksApply = true
                }
            } else {
            job = PlaybackTick.compute(
                &state,
                measurement: .init(duration: surface.durationSeconds,
                               position: surface.positionSeconds,
                               goodPoint: surface.goodPoint,
                               showsImage: surface.showsImage,
                               seeksToStart: surface.seeksToStart,
                               running: surface.isPlaying,
                               // **Read the track list only while it is needed.** `PlaybackTick` asks
                               // `hasAudioTracks` alone until the tracks are set; afterwards the value is unused.
                               // It was read anyway, twice per second for the whole film. `player.audioTracks`
                               // rebuilds the list each time, under the running player's lock. Exactly the
                               // permanent grab the comment at `FrameTick.stillPostMeasure` a few lines up warns
                               // about; the `||` short-circuits it once it carries nothing.
                               hasAudioTracks: tracksSet || !surface.audioTracks.isEmpty),
                restoring: false,
                atPush: atPush,
                sinceStart: sinceStart)
            }

            position = state.position
            leap = state.leap
            duration = state.duration
            // Not while a tap's wish is open (see `runWish`): the engine has not reported yet, the tick would show its old state.
            if let runWish, runWish.open { running = runWish.on } else { running = state.running }
            tracksSet = state.tracksSet
            startReported = state.startReported

            if job.loadingScreenGone {
                StartMeasurement.shared.mark("Ladeschirm weicht")
                if let beginning = switchStart {
                    switchStart = nil
                    AppLog.writeOut("[Wechsel] erstes Bild nach \(Int(Date().timeIntervalSince(beginning) * 1000)) ms")
                }
                if let k = cardsSwitch, k.imageSince == nil {
                    cardsSwitch?.imageSince = k.since
                    AppLog.writeOut("[Karte] erstes Bild nach \(Int(k.since * 1000)) ms")
                    cardHandOverTask = Task { await cardHandOver() }
                }
                withAnimation(Motion.land) { firstImagePresent = true } completion: {
                    StartMeasurement.shared.mark("Ladeschirm ausgeblendet")
                }
                // From a handover: the card now zooms onto the picture.
                HandoffStage.shared.imagePresent(item.id)
                hideMove()
            }
            if job.tracksApply {
                surface.wendeLanguagesAn(audio: model.audioLanguage,
                                        subtitle: model.subtitleLanguage,
                                        automatic: model.subtitleAutomatic,
                                        source: plan.source,
                                        title: StartTracks.key(for: item, account: model.session?.storageAccount),
                                        originalLanguage: item.originalLanguage)
            }
            if job.tracksApply { surface.channelsPostMeasure() }
            // Stay silent during the switch. Otherwise progress goes out for the **old**
            // title after its end was already reported, breaking the order the reporting order promises.
            if job.startReport, !switches {
                // The actual position, not the target: since the start is only reported once a
                // picture is up, the settling lies in between. For large files that is up to 25
                // seconds.
                model.reportStart(item: item, plan: plan, seconds: state.position)
            }
            if job.progressReport, !switches {
                notifyProgress()
                #if DEBUG
                print("[App] Position \(Int(position)) s · Dauer \(Int(duration)) s · läuft \(running) · schiebt \(atPush)")
                #endif
            }

            // **The overlay** (card countdown). It pauses while paused.
            let cardBefore = cardPresent
            if offeringCatchUp(elapsed: PlaybackTick.tickLength / .seconds(1)),
               surface.coreDecides != true, let episode = nextEpisode {
                AppLog.writeOut("[Karte] Countdown abgelaufen")
                toNextEpisode(episode, fromCard: cardBefore)
            }
            #if DEBUG
            if JumpRun.an || OfflineRun.an { jumpTickWrite(vlc: surface.positionSeconds) }
            #endif

            surface.coreNetworkChanged(preparation.networkFavorable)
            surface.coreKeepOpen(layerOpen || pictureCovered || seasonMenu.isOpen || atPush || (inGroup && groupHasNext))
            pollCoreSwitch()

            // **Prepare the next episode** while this one is still playing; not in a group,
            // which advances by itself. Once per episode; when and over which network is up to
            // `Prebuffer`.
            if let episode = nextEpisode, !inGroup, !switches, surface.coreDecides != true,
               Prebuffer.now(position: position, duration: duration,
                               creditsFrom: sections.first { $0.art == .credits }?.from,
                               networkFavorable: preparation.networkFavorable),
               prebufferAllowed {
                preparation.prepare(episode) { await model.plan(for: episode, keeping: plan.source, still: true) }
            }

            // Advance by itself at the end, only with a card (outro segment from the
            // server), and not if it was cancelled. With "next episode automatically" off there
            // is no card (see `offeringCatchUp`), so nothing advances.
            // **If the card counts, advancing belongs to it** (seeked to the end, and
            // `position >= dauer - 1` switched immediately).
            if layer.nextAtEnd, surface.coreDecides != true, let episode = nextEpisode, !switches,
               EpisodeEnd.advance(position: position, duration: duration,
                                         sinceOpen: Date().timeIntervalSince(sinceStart),
                                         cardCounts: layer.cardCounts) {
                AppLog.writeOut("[Wechsel] Dateiende ohne Karte")
                toNextEpisode(episode)
            }

            beats += 1
            // The lock screen needs the position only once per second.
            if beats % 2 == 0 {
                hub.stateCatchUp(position: position, running: running, tempo: tempo)
            }
        }
    }

    #if DEBUG
    /// One line per tick for the `Sprunglauf`.
    private func jumpTickWrite(vlc: Double) {
        AppLog.writeOut("[Sprungtakt] Anzeige \(String(format: "%.1f", position))"
            + " · VLC \(String(format: "%.1f", vlc)) · Angebot \(offering) · Ebene \(layer.display)")
    }
    #endif

    /// Tells the system what is playing and takes its commands.
    private func hubAdopt() {
        hub.adopt(.init(
            // **Command, do not ask.** These closures are registered once and hold the view
            // as it was at that moment, since SwiftUI views are values. `running` in them did
            // not say what is playing now but what played on open, which is always `true`. So
            // "pause" always paused, and "play" never did anything.
            //
            // It stayed invisible because **writing** works: `@State` stores its values
            // outside the struct. Only reading yields the old state. The tvOS side found it
            // where the hub is the only path; on the phone it applies only from the lock
            // screen, Control Center and the headphone button, and nobody had tried those
            // after pausing.
            play:   inGroup ? { gemeinsam.bitToggle(runningCurrently: false) }
                                  : { if surface?.coreGoOn() == true { pollCoreSwitch() } else { resume(); runState(true) } },
            halt:    inGroup ? { gemeinsam.bitToggle(runningCurrently: true) }
                                  : { surface?.pause();  runState(false) },
            toggle:  { togglePlaying() },
            jumpOn: inGroup ? { target in gemeinsam.bitJump(on: target); jumped(on: target) }
                                  : { target in surface?.seek(toSeconds: target); jumped(on: target) },
            forward:         { scrub(Int32(model.forwardSeconds)) },
            back:     { scrub(Int32(-model.backSeconds)) },
            next:    inGroup ? nil : nextEpisode.map { episode in { toNextEpisode(episode) } },
            // The core plays this title: play, pause and toggle are one intent to it.
            coreToggle: surface?.coreDecides == true ? { surface?.coreRemoteToggle() } : nil))
        hubReport()
    }

    private func hubReport() {
        hub.report(item: item, position: position, duration: duration, tempo: tempo,
                        running: running,
                        jumpDistance: (model.backSeconds, model.forwardSeconds),
                        imageUrl: model.lockImageURL(for: item))
    }


    /// Only enqueues; the queue in the model sends.
    private func notifyProgress() {
        model.reportProgress(item: item, plan: plan, seconds: surface?.coreClosing(at: position).seconds ?? position,
                             paused: !running)
    }

}

/// Feedback on double tap: the same rotation as on the buttons, so button and double tap do not look like two different things.
/// The room of the two times in the film bar and the live bar.
enum PlayerTimeReserve {
    static let start = "88:88:88"
    static let end = "\u{2212}88:88:88"
}

private struct JumpMark: View {
    let bearing: Int
    let seconds: Int
    @State private var rotated = false

    var body: some View {
        VStack(spacing: SwiftlyTokens.Spacing.xs) {
            Image(icon: bearing < 0 ? "gobackward" : "goforward", size: Theme.overlaySymbolLarge)
                .font(.app(size: Theme.overlaySymbolLarge, weight: Theme.overlayWeight))
                // See the button above: with reduced motion the value stays and the effect does not play.
                .symbolEffect(.bounce, options: .speed(1.7),
                              value: Theme.motionReduced ? false : rotated)
            // Before: `.footnote.weight(.medium)`, the same step (13 Medium) but as a system
            // size that scales with the system font; the player stays fixed.
            // With a sign because it counts up: +10 s, +20 s, +30 s.
            Group {
                if bearing < 0 { Text("−\(seconds) s") } else { Text("+\(seconds) s") }
            }
            .font(Theme.tile)
            .monospacedDigit()
        }
        .foregroundStyle(Theme.font)
        .frame(width: SwiftlyPending.playerSeekDisc, height: SwiftlyPending.playerSeekDisc)
        .background(SwiftlyPending.scrimPicture.color, in: Circle())
        .onAppear { rotated = true }
    }
}

/// Live mode: the surface the live session's engine draws into; the screen only hosts it.
/// Carries the engine's subtitle layer in the SwiftUI stack, above the controls' dim and below the controls.
private struct SubtitleAboveScrim: UIViewRepresentable {
    let surface: VLCPlayerView?
    func makeUIView(context: Context) -> Carrier { Carrier() }
    func updateUIView(_ view: Carrier, context: Context) { view.surface = surface; view.source = { [weak surface] in surface?.subtitleLayer }; view.take() }

    final class Carrier: UIView {
        var source: () -> CALayer? = { nil }
        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
            backgroundColor = .clear
        }
        required init?(coder: NSCoder) { fatalError() }
        var surface: VLCPlayerView?
        func take() {
            surface?.subtitleCarrier = self.layer
            guard let layer = source(), layer.superlayer !== self.layer else { return }
            CATransaction.begin(); CATransaction.setDisableActions(true)
            self.layer.addSublayer(layer)
            layer.frame = bounds
            CATransaction.commit()
        }
        override func layoutSubviews() {
            super.layoutSubviews()
            take()
            guard let layer = source(), layer.superlayer === self.layer else { return }
            CATransaction.begin(); CATransaction.setDisableActions(true)
            layer.frame = bounds
            CATransaction.commit()
        }
    }
}

private struct LiveSurfaceHost: UIViewRepresentable {
    let view: VLCPlayerView
    func makeUIView(context: Context) -> VLCPlayerView { view }
    func updateUIView(_ view: VLCPlayerView, context: Context) {}
}

struct VideoSurfaceHost: UIViewRepresentable {
    let url: URL
    let startAt: Double
    let container: String?
    /// Passed in instead of fetched here: this view does not know the model, and should not.
    let buffer: BufferLevel
    /// External subtitles, likewise before `play`.
    var subtitle: [SubtitleFile] = []
    /// Open with the software decoder right away, ``PlaybackPlan/softwareDekoder``.
    var softwareDecoder = false
    /// The desired tracks, also before `play`.
    var tracks: VLCPlayerView.TrackRequest?
    let onCreate: (VLCPlayerView) -> Void

    func makeUIView(context: Context) -> VLCPlayerView {
        let view = VLCPlayerView()
        // Set before the start, not after: the options hang on the media, which is created in `play`.
        view.buffer = buffer
        view.trackRequest = tracks
        view.play(url: url, offSeconds: startAt, container: container, subtitle: subtitle,
                  softwareDecoder: softwareDecoder)
        DispatchQueue.main.async { onCreate(view) }
        return view
    }

    func updateUIView(_ view: VLCPlayerView, context: Context) {}

    /// Without this the watchdog timer of the torn-down view runs forever; visible in
    /// the device log as a tick with 'spielt false'. `stop()` in onDisappear is not
    /// reliable: it hits the view that `surface` points to, not necessarily every one
    /// SwiftUI created.
    static func dismantleUIView(_ view: VLCPlayerView, coordinator: ()) {
        MainActor.assumeIsolated { view.stop() }
    }
}


/// **Dimming plus gradient at top and bottom, without a single input.**
///
/// Without the scrim white symbols are unreadable over bright scenes.
///
/// As a computed property it sat in `PlayerScreen`'s `body` and was recomputed on
/// **every** tick, twice per second, with three gradients, while VLC delivers
/// frames. As its own type **without stored values** SwiftUI compares the inputs,
/// finds none changed, and skips `body`.
private struct PlayerScrim: View {
    /// How far the bands reach. At the top it covers status bar, title, meta line and the button row; at the bottom the skip pill, the time row and the safe area below.
    private static let heightTop: CGFloat = 200
    private static let heightBottom: CGFloat = 260

    var body: some View {
        // **Pure black, not `Theme.reason`.** Over HDR video #0B0B0D is tone-mapped up as
        // an SDR color and lifts dark scenes: the controls made the picture brighter
        // instead of darker. As on tvOS.
        // **The surface leads the size, the bands lie on top.**
        //
        // There used to be a `ZStack` with a `VStack` whose two fixed bands added up to a
        // **460 point minimum height**. Before, the scrim was a bare `Color`, which has no
        // size of its own and fits any frame, including the small window player. With the
        // minimum height it stuck out there, and everything on it with it. Reported as
        // "the player is broken, the elements stick out of the player".
        //
        // As an `overlay` on the surface the bands do not count toward the size, so the
        // surface stays freely stretchable, and `clipped()` keeps them in their frame if
        // that is ever smaller.
        SwiftlyPending.scrimPicture.color
            .overlay(alignment: .top) { bandTop }
            .overlay(alignment: .bottom) { bandBottom }
            .clipped()
            .ignoresSafeArea()
            .allowsHitTesting(false)
            .transition(.opacity)
    }

    /// Top: held until the button row ends, then eased out. A gradient that fades
    /// right at the top edge is weakest exactly where the title sits: 0.55 over the
    /// surface adds up to 0.752, so the title gets 9.68:1 and the meta line in
    /// `schriftLeise` 4.66:1.
    private var bandTop: some View {
        LinearGradient(stops: [.init(color: SwiftlyPending.scrimBandTop.color, location: 0),
                               .init(color: SwiftlyPending.scrimBandTop.color, location: SwiftlyPending.scrimBandHold),
                               .init(color: .clear, location: 1)],
                       startPoint: .top, endPoint: .bottom)
            .frame(height: Self.heightTop)
    }

    /// Bottom reversed and densest at the edge, where the time row sits. 0.62 over
    /// the surface adds up to 0.791: 11.27:1 instead of the 5.70:1 the flat version
    /// reached. The edge became **more readable**, not just the middle brighter.
    private var bandBottom: some View {
        LinearGradient(stops: [.init(color: .clear, location: 0),
                               .init(color: SwiftlyPending.scrimBandBottomKnee.color, location: SwiftlyPending.scrimBandKnee),
                               .init(color: SwiftlyPending.scrimBandBottom.color, location: 1)],
                       startPoint: .top, endPoint: .bottom)
            .frame(height: Self.heightBottom)
    }
}

/// **Time display, slider and remaining time: the only part the tick touches.**
///
/// `PlaybackTick.tickLength` is 500 ms, and every tick writes `position`. If this
/// lived in `PlayerScreen`'s `body`, every tick would pull the whole tree through:
/// header, center controls, tap areas, gestures. As its own type the time is
/// limited to these three rows.
private struct TimeStrip: View {
    let clock: PlaybackClock
    let atPush: Bool
    let font: CGFloat
    let pad: Bool
    /// Hit area of the slider above the row (`Playermass.sliderTop`).
    let sliderTop: CGFloat
    /// The trickplay image for the position, or `nil`.
    let preview: (Double) -> CGImage?
    /// Segment boundaries in seconds: notches on the slider.
    let marks: [Double]
    /// The chapters: pieces on the slider, their name above the handle.
    let chapter: [Chapter]
    /// The shown position moved (a visible change only): feeds the scrub preview to the player.
    let moved: (Double) -> Void
    /// `true` on touch, `false` on release.
    let schiebt: (Bool) -> Void

    /// **Remaining time, or the end time** when Settings -> Playback -> Endzeit im Player is on (``PlayerEndTime``, off
    /// by default). "-12:34" or "Ends at 22:41"; same place, same font, plain text.
    @AppStorage(PlayerEndTime.key) private var asEnd = PlayerEndTime.standard
    @State private var memo = TimeRowMemo()

    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    private var position: Double { clock.shownPosition }
    private var duration: Double { clock.shownDuration }
    private var until: Double { max(duration, 1) }

    /// The pieces for a bar width; a cut that would leave a piece under `minPiece` points is dropped.
    private func pieces(_ width: Double) -> [ChapterBar.Piece] {
        ChapterBar.pieces(limits: ChapterBar.limits(chapter, duration: until), duration: until, width: width,
                          minWidth: Double(SwiftlyPlayerTheme.minPiece))
    }

    /// "1 hour, 12 minutes" instead of "1:12:30": the formatter speaks the device's language and knows the singular.
    private static let spokenSeconds = spokenFormatter([.second])
    private static let spokenLong = spokenFormatter([.hour, .minute])

    private static func spokenFormatter(_ units: NSCalendar.Unit) -> DateComponentsFormatter {
        let f = DateComponentsFormatter()
        f.unitsStyle = .full
        f.allowedUnits = units
        f.zeroFormattingBehavior = .dropLeading
        return f
    }

    private static func spoken(_ seconds: Double) -> String {
        let whole = Int(max(0, seconds))
        return (whole < 60 ? spokenSeconds : spokenLong).string(from: TimeInterval(whole)) ?? ""
    }

    /// For VoiceOver: position, length and, if there is one, the chapter.
    /// Empty while VoiceOver is off: nobody hears it, so it is not built per frame.
    private func spokenValue(chapterName: String) -> String {
        #if DEBUG
        // Live runs with -SwiftlyLiveClock read the exact clock here ("23 / 120"): the elapsed text is hidden from
        // VoiceOver and the spoken value drops the seconds past a minute.
        if LiveRun.readsClock { return "\(Int(position)) / \(Int(until))" }
        #endif
        guard voiceOver else { return "" }
        let spot = String(localized: "\(Self.spoken(position)) von \(Self.spoken(until))")
        let name = chapterName
        guard !name.isEmpty else { return spot }
        return String(localized: "\(spot), \(name)")
    }

    /// One fixed room for every film and the live bar (hours included, digits as 8): the bar ends sit at the same place
    /// whatever the text length.
    private var widest: String { PlayerTimeReserve.start }

    private var widestEnd: String {
        memo.widestEnd(key: Locale.current.identifier + "\(Locale.current.hourCycle)") {
            let noon = Calendar.current.date(bySettingHour: 12, minute: 8, second: 0, of: Date()) ?? Date()
            let text = "Endet um \(noon.formatted(date: .omitted, time: .shortened))"
            return String(text.map { $0.isNumber ? "8" : $0 })
        }
    }

    private var remainingTime: some View {
        let rest = max(duration - position, 0)
        let end = asEnd ? Text("Endet um \(memo.endsAt(now: Date(), rest: rest) { AppClock.text($0) })") : Text(verbatim: "")
        return Group {
            if asEnd { end } else { Text(verbatim: "\u{2212}" + PlayTime.text(rest)) }
        }
        .lineLimit(1)
        .accessibilityLabel(asEnd ? end : Text("Restzeit"))
        .accessibilityValue(asEnd ? Text(verbatim: "") : Text(verbatim: Self.spoken(rest)))
    }

    var body: some View {
        let chapterName = ChapterBar.chapter(at: position, in: chapter)?.name ?? ""
        return SwiftlyPlayerTimeRow(device: pad ? .pad : .phone, elapsed: PlayTime.text(position), held: atPush,
                             share: duration > 0 ? min(max(position / duration, 0), 1) : 0,
                             previewImage: atPush ? preview(position) : nil,
                             chapterName: chapterName,
                             previewTime: PlayTime.text(position),
                             elapsedReserve: widest, remainingReserve: asEnd ? widestEnd : "\u{2212}" + widest) {
            remainingTime
        } scrubber: {
            SwiftlyPlayerScrubber(
                position: Binding(get: { clock.shownPosition }, set: { clock.position = $0 }), duration: until,
                notches: memo.notches(marks: marks, until: until),
                hitTop: sliderTop, accent: Theme.accent, label: Text("Abspielstelle"), spokenValue: spokenValue(chapterName: chapterName),
                pieces: { width in pieces(Double(width)).map { SwiftlyPlayerPiece(from: $0.from, until: $0.until) } },
                // It snaps to the section marks and the chapter cuts that have room beside them.
                snap: { raw, width in
                    let cuts = ChapterBar.snapCuts(pieces(Double(width)), duration: until, width: Double(width))
                    return NotchesSnap.notch(value: raw, until: until, marks: marks + cuts, width: Double(width))
                },
                onSnap: { Theme.jerk(.lightweight) }, onActive: schiebt)
            .accessibilityIdentifier("player.scrubber")
        }
        .onChange(of: clock.shownPosition) { _, now in moved(now) }
        .appParts()
    }
}

/// **"Skip intro" / "Next episode": the same button.**
///
/// Own type because `offering` is computed from `position` and `dauer` and so is
/// recomputed on every tick.
///
/// **That does not make it skipped.** `ButtonOffering` is `Equatable`, but the
/// closure `action` is not, and SwiftUI compares the view field by field. A
/// function field cannot be compared, so it redraws. The gain here is that the work
/// stays confined to this button instead of living in the player's `body`; anyone
/// who really wants to save it would have to replace `action` with something
/// comparable. The same holds for `TimeStrip`, which is meant to redraw every tick.
///
/// **The only one that really is skipped is `Playerschleier`**: it has no stored
/// values at all.
private struct OfferingPill: View {
    let offering: ButtonOffering
    /// Countdown to the next episode as a fill from the left, computed from the clock and updated on every frame, not on the tick.
    var fillContent: FillClock? = nil
    /// Seconds until the automatic skip, for VoiceOver; `nil` while the pill only waits for a tap.
    var rest: Int? = nil
    let action: () -> Void
    /// The X: closes the offer, skips nothing. Only the skip offers have it (the next-episode button is the card's fallback
    /// and has its own way out).
    let dismiss: () -> Void

    var body: some View {
        if offering.visible {
            SwiftlyPlayerSkipPill(label: offering.label,
                                  fill: fillContent.map { clock in { clock.share(now: $0) } },
                                  startsIn: rest.map { Text("Startet in \($0) Sekunden") },
                                  dismissLabel: Text("Nicht überspringen"),
                                  icon: playerIcon, action: action,
                                  dismiss: offering == .nextEpisode ? nil : dismiss)
                .appParts()
        }
    }
}

// MARK: - Hold gesture

private extension View {
    /// A hold of about half a second without moving (a scrub or a swipe fails it at 12 points), then `holding`
    /// is true until the finger leaves or the system cancels. Simultaneous: taps and double taps underneath
    /// stay as they are.
    func holdFast(_ holding: GestureState<Bool>) -> some View {
        simultaneousGesture(
            LongPressGesture(minimumDuration: 0.45, maximumDistance: 12)
                .sequenced(before: DragGesture(minimumDistance: 0))
                .updating(holding) { value, state, _ in
                    if case .second(true, _) = value { state = true }
                }
        )
    }
}

/// Starts and ends the hold from outside the screen's big body (which the compiler cannot type-check with more modifiers).
/// The hold ends with whatever takes the picture away from the finger: the lifecycle, a layer or menu, the lock, a
/// pause, another title, leaving the screen.
private struct HoldWatch: ViewModifier {
    let holding: Bool
    let blocked: Bool
    /// Read here, not in the player's body (see `PlayerMenuWatch`).
    let menus: [PlayerMenuSession]
    let itemID: String
    let start: () -> Void
    let end: () -> Void

    func body(content: Content) -> some View {
        content
            .onChange(of: holding) { _, now in if now { start() } else { end() } }
            .onChange(of: blocked || menus.contains { $0.isOpen }) { _, now in if now { end() } }
            .onChange(of: itemID) { _, _ in end() }
            .onDisappear(perform: end)
    }
}

/// Tells the screen when the subtitles must move: the controls come or go (on the controls' spring), or the footer's measure
/// changed (rotation, window; at once). A view of its own so the screen's long body does not grow.
private struct SubtitleLiftWatch: View {
    let present: Bool
    let layer: Bool
    let footerTop: CGFloat?
    let lift: (Spring?) -> Void

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .onChange(of: present, initial: true) { _, now in lift(PlayerScreen.controlsSpring(present: now, layer: layer)) }
            .onChange(of: footerTop) { _, _ in lift(nil) }
    }
}


/// Where every error page of the player stands (start, live, broken off): in the middle of the screen, and below the top
/// bar when it is too tall for that (phone landscape with three buttons).
private struct PlayerErrorPlace: ViewModifier {
    let head: CGFloat

    func body(content: Content) -> some View {
        let page = content
            .padding(.horizontal, SwiftlyTokens.Spacing.xl)
            .environment(\.swiftlyPageOwnsErrorGlow, true)
        ViewThatFits(in: .vertical) {
            page.padding(.vertical, head)
            page.padding(.top, head)
        }
    }
}

/// The player's failed state rests on the same red top glow as a failed page (`.error` backdrop), full width behind
/// the black scrim; the status page inside then lays none of its own.
private struct PlayerErrorGround: ViewModifier {
    let failed: Bool
    /// Spoken once when the failed state is entered.
    let title: String
    func body(content: Content) -> some View {
        content.overlay(alignment: .top) {
            if failed { SwiftlyPageBackdrop(.error).ignoresSafeArea().allowsHitTesting(false) }
        }
        .onChange(of: failed) { _, now in
            if now { AccessibilityNotification.Announcement(title).post() }
        }
    }
}

/// The first open of the big player held one frame for 400-580 ms, the first open of Profile one of 460-520 ms,
/// the first open of a series page one of 490-530 ms:
/// SwiftUI builds the screen's view types for the first time, and the Swift runtime looks up their protocol
/// conformances by scanning every conformance record of the app. Later opens reuse the cached answers. Rendering
/// each screen once in its display-only form while Start sits idle pays that cost before the tap; one screen per
/// main-thread turn, so a touch between them is not held back by both.
@MainActor
enum FirstOpenPrewarm {
    private static var done = false

    static func once(model: AppModel) async {
        guard !done else { return }
        // The first VideoToolbox decoder lookup loads the whole decoder registry (dlopen of every decoder, ~60 ms). The
        // engine's capability probe made it on the main thread inside the first open; any lookup here pays it off-main.
        Task.detached(priority: .utility) { _ = VTIsHardwareDecodeSupported(kCMVideoCodecType_HEVC) }
        // The first AVAudioSession use connects to the audio daemon (a synchronous round trip); the engine's init made it
        // on the main thread inside the first open (category and activate). Reading the route here opens that connection
        // off-main; nothing is activated, so other apps' sound is not interrupted.
        Task.detached(priority: .utility) { _ = AVAudioSession.sharedInstance().currentRoute }
        try? await Task.sleep(for: .seconds(2))
        // The render holds the main thread for a few hundred ms: wait until no scroll is tracking or decelerating
        // (scroll views run the main run loop in tracking mode, so a default-mode block only comes once the list stands).
        await withCheckedContinuation { c in RunLoop.main.perform(inModes: [.default]) { c.resume() } }
        guard !Task.isCancelled, !done, !model.playerOpen else { return }
        done = true
        render("Player", PlayerScreen(prewarmModel: model))
        // The first MPVolumeView builds its hidden slider and the route plumbing; made here it no longer costs the first
        // edge swipe inside the open player.
        PlayerSystemPrewarm.volumeView()
        try? await Task.sleep(for: .milliseconds(500))
        await withCheckedContinuation { c in RunLoop.main.perform(inModes: [.default]) { c.resume() } }
        guard !Task.isCancelled, !model.playerOpen else { return }
        #if !targetEnvironment(macCatalyst)   // the Mac opens its settings page instead (`MacSettingsView`)
        render("Profil", ProfileView(model: model, prewarm: true))
        #endif
        try? await Task.sleep(for: .milliseconds(500))
        await withCheckedContinuation { c in RunLoop.main.perform(inModes: [.default]) { c.resume() } }
        guard !Task.isCancelled, !model.playerOpen else { return }
        render("Serie", TitlePage.prewarmCover(model: model))
    }

    private static func render(_ name: String, _ screen: some View) {
        let t0 = Date()
        let renderer = ImageRenderer(content: screen
            .frame(width: 390, height: 844)
            .preferredColorScheme(.dark))
        _ = renderer.uiImage
        AppLog.writeOut("[\(name)] vorgewaermt in \(Int(Date().timeIntervalSince(t0) * 1000)) ms")
    }
}

private extension View {
    /// Makes the menus' model for this player once, and again when the player changes. **Never while drawing**: open menus
    /// watch the model, and SwiftUI ends the app when a watched value changes in the middle of an update.
    func preparesMenus(_ menu: PlayerMenuSession, for core: PlayerModel?) -> some View {
        onChange(of: core.map(ObjectIdentifier.init), initial: true) { menu.prepare(player: core) }
    }
}

// MARK: - Hand-over menu (system)

/// **"Übergeben an …" as Apple's own menu** (Liquid Glass drawn by iOS): the small window, the TVs the title can be sent to
/// and AirPlay, all rows from the core's hand-over page. A press goes through the menu session like every row did before.
/// A view of its own: it reads the core's pages here and not in the player's body.
@MainActor private struct PlayerRouteRows {
    let menu: PlayerMenuSession
    let core: PlayerModel
    let isLive: Bool
    let surface: VLCPlayerView?

    /// **Our button, exactly the X beside it**. The disc is the shared `SwiftlyPlayerMenuDisc`; on top lies a UIKit
    /// glass button, drawn at 2 %, that carries the system menu. The menu flows back into that glass button's circle on
    /// close, so no rounded square, and nothing of the glass is visible. Proof and the other variants: zoomprobe Knopf
    /// tab, variant 2b.
    @MainActor var disc: some View {
        SwiftlyPlayerMenuDisc(reduceMotion: Theme.motionReduced) {
            Image(icon: "airplayvideo", size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSize))
                .font(.app(size: CGFloat(SwiftlyDesignTokens.Touch.textGlyphControlSize), weight: Theme.overlayWeight))
                .foregroundStyle(Theme.font)
                .scaleEffect(Theme.motionReduced ? 1 : SwiftlyTokens.State.playerGlyphScale)
        } carrier: { pressed in
            RouteMenuButton(items: items, pressed: pressed, opened: { [menu] in menu.systemMenu(open: $0) })
                .accessibilityLabel(Text("Übergeben an …"))
                .accessibilityIdentifier("player.routeMenu")
        }
        .preparesMenus(menu, for: core)
    }

    /// Read when the menu opens, so the rows are those of that moment.
    private func items() -> [UIMenuElement] {
        var rows: [UIMenuElement] = []
        if !isLive, surface?.isPiPPossible == true {
            rows.append(UIAction(title: String(localized: "Bild im Bild"), image: RouteMenuButton.icon("pip.fill")) { [menu, surface] _ in
                menu.systemMenu(open: false); surface?.startPiP()
            })
        }
        if let page = menu.model?.menus.handoff {
            for row in page.rows { rows.append(action(row)) }
            if let airplay = page.airplay { rows.append(action(airplay)) }
        }
        return [UIMenu(title: String(localized: "Übergeben an …"), options: .displayInline, children: rows)]
    }

    private func action(_ row: PlayerMenuDeviceRow) -> UIAction {
        let isAirPlay: Bool = { if case .airPlay = row.action { return true } else { return false } }()
        let a = UIAction(title: row.name, image: RouteMenuButton.icon(isAirPlay ? "airplayvideo" : "tv")) { [menu] _ in
            menu.systemMenu(open: false); menu.press(row.action)
        }
        if !row.enabled { a.attributes = .disabled }
        return a
    }
}

/// The nearly invisible UIKit glass button that owns the system menu (see `PlayerRouteMenu`).
private struct RouteMenuButton: UIViewRepresentable {
    let items: () -> [UIMenuElement]
    @Binding var pressed: Bool
    let opened: (Bool) -> Void

    static func icon(_ name: String) -> UIImage? {
        UIImage(named: IconMap.assets[name] ?? name)?.withRenderingMode(.alwaysTemplate)
    }

    final class Knob: UIButton {
        var onPress: ((Bool) -> Void)?
        var onMenu: ((Bool) -> Void)?
        override var isHighlighted: Bool { didSet { if isHighlighted != oldValue { onPress?(isHighlighted) } } }
        override func contextMenuInteraction(_ interaction: UIContextMenuInteraction,
                                             willDisplayMenuFor configuration: UIContextMenuConfiguration,
                                             animator: (any UIContextMenuInteractionAnimating)?) {
            super.contextMenuInteraction(interaction, willDisplayMenuFor: configuration, animator: animator)
            onMenu?(true)
        }
        override func contextMenuInteraction(_ interaction: UIContextMenuInteraction,
                                             willEndFor configuration: UIContextMenuConfiguration,
                                             animator: (any UIContextMenuInteractionAnimating)?) {
            super.contextMenuInteraction(interaction, willEndFor: configuration, animator: animator)
            onMenu?(false)
        }
    }

    func makeUIView(context: Context) -> Knob {
        var config: UIButton.Configuration
        if #available(iOS 26.0, *) { config = .glass() } else { config = .plain() }
        config.cornerStyle = .capsule
        config.contentInsets = .zero
        let b = Knob(configuration: config)
        b.alpha = 0.02
        b.showsMenuAsPrimaryAction = true
        update(b)
        return b
    }

    func updateUIView(_ b: Knob, context: Context) { update(b) }

    private func update(_ b: Knob) {
        let items = items
        b.menu = UIMenu(children: [UIDeferredMenuElement.uncached { done in done(items()) }])
        b.onPress = { on in pressed = on }
        b.onMenu = opened
    }
}

// MARK: - The menu's state, away from the player's body

/// The controls' idle clock: `mark` counts up to start the clock over. An object, so a mark does not re-evaluate the player.
@MainActor @Observable
final class PlayerHideClock {
    var mark = 0
}

/// Runs the idle clock on every mark (and when the picture becomes free: the four seconds start from the picture).
private struct PlayerHideTimer: View {
    let clock: PlayerHideClock
    let imageFree: Bool
    let run: () async -> Void

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .task(id: clock.mark * 2 + (imageFree ? 1 : 0)) { await run() }
    }
}

/// **Reads the menu's state for the player**, in its own body: a menu opening or closing re-evaluates this, not the whole
/// player (every open and close cost frames of 40 to 100 ms through a full pass of the player's body).
private struct PlayerMenuWatch: View { // lint-components: allow (invisible observer, draws nothing; not a menu part)
    let menu: PlayerMenuSession
    let opened: (Bool) -> Void
    let covered: () -> Void

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .onChange(of: menu.isOpen) { _, now in opened(now) }
            .onChange(of: menu.holdsPlayback) { _, _ in covered() }
    }
}

/// With a menu open the bar, the centre and the offers step back under the glass (`deaf`: and take no touch).
private struct PlayerMenuStepBack: ViewModifier {
    let menu: PlayerMenuSession
    var deaf = false

    func body(content: Content) -> some View {
        content
            .swiftlyFade(!menu.isOpen)
            .allowsHitTesting(!(deaf && menu.isOpen))
            .swiftlyAnimation(SwiftlyMotion.menu, value: menu.isOpen)
    }
}

/// The edge swipe, off while a menu is open; the menu is read here, not in the player's body.
private struct PlayerEdgeSwipeUnlessMenu: ViewModifier {
    let menu: PlayerMenuSession
    let enabled: Bool

    func body(content: Content) -> some View {
        content.playerEdgeSwipe(enabled: enabled && !menu.isOpen)
    }
}


private extension View {
    /// Ends one part of the player's view type here (`PlayerTypeDepthTests`).
    func playerTypeBoundary() -> AnyView { AnyView(self) }
}

/// **The live session ended without the player's own X** (handed over to another device: the core ends it). The player closes with
/// it. Watched here, in the player: the page under it is out of the window and hears of it too late.
private struct LiveSessionEnd: View {
    let live: LiveStore
    let ended: () -> Void
    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .onChange(of: live.isOpen) { _, open in if !open { ended() } }
    }
}
