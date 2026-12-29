import GameController
import AVFoundation
import JellyfinKit
import SwiftlyCore
import SwiftUI
import SwiftlyDesign

/// The player, modeled on the iPhone version.
///
/// Top right: icon buttons (episodes, settings). Bottom left: title and context
/// line. Bottom right: "Next episode", with the timeline below it and the times
/// at its left and right. Picture-in-picture is omitted; tvOS has none.
///
/// **Focus sits on the timeline, not on a button.** It is the control needed
/// most; left/right seek, up moves to the buttons. The remote's Play/Pause
/// button pauses; there is deliberately no pause button on screen, as in
/// Apple's own player.
struct PlayerScreen: View {
    let model: AppModel
    /// The title at open time. The video surface hangs off it and must not change, or SwiftUI recreates the surface and the stream restarts.
    let startPlan: PlaybackPlan
    let startAt: Double
    /// Closes the player. A callback rather than `dismiss`, because the player is shown as an overlay, not a sheet.
    let close: () -> Void

    /// The current title. **Changes when switching to the next episode.**
    ///
    /// Declared as `let`, everything kept pointing at the old episode after a switch: sheet title, episode list and, above all, the server reports.
    @State private var item: Item
    @State private var plan: PlaybackPlan

    @State private var area: VLCPlayerView?
    /// Top edge of the timeline on screen, measured: the subtitles stay above it while the controls show.
    @State private var barTop: CGFloat?
    /// Counts only while the badge is on; see `TechBadge`.
    @AppStorage("technikschild") private var techBadge = false
    @State private var playValues: PlayValues?
    @State private var position: Double
    /// When the player opened; `TimeAssumption` uses it to tell load-time flicker from real motion.
    @State private var sinceStart = Date()
    @State private var duration: Double = 0
    @State private var running = true
    @State private var firstImagePresent = false
    /// **The start failed** (the engine or the core said so, or no picture after `PlayerStartTimeout`): the veil shows
    /// "Das startet nicht" with retry and close, as on iPhone and Mac. Before this the TV showed the ring for ever.
    @State private var startFailed = false
    /// **The stream broke off after the first picture** (the core's word, `PlayerTransport.failure`): the same page as a failed
    /// start, over the dimmed last picture. Before this the TV showed nothing at all.
    @State private var midFailure: PlayerFailure?
    /// Counts the starts, so the veil's timeout runs once for each.
    @State private var startAttempt = 0
    /// When the first image appeared; a thumb still resting from the click that opened the title must not start scrubbing.
    @State private var imageSince: Date?
    @State private var controlsVisible = true
    /// The picture is currently being cast to another device.
    @State private var handoverRuns = false
    @State private var fadeOutMark = 0
    /// One of the three layers: audio and subtitles, episodes, settings.
    /// The season list: a second box under the Folgen box's pill (its own session, as on iPhone and Mac).
    @State private var seasonMenu = PlayerMenuSession()
    /// **The menus of the buttons** (Optionen, Ton & Untertitel, the season box): the core builds every level, `TVPlayerMenuHost` draws it.
    @State private var menu = PlayerMenuSession()
    /// The bar button that opened the open menu: focus returns to it on close (`closeMenu`).
    @State private var focusReturn = PlayerMenuFocusReturn()
    /// The seasons of the running series and the open one; the episodes layer fills it, the season box reads it.
    @State private var seasonPicker = SeasonPicker()
    /// Preview images above the bar while scrubbing.
    @State private var trickplay = TrickplayImages()
    @State private var tracksSet = false
    @State private var startReported = false
    /// Intro, recap, outro; empty if the server knows none.
    @State private var sections: [JellyfinKit.Segment] = []
    /// The file's chapters; they divide the bar. Empty: one segment.
    @State private var chapter: [Chapter] = []
    /// "Skip intro" and "Next episode" over the picture, without controls. What shows when is defined in `OfferingLayer` in the package. The next-episode card waits while the controls are open and returns when they close; Menu cancels it.
    @State private var layer: OfferingLayer = {
        var e = OfferingLayer()
        e.cardWaitsControls = true
        return e
    }()
    /// The switch is already running; mirrors the latch of `episodesSwitch`.
    @State private var switches = false
    /// "Skip intro and outro automatically" (settings). Off by default.
    @AppStorage("introAbspannAuto") private var autoSkip = false
    /// Sections already skipped on their own in this episode (by start second): once per section.
    @State private var episodesSwitch = EpisodeSwitch()
    /// Plan and file start of the next episode, fetched in the last minutes, as on iPhone (``EpisodePreparation``, rules in `Vorpuffer`).
    @State private var preparation = EpisodePreparation()
    /// Since when the next episode has been loading; for the switch time in the log.
    @State private var switchStart: Date?
    /// Incremented on every title change; the loop resets its state via `PlaybackTick.newTitle`, as on iOS. Without it `sinceMessage` survived the switch and the first report of the new episode came after seconds instead of ten.
    @State private var titleSwitch = 0
    /// Start position of an episode chosen in the episode layer, until the loop takes over.
    @State private var startPostSwitch: Double?
    /// "Next episode could not be loaded." and similar.
    @State private var hint: String?
    /// The next plan comes from a quality choice; used for the hint.
    @State private var qualitySwitched = false
    @State private var tempo: Float = 1.0
    /// Remote playback buttons and the Now Playing display.
    ///
    /// More important on TV than on the phone: the Siri Remote has its own playback buttons, and without a central handler they do nothing while the app is not frontmost.
    @State private var hub = PlaybackHub()
    /// Who holds the remote control and the mark "a player is open": the player that came last (F-614).
    private static var claim = PlayerClaim()
    /// The name of this player for it.
    @State private var claimID = UUID()
    /// **The switch lives in a class, not in the view.**
    ///
    /// It holds `presses`, which is needed because **one key press arrives twice**: as `onPlayPauseCommand` on the focused view and as `togglePlayPauseCommand` from the playback center. Two toggles cancel out. On the phone this goes unnoticed, since only the center path exists.
    ///
    /// Callbacks that linger somewhere (playback center, system) capture the view as it was when registered, so every `running` in them is stale. A class is read by reference and is always current.
    @State private var switchgear = Switchgear()
    /// The group's title has a next episode. Nobody advances by themselves there, someone picks it for all in the player:
    /// its end does not close the player.
    @State private var groupHasNext = false


    /// The target being aimed at while tapping, **separate from `position`**. While set, the bar shows the target rather than the current position, and playback continues.
    @State private var seekTarget: Double?
    /// Waits until tapping stops, then seeks once.
    @State private var seekTask: Task<Void, Never>?
    /// When the last step arrived. It only decides between collecting and seeking immediately; the growing step size is gone, see `jump`.
    @State private var lastStep = Date.distantPast
    /// Whether a finger is currently dragging across the surface.
    ///
    /// A swipe **also** fires step commands, the same ones the ring sends on press. Without this distinction every swipe seeked twice: once by distance, once by step.
    @State private var swipes = false
    @State private var swipeEnd = Date.distantPast
    /// Where the marker came from. A grabbed marker waits for the middle button; a tapped one seeks by itself once tapping rests.
    @State private var markSwipe = false
    /// **A marker was waiting when an edge was pressed**, so that click confirms it, like the middle; see `edgeClicked`. Noted on the press, because the release arrives twice, through GameController and as a tap, in no fixed order, and the first one to confirm clears the marker.
    @State private var edgeConfirms = false
    /// Was the film playing before scrubbing paused it? Then it resumes after confirm or cancel, as in the system player.
    @State private var ranBeforeScrubbing = false
    /// The marker coasting after a fast swipe.
    @State private var rollOut: Task<Void, Never>?
    /// Holding left/right on the click ring: runs while held.
    @State private var sampleTask: Task<Void, Never>?
    /// **Deferred focus placement, only one at a time.** Every place that sets focus again a beat later used to run freely. If a second trigger came within the 80 to 600 ms, the old run then set its stale target and pulled focus away from where the new one had just put it.
    @State private var focusPostPull: Task<Void, Never>?
    @State private var probing = false
    @State private var clickRing = ClickRing()
    /// The "2×" label while the middle of the ring is held (idle layer). The hold itself lives in `switchgear`, because the ring's callbacks linger.
    @State private var holdShows = false
    /// This swipe fetched the controls and does nothing else.
    ///
    /// **The swipe that opens the menu does not seek.** Before, it did both: `swipeStart` shows the controls, so `controlsPresent` became true in the same step and the same finger's motion already moved the timeline. The user only wanted to see where they were and ended up elsewhere.
    @State private var swipeOnlyOpened = false
    @State private var next: Item?
    /// **The next-episode card** (``EpisodeCard``, variant C), kept with its episode and countdown while it zooms into view.
    @State private var cardsSwitch: CardsSwitch?
    @State private var cardsEpisode: Item?
    @State private var cardsClock: FillClock?
    @State private var cardsZoom: Double = 0
    @State private var cardImage: Double = 1
    /// A seek VLC has not reached yet; until then the bar shows the target (`PlaybackTick.Jump`).
    @State private var leap: PlaybackTick.Jump?
    /// The card's fill as one continuous motion (`FillClock`).
    @State private var fillClock = FillClock()

    /// **Whether something is loading although playback should run.**
    ///
    /// Three cases that all occur and used to look the same, namely like nothing: after a seek VLC rebuilds the stream; after returning from the background the picture is frozen while audio already plays; and on a network dropout both stand still.
    @State private var stalls = false
    /// The stall lasts (`PlayerPhase.stallsLong`): the connection hint stands below the ring, as on the iPhone.
    @State private var stallsLong = false
    @State private var stillSince: Date?
    @State private var lastVLCTime: Double = -1

    /// **Where focus is, and whether it is anywhere at all.**
    ///
    /// This used to be a `Bool` for the bar alone. "On the settings button" then looked the same as "nowhere", and restoring focus while stopped kept tearing it off the button, so settings became unreachable. With the targets as an enum, `nil` really means "nowhere", and only then is anything done.
    @FocusState private var focus: FocusTarget?
    /// Where focus goes when the controls appear: the bar, unless "up" asked for the buttons.
    @State private var targetShow: FocusTarget = .bar
    /// The bar button focus is returning to after a menu closed, until it holds. The capsule takes focus only once its fade-in
    /// is done (~0.2 s), so the first assignments are dropped; meanwhile the paused tick must not put focus on the timeline.
    @State private var focusReturning: FocusTarget?

    /// **Watching together.** Set at open if the title is the one the group is watching. The group itself is held by ``SharedModel``.
    ///
    /// Stored twice, for the same reason as `Switchgear`: the view draws from `@State`, while the retained callbacks of the playback center read `switchgear.gemeinsam`. Otherwise pause and seek would bypass the group from there.
    @State private var sharedAn = false
    @State private var bridge = SharedPlayer()
    private var gemeinsam: SharedModel { .shared }
    /// Is this player currently in a group? Then pause, resume and seek go to the server as requests, not to VLC.
    private var inGroup: Bool { switchgear.gemeinsam && gemeinsam.group != nil }
    /// The same for display; held in `@State` so it updates.
    private var groupShow: Bool { sharedAn && gemeinsam.group != nil }
    /// Playback pauses when the app is left; see below.
    @Environment(\.scenePhase) private var phase

    enum FocusTarget: Hashable { case idle, bar, tracks, chapters, settings, episodes, offering, startRetry, startClose }

    /// Tracks sent by the device that sent the first title, see ``PlayRequest/tracks``.
    private let ordered: (itemID: String, tracks: TrackIndices)?

    init(model: AppModel, item: Item, plan: PlaybackPlan, startAt: Double,
         tracks: TrackIndices? = nil, close: @escaping () -> Void) {
        self.model = model
        self.ordered = tracks.map { (item.id, $0) }
        self.startPlan = plan
        self.startAt = startAt
        self.close = close
        // **Do not start at zero.**
        //
        // Otherwise the bar briefly sits at the start and jumps forward once the stream has its position. Barely visible for episodes, clear for movies, which take longer to start.
        _position = State(initialValue: startAt)
        _item = State(initialValue: item)
        _plan = State(initialValue: plan)
        // Shoot path (DEBUG, `-ohneBild`): the control layer as if playing, without a stream.
        if PlayerShoot.withoutImage {
            _position = State(initialValue: PlayerShoot.position)
            _duration = State(initialValue: PlayerShoot.duration)
            _firstImagePresent = State(initialValue: true)
        }
    }

    private var controlsPresent: Bool {
        controlsVisible && firstImagePresent && !layerOpen && midFailure == nil
    }

    private var layerOpen: Bool { menu.isOpen || seasonMenu.isOpen }

    /// **The overlay above the picture**, only without controls and without a sheet. With controls open, the same offer sits in the bar.
    private var cardPresent: Bool {
        layer.display.visible && firstImagePresent && !controlsPresent
            && !layerOpen && !switches && midFailure == nil
    }

    /// The next-episode card is showing (or zooming in); the countdown case of `cardPresent`.
    private var episodesCardPresent: Bool {
        cardsSwitch != nil || (cardPresent && countdownShare != nil)
    }

    /// The pill at the bottom right, except while the card is there.
    private var pillPresent: Bool {
        offeringPresent && countdownShare == nil && cardsSwitch == nil
    }

    private static func spring(_ omega: Double) -> Animation {
        let f = EpisodeCard.spring(omega)
        // lint-motion: allow EpisodeCard spec (JellyfinKit, shared with Android TV)
        return Theme.motion(.interpolatingSpring(mass: 1, stiffness: f.stiffness,
                                                  damping: f.damping))
    }

    /// **The offer button is in one place whether or not the controls are open** (as on iOS). Skipping shows for the first six seconds of the section, afterwards only with the controls (`OfferingLayer.buttonDuration`). When it fades out, `cardPresent` becomes false and focus returns to the rest layer via `onChange(of: cardPresent)`. With the controls closed the card shows; with them open, the normal "Next episode" button. The bar only keeps the space free. `cardPresent` stays the question of whether it shows *without* controls; focus and Back depend on it.
    private var offeringPresent: Bool {
        // While scrubbing it gives way to the preview above the bar.
        guard offering.visible, firstImagePresent, !layerOpen, !switches, seekTarget == nil else { return false }
        return layer.display.visible || (controlsPresent && offering == .nextEpisode && !PlayerNextButton.hidden)
    }

    /// Whether the focus rest is active: no controls, no sheet, no overlay. If the overlay is up, focus belongs to it; otherwise it drifts by swiping onto the invisible surface and a click pauses instead of skipping.
    private var idlePresent: Bool { !controlsPresent && !layerOpen && !cardPresent && midFailure == nil }

    var body: some View {
        ZStack {
            Color.black

            // **A home for focus even when nothing is visible.**
            //
            // `itemWitness.opacity(0)` removes the controls not just from the picture but **from the focus system**. Once they vanish after four seconds, focus sits nowhere, and without focus tvOS accepts no input at all: the film keeps playing, the remote is dead, and the Menu key falls through to the system and leaves the app instead of closing the player.
            //
            // The same applied **before the first frame**, which is why Back in the first seconds went to the Apple TV home screen. Whoever paused early noticed nothing: hiding depends on `running`, so while paused the controls and their focus stayed.
            //
            // This layer is always present and holds focus when nobody else does. It is focusable only then; otherwise it takes focus from the bar when the bar is needed.
            Color.clear
                // **And focusable while it has focus.** If it became unfocusable in the same step in which the controls appeared, and SwiftUI dropped the move to the bar, focus sat on a surface that no longer received commands: up, left, right did nothing. This way the next press arrives here again and fetches the controls.
                .focusable(idlePresent || focus == .idle)
                .focused($focus, equals: .idle)
                // **Up leads upward.** After opening, focus is still here, not on the bar; a press up landed on the bar first, and only the second reached the buttons.
                .onMoveCommand { bearing in
                    area?.corePresent()
                    // **Up or down shows the row** (Folgen, Untertitel, Einstellungen): first focus is the pill, or the captions without one.
                    if bearing == .up || bearing == .down {
                        // The target is noted and applied when the controls appear; see `onChange(of: controlsPresent)`.
                        targetShow = rowFirst
                        // If they are already up because a focus move was dropped, nothing will apply it later, so do it here.
                        if controlsPresent { focus = rowFirst }
                        showItem()
                    } else {
                        pressedAtRest(bearing == .left ? -Double(model.backSeconds) : Double(model.forwardSeconds))
                    }
                }
                // **The press itself, as UIKit delivers it** (select down / up on the focused idle layer): the 2x hold starts half a second after the press. The first-generation remote's edge is a scrub (`holdBegins`), not this.
                .onLongPressGesture(minimumDuration: 60, perform: {}, onPressingChanged: { pressing in
                    if pressing, clickRing.heldEdge == nil { holdMiddleBegins() } else if !pressing { holdMiddleEnds() }
                })
                // **A click while the overlay shows means the overlay**, even if focus never reached it. Measured complaint: the card was up, OK opened the controls instead of the next episode, and a second trip up to the pill was needed. Back is the only way to decline it.
                .onTapGesture {
                    area?.corePresent()
                    // The controls are on screen and only the focus is still here: the click means what it means on the bar.
                    if restMeaning == .act, !switchgear.holdSwallowsClick {
                        focus = .bar
                        click()
                        return
                    }
                    guard !clickRing.takeTap() || edgeConfirms else { return }
                    // The click tvOS delivers with the release of a 2x hold is not a click: it would pause or open the controls.
                    guard !switchgear.holdSwallowsClick else {
                        AppLog.writeOut("[Player] Halten: Klick beim Loslassen verschluckt")
                        return
                    }
                    if cardPresent {
                        AppLog.writeOut("[Angebot] Klick auf der Ruheebene geht ans Angebot")
                        offerClick()
                    } else {
                        wakeControls()
                    }
                }

            if PlayerShoot.withoutImage {
                ShootBackdrop()
            } else {
            VideoSurface(url: startPlan.url, startAt: startAt,
                         container: startPlan.container,
                         buffer: model.bufferLevel,
                         subtitle: model.subtitleFiles(startPlan),
                         softwareDecoder: startPlan.softwareDecoder,
                         tracks: trackRequest(item, startPlan)) { new in
                area = new
                // What was chosen under "Picture" in the sheet also applies to the next episode; same key as the gesture on iPhone.
                new.pictureFormat(PictureModeStore.load())
                // **The button follows VLC's report, not the press.**
                //
                // Measured: from the click until VLC reports "paused" takes 17-25 ms, until the film time actually stands 26-36 ms. Setting the button in the press flips it **before** the picture, which looks like an unresponsive player. A 500 ms tick would be too late.
                //
                // On this report button and picture stop at the same moment; the gap disappears because there are no longer two points in time. The server is told at the same moment; `model` is captured here because the callback outlives this view.
                let reporter = model
                new.runsReported = { [weak new] an in
                    runsReported(an)
                    reporter.runStateReported(running: an, seconds: new?.positionSeconds ?? 0)
                }
                new.jumpReported = { target in reporter.jumpReported(target: target) }
                new.tracksReported = { tracks in reporter.tracksSelected(tracks) }
                new.startErrorReported = { reason in
                    guard !firstImagePresent else { return }
                    AppLog.writeOut("[Player] Start gescheitert: \(reason)")
                    startFailed = true
                }
                new.fileFailed = { reason in
                    // **A downloaded file that does not open: play the stream instead** (same episode, same position).
                    guard plan.url.isFileURL, !firstImagePresent, !inGroup, !switches,
                          reporter.client != nil, !reporter.downloads.playFailed.contains(item.id) else { return false }
                    AppLog.writeOut("[Player] Datei lässt sich nicht öffnen (\(reason)): spiele den Stream")
                    reporter.downloads.playFailed.insert(item.id)
                    changeInto(item, since: position)
                    return true
                }
            }
            }

            // **Opaque, not just a ring.**
            //
            // Before, a bare `Loader()` floated above the running picture. VLC applies the resume position only after the first frame, and in that time the start of the film was visible; the loading screen did not cover it because it covered nothing. The iPhone version has always put black underneath.
            //
            // The loading screen waits for the first picture, which the engine releases only after its play gate (the display-mode switch) is done; the app has no switch wait of its own.
            if !firstImagePresent, cardsSwitch == nil {
                ZStack {
                    Color.black
                    if !startFailed { Loader.far }
                    if startFailed { startFailedVeil }
                }
                .ignoresSafeArea()
                .transition(.opacity)
                // **A timeout instead of endless black** (as on iPhone): no picture after `PlayerStartTimeout` seconds is
                // a failed start. Runs only while the veil is up; a new attempt restarts it.
                .task(id: startAttempt) {
                    try? await Task.sleep(for: .seconds(PlayerStartTimeout.seconds))
                    guard !Task.isCancelled, !firstImagePresent, !startFailed else { return }
                    AppLog.writeOut("[Player] Start gescheitert: \(PlayerStartTimeout.seconds) s ohne erstes Bild")
                    startFailed = true
                }
                // `initial`: after the card of the next episode this veil comes up when the start has already failed.
                .onChange(of: startFailed, initial: true) { _, failed in
                    guard failed else { return }
                    focus = .startRetry
                    // The assignment can fall into the pass that attaches the button, and is then dropped.
                    focusCatchUp {
                        for wait in [80, 250, 600] {
                            try? await Task.sleep(for: .milliseconds(wait))
                            guard !Task.isCancelled, startFailed, !firstImagePresent else { return }
                            if focus != .startRetry, focus != .startClose { focus = .startRetry }
                        }
                    }
                }
            }

            if firstImagePresent, let midFailure, !layerOpen, cardsSwitch == nil {
                ZStack {
                    scrim
                    midFailurePage(midFailure)
                }
                .ignoresSafeArea()
                .transition(.opacity)
                .zIndex(4)
                .onAppear {
                    focus = .startRetry
                    // The assignment can fall into the pass that attaches the button, and is then dropped.
                    focusCatchUp {
                        for wait in [80, 250, 600] {
                            try? await Task.sleep(for: .milliseconds(wait))
                            guard !Task.isCancelled, self.midFailure != nil else { return }
                            if focus != .startRetry, focus != .startClose { focus = .startRetry }
                        }
                    }
                }
            }

            // Lies above everything and takes nothing: the recognizer is attached to the window, not to this surface.
            SwipeField(begins: swipeStart, moved: swiped, ends: swipeFinish)
                .allowsHitTesting(false)

            // **Only the ring, no pause icon.** Paused shows the controls, which stay up while stopped; the design has no center icon, since input is on the clickpad. The pause icon also covered the technical badge.
            if firstImagePresent, (stalls && midFailure == nil) || switches, cardsSwitch == nil {
                Loader(size: 86, strength: 7)
                    .frame(width: 190, height: 190)
                    .overlay(alignment: .top) {
                        if stallsLong, !switches {
                            connectionHint
                                .fixedSize()
                                .offset(y: (190 + 86) / 2 + SwiftlyTokens.TV.Spacing.xl)
                        }
                    }
                    .allowsHitTesting(false)
                    .transition(Theme.motionReduced ? .opacity : .opacity.combined(with: .scale(scale: 0.86)))
                    .zIndex(3)
            }

            // While the card is up, the scrim dims the picture as with open controls, and the card lies in front.
            scrim.swiftlyVeilFade(controlsPresent || layerOpen || (episodesCardPresent && cardsSwitch == nil))
                .animation(Theme.controlsFade, value: episodesCardPresent)

            cardsLayer

            // **The technical badge.** Information only, not a control: it takes neither focus nor input. **Directly on the film**: above the scrim, below title, buttons and bar, and so below the layers. **It slides with the controls**: open, under the title row; closed, at the top edge. Motion instead of a fade, same curve as the controls; with reduced motion it jumps.
            //
            // **Without `.focusable(false)`.** That sounds like "takes no focus" but makes the badge a focus participant that can never be focused, and because of its frame it covers the whole screen up to all edges. The focus search ran into it and found nothing: with the badge on, one could not get from the bar to the buttons or between buttons (measured in the simulator: with the badge all four directions had no target, without it all four did). It is not focusable anyway, since it contains only text.
            if techBadge {
                TechBadge(plan: plan, values: playValues, area: area, far: true)
                    .padding(.leading, Theme.edgePage)
                    .padding(.top, Theme.edgeTop + PlayerMetric.button + Theme.tileSpacing)
                    .offset(y: controlsPresent ? 0 : -(PlayerMetric.button + Theme.tileSpacing))
                    .animation(Theme.controlsFade, value: controlsPresent)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .allowsHitTesting(false)
                    .transition(.opacity)
            }

            itemWitness.swiftlyFadeOverVeil(controlsPresent)
                // No focus target under a layer; otherwise focus drifts sideways out of the layer into the invisible controls.
                .disabled(layerOpen)

            // **Fade out softly, not abruptly**, as on iPhone: removing it from the tree ran hard despite the transition. The pill stays in the tree as long as there is an offer and comes and goes via opacity. The focus search already skips it when invisible (measured while paused: Up from the bar lands on the buttons at the top, with and without the block). **`disabled` on the pill itself** catches the rest: if it still holds focus it takes no click, and `onChange(of: offeringPresent)` releases it. No `.focusable(false)` on the layer: it reaches all edges and would block the focus search like the technical badge did.
            if offering.visible {
                offeringLayer
                    .opacity(pillPresent ? 1 : 0)
                    .allowsHitTesting(pillPresent)
                    .accessibilityHidden(!pillPresent)
                    // Same fade as the controls (`.animation` on `controlsPresent`).
                    .animation(Theme.motion(SwiftlyMotion.quick), value: pillPresent)
                    .transition(.opacity.animation(Theme.motion(SwiftlyMotion.quick)))
            }

            // **The three layers.** Fullscreen over the picture; the controls beneath yield (`controlsPresent`), the auto-hider rests, and Back closes the layer, not the player.
            // The Folgen box is a menu of the same session; it lies under the title (the title stays, as before).

            stateTitle
                .zIndex(6)

            // **The menus of the buttons**: over the title row, in the capsule's place (the season box hangs under the pill).
            TVPlayerMenuHost(session: menu, host: menuHost, closeAfterPick: closeMenu)
                .zIndex(8)
            // **"Untertitel & Ton" and "Einstellungen" as on iPhone and iPad**: the same full-screen glass, sized for ten feet,
            // no X (Back closes).
            if menu.kind == .tracks || menu.kind == .settings || menu.kind == .folgen {
                PlayerOptionsLayer(session: menu, anchors: PlayerMenuAnchors(), host: menuHost, canReport: false, sheet: true,
                                   folgen: { tab in AnyView(folgenPanel(tab)) },
                                   // The box draws its own title right above its list.
                                   folgenTitle: nil)
                    .focusSection()
                    .zIndex(8)
            }
            TVPlayerMenuHost(session: seasonMenu, host: menuHost, seasonAnchor: seasonPicker.buttonFrame)
                .zIndex(9)

            // **What happens in the group, briefly at the top**, so nobody wonders why the film stopped. Under the title row, centered, where nothing needs focus.
            if groupShow, let event = gemeinsam.event {
                TVGroupsEvent(symbol: event.symbol, text: event.text)
                    .padding(.top, Theme.edgeTop + PlayerMetric.button + Theme.tileSpacing)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    .allowsHitTesting(false)
                    .transition(.opacity)
                    .id(event.id)
                    .zIndex(7)
            }
        }
        .swiftlyGlassOverVideo()
        .animation(Theme.motion(SwiftlyMotion.standard), value: gemeinsam.event)
        // What went wrong in "Watch together" shows here too; the page beneath is covered.
        .overlay(alignment: .top) {
            if sharedAn, let error = gemeinsam.error {
                SwiftlyToast(text: error) { gemeinsam.error = nil }
                    .padding(.top, Theme.edgeTop)
                    .transition(.opacity)
            }
        }
        .animation(Theme.motion(SwiftlyMotion.standard), value: gemeinsam.error)
        .overlay(alignment: .bottom) {
            if let hint {
                Text(verbatim: hint)
                    // `.callout` is Apple's size, not part of our scale. Body text, so `Theme.body`.
                    .font(Theme.body)
                    .foregroundStyle(Theme.font)
                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.titleGap)
                    .padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
                    .background(.black.opacity(0.6), in: Capsule())
                    // Above the timeline, so it never covers the button row at the bottom.
                    .padding(.bottom, PlayerMetric.rowBottom + SwiftlyPlayerPill.height + PlayerMetric.rowTop + PlayerMetric.bar + PlayerMetric.overBar)
                    .allowsHitTesting(false)
                    // No `.focusable(false)`: same as the technical badge, it blocks the focus search over the surface, and the bar lies right above. It shows for seconds only and is not focusable, so VoiceOver would never read it without the explicit label.
                    .accessibilityAddTraits(.updatesFrequently)
                    .transition(.opacity)
            }
        }
        .animation(Theme.motion(SwiftlyMotion.standard), value: hint)
        // The small label at the top while the hold runs: information only, no focus, no input.
        .overlay(alignment: .top) {
            if holdShows { AppParts.holdBadge().padding(.top, Theme.edgeTop).allowsHitTesting(false).accessibilityHidden(true).transition(.opacity) }
        }
        .animation(Theme.motion(SwiftlyMotion.standard), value: holdShows)
        // **Spoken, not just shown.** Messages such as "Intro skipped" and "No subtitles" appeared and vanished without VoiceOver noticing: the message is not focusable, so nobody navigates to it.
        .onChange(of: hint) { _, new in
            guard let new else { return }
            AccessibilityNotification.Announcement(new).post()
        }
        .animation(Theme.motion(SwiftlyMotion.standard), value: techBadge)
        .task(id: techBadge) {
            guard techBadge else { return }
            while !Task.isCancelled {
                // The rate is derived from the difference to the last time; see `PlayValues`.
                playValues = PlayValues(area?.statistics, spot: area?.positionSeconds ?? 0,
                                        running: area?.isPlaying ?? false, before: playValues)
                try? await Task.sleep(for: .seconds(2))
            }
        }
        .ignoresSafeArea()
        // **Focus does not arrive by itself.**
        //
        // As an overlay, the player is at first decoration to the focus engine: nothing in it is set, and focus stays where it was. The result was twofold: no direction key arrived, so the controls never appeared, and `onExitCommand` hung on no focused view and fell through to the system, which treated Menu as "leave app". In a navigation stack the player was handed focus; that was borrowed, not built.
        .focusSection()
        // Initially the rest layer: the bar exists only from the first frame, and assigning to something unfocusable does nothing.
        .onAppear { focus = .idle; BackWatch.arm(claimID, back) }
        // **Focus moves with the controls** instead of vanishing with them. While a sheet opens the block applies: the sheet takes focus, and we would be taking it away.
        //
        // **And re-applied on appearance.** The assignment falls into the pass in which the controls first become focusable, and SwiftUI sometimes drops it. Measured: focus stayed on the rest layer, which became unfocusable in the same step, and sat there stuck: up, left and right found no target and nothing responded. As with the overlay (`cardPresent`), it is set again until it sticks.
        .onChange(of: controlsPresent) { _, present in
            guard !layerOpen else { return }
            guard present else { focus = cardPresent ? .offering : .idle; return }
            let target = targetShow
            targetShow = .bar
            focus = target
            let returning = target != .bar && target != .idle
            focusReturning = returning ? target : nil
            focusCatchUp {
                defer { if focusReturning == target { focusReturning = nil } }
                for wait in (returning ? [80, 170, 350, 600] : [80, 250, 600]) {
                    try? await Task.sleep(for: .milliseconds(wait))
                    guard !Task.isCancelled, controlsPresent, !layerOpen else { return }
                    if returning {
                        // The button is set until it holds, whatever took focus meanwhile.
                        if focus == target { return }
                        focus = target
                        continue
                    }
                    guard focus == nil || focus == .idle else { return }
                    focus = target
                    AppLog.writeOut("[Fokus] nachgesetzt auf \(target) nach \(wait) ms")
                }
            }
        }
        // **A hidden pill does not hold focus.** It stays in the tree for the soft fade-out; if focus was on it, it stayed there on a button nobody sees (measured while paused: still `.offering` after hiding). Without controls `onChange(of: cardPresent)` below handles it; with them open, focus goes to the bar right below the pill.
        .onChange(of: offeringPresent) { _, present in
            guard !present, controlsPresent, !layerOpen, focus == .offering else { return }
            focus = .bar
        }
        // **The overlay takes focus and hands it back to the surface.**
        //
        // Set again a beat later: the first assignment falls into the same pass in which the button is first attached, and SwiftUI drops it. Focus returns to the rest layer, not the bar, so the next click pauses instead of opening the controls.
        .onChange(of: episodesCardPresent) { _, present in
            guard cardsSwitch == nil else { return }
            AppLog.writeOut(present ? "[Karte] erscheint bei \(Int(position)) s von \(Int(duration)) s"
                                 : "[Karte] geht (Menü oder Steuerung)")
        }
        .onChange(of: cardPresent) { _, present in
            AppLog.writeOut("[Angebot] \(present ? "ein" : "aus") \(layer.display)")
            if present {
                focus = .offering
                // The card zooms in with a lag, so one retry was not always enough: focus stayed on the rest layer. Keep setting it while the overlay is up and focus is elsewhere.
                focusCatchUp {
                    for wait in [80, 250, 600] {
                        try? await Task.sleep(for: .milliseconds(wait))
                        guard !Task.isCancelled, cardPresent else { return }
                        if focus != .offering { focus = .offering }
                        AppLog.writeOut("[Angebot] Fokus \(String(describing: focus)) nach \(wait) ms · Knopf da \(pillPresent) (Angebot \(offeringPresent), Wechsel \(switches), Kartentausch \(cardsSwitch != nil), Countdown \(countdownShare != nil), sichtbar \(offering.visible))")
                    }
                }
            } else if !controlsPresent, !layerOpen {
                focus = .idle
                focusCatchUp {
                    try? await Task.sleep(for: .milliseconds(80))
                    guard !Task.isCancelled, idlePresent else { return }
                    if focus == nil || focus == .offering { focus = .idle }
                    AppLog.writeOut("[Angebot] Fokus zurück \(String(describing: focus))")
                }
            }
        }
        // **The 2x hold ends with whatever takes the picture away from the thumb**: controls, a menu or the offer card (the idle layer
        // is no longer the click target), a pause, another title, leaving the app.
        .onChange(of: idlePresent && focus == .idle, initial: true) { _, ready in
            switchgear.holdAllowed = ready
            if !ready { holdStop() }
        }
        .onChange(of: running) { _, now in if !now { holdStop() } }
        .onChange(of: item.id) { _, _ in holdStop() }
        // **Reclaim focus after pausing.**
        //
        // No click, no direction, nothing. This is not a play/pause bug but lost focus: without a focused element tvOS accepts no input at all, and the player stands as a still frame. Focus does not arrive by itself; it has to be placed.
        //
        // **Only to a place that can take it** (`PlayerRest`): when a title ends the controls are hidden, the bar takes no focus, and sending it there left it nowhere. Menu then went to the system and left the app.
        .onChange(of: running) { _, _ in
            guard !layerOpen else { return }
            focusHome()
            // **And once more a beat later:** SwiftUI clears focus in the same pass and drops the assignment.
            focusCatchUp {
                try? await Task.sleep(for: .milliseconds(80))
                guard !Task.isCancelled, !layerOpen else { return }
                focusHome()
                // The picture stopped by itself before the end and stays: the controls come up, so it offers play and the way out.
                try? await Task.sleep(for: .milliseconds(250))
                guard !Task.isCancelled, !controlsPresent, standsStill else { return }
                AppLog.writeOut("[Stand] Bild steht bei \(Int(position)) s, Steuerung ein")
                showItem()
            }
        }
        // The overlay follows the intended controls state: at open it is already "on", and its first hide is not a look inside that should dismiss "Skip recap".
        .onChange(of: controlsVisible, initial: true) { _, opened in
            layer.controls(opened: opened)
            fillSet()
        }
        .onChange(of: firstImagePresent) { _, on in imageSince = on ? Date() : nil }
        .onPlayPauseCommand { playbackKey() }
        #if DEBUG
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.hideControls)) { _ in controlsVisible = false }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.showControls)) { _ in showItem() }
        // The harness opens a panel like the iOS player does (`menu` and `chapters` scenarios): the same notification, the same names.
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.openLayer)) { note in
            switch note.object as? String {
            case "settings": openMenu(.settings)
            case "tracks": openMenu(.tracks)
            case "chapters": openMenu(.folgen, panel: .chapters)
            case "episodes": openMenu(.folgen, panel: .episodes)
            default: seasonMenu.close(); menu.close()
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: LiveRun.chooseQuality)) { note in
            // The harness picks a quality like the settings layer does (`qualitySelection`): the core decides, the screen files it.
            area?.coreChooseQuality(note.object as? Int)
            pollCoreSwitch()
        }
        .onChange(of: focus) { _, now in LiveRun.note(["kind": "focus", "target": "\(String(describing: now))"]) }
        #endif
        .onExitCommand { BackWatch.answered(); back() }
        // **After a sheet the controls must come back.**
        //
        // A sheet takes focus. If it closes and nobody takes focus back, it sits nowhere, and then no motion command arrives to wake the controls. The bar was gone and stayed gone.
        .animation(Theme.controlsFade, value: controlsPresent)
        .animation(Theme.motion(SwiftlyMotion.leap), value: running)
        .animation(Theme.motion(SwiftlyMotion.leap), value: stalls)
        // **Leaving the app must stop the sound.**
        //
        // `onDisappear` does not fire: the view does not disappear when tvOS backgrounds the app, it stays and VLC keeps playing, so the sound continued on the Apple TV home screen.
        //
        // Only `.background`, not `.inactive`: that also occurs when the system briefly overlays something, and pausing then would be intrusive.
        // Coming back does **not** resume by itself. Whoever returns presses play; that is a decision, not a side effect.
        // The core starts the next episode by itself only while the chain allows it (`CorePlaybackBackend.prefs`): it is told again
        // whenever the chain changes (a press resets it, the app losing the screen breaks it).
        .onChange(of: phase) { _, new in
            if new != .active { holdStop(); area?.coreScreenLost() }
            if new == .background { area?.coreViewerLeft() }
            // **In a group, leaving means leaving.** Pausing alone would let the others keep playing while this player stands, out of step on return. The badge and the strip lead back in.
            if new == .background, inGroup { leave(); return }
            guard new == .background, let area, area.isPlaying else { return }
            // **Report first, then pause.** VLC's confirmation may only arrive after tvOS has frozen the app, leaving the server with "playing" at an old position for up to ten seconds.
            if startReported, !switches {
                model.backgroundReport(item: item, plan: plan, seconds: position, paused: true)
            }
            area.pause()
            runsSet(false)
            showItem()
        }
        .onAppear {
            Self.claim.take(claimID)
            model.playerOpen = true
            Self.claimAudio()
            model.remoteCommand = execute
            if gemeinsam.belongsGroup(item.id) {
                switchgear.gemeinsam = true
                sharedAn = true
                bridgeCatchUp()
                gemeinsam.plugIn(bridge)
            }
            clickRing.observe(begins: holdBegins, ends: holdEnds,
                              middleBegins: holdMiddleBegins, middleEnds: holdMiddleEnds)
        }
        .onDisappear {
            // **Only what is still its own** (F-614): the next player may have come during the fade-out. Back, the remote control, the
            // ring and the system's play buttons are that one's by now.
            let last = Self.claim.giveBack(claimID)
            if !last { AppLog.writeOut("[Player] Seite geht, der nächste Player steht schon") }
            HandoffStage.shared.playerDistance(item.id)
            clickRing.resolve(last: last)
            holdStop()
            BackWatch.disarm(claimID)
            sampleTask?.cancel()
            focusPostPull?.cancel()
            seekTask?.cancel()
            if last { model.remoteCommand = nil }
            // Closing means leaving.
            if switchgear.gemeinsam {
                switchgear.gemeinsam = false
                gemeinsam.detach(bridge)
            }
            // Before `stop()`: `position` is the view's state, but whoever swaps the lines should not trip over VLC's zero.
            let closing = area?.coreClosing(at: position)
            if closing?.counts != false { model.doneWatch(position: position, duration: duration) }
            area?.stop()
            hub.handIn(last: last)
            if last { model.playerOpen = false }
            // Over the switch: if one is running it is aborted, and if the new episode's start is under way, the stop follows after it.
            let ongoing = (item: item, plan: plan, spot: closing?.seconds ?? position)
            episodesSwitch.close {
                await model.reportStopped(item: ongoing.item, plan: ongoing.plan,
                                          seconds: ongoing.spot)
            }
        }
        .task { await observe() }
        // Shoot path (DEBUG `-ohneBild`): focus on "Nächste Folge", set again until it sticks. With `-ebene` the layer places its own focus.
        .task {
            guard PlayerShoot.withoutImage, !PlayerShoot.layer else { return }
            for wait in [100, 300, 700, 1500] {
                try? await Task.sleep(for: .milliseconds(wait))
                guard !Task.isCancelled else { return }
                if focus != .offering { focus = .offering }
            }
        }
        .task { await lookUp(for: item) }
        // Check once per title whether the server has preview images.
        .task(id: item.id) {
            await trickplay.load(model: model, item: item, plan: plan)
            area?.coreAdopt(trickplay: trickplay.detail)
        }
        // **Per version, not per title**: a director's cut has different chapters. Until they arrive, the bar shows no foreign ones.
        .task(id: [item.id, plan.mediaSourceID]) {
            chapter = []   // also when the version changes without a new title
            let found = await model.chapter(for: item.id, source: plan.mediaSourceID)
            guard !Task.isCancelled else { return }
            chapter = found
            area?.coreAdopt(chapters: found)
        }
        // The episode image is ready for a possible handover; the donor's card needs it in the first frame (``Uebergabeabgang``).
        .task(id: item.id) { await HandoffExit.preload(item, model: model) }
        // The episode layer should already stand when opened.
        .task(id: item.id) {
            if hasEpisodes { await EpisodesLoader.preload(model: model, item: item) }
        }
        .onChange(of: duration) { _, _ in hubReport() }
        .task(id: fadeOutMark) {
            // Take nothing away while paused: whoever paused is not looking at the picture but wants to know where they are.
            guard controlsVisible, running, !PlayerShoot.withoutImage else { return }
            // 8 s instead of 4: the bar disappeared noticeably faster than in other Apple TV clients (Swiftfin uses 10 s).
            try? await Task.sleep(for: .seconds(8))
            // **Not in the middle of a swipe**: the timer counts from the release (`swipeFinish` restarts it).
            guard !Task.isCancelled, !layerOpen, !swipes else { return }
            // A marker nobody sees is no longer intended. If it stayed, the bar would show its old time instead of the position the next time it appears; see `markDiscard`.
            markDiscard()
            controlsVisible = false
        }

        // **The auto-hider must restart when VLC reports the state.**
        //
        // The rocker only commands; `running` is set by the callback 17-25 ms later (see `setzen`). But `show` starts the task immediately, and it still reads the state from *before* the press and exits at `guard running` on "resume". After that nothing stirs: the marker only changes in `show`, and the controls stayed up.
        //
        // iOS had this line from the start (`iOS/PlayerScreen.swift`), tvOS never did; it was missed when deriving. There `hubAdopt()` sits next to it; tvOS does not need that, because `haltOrNext` reads from `switchgear` and not from the captured view.
        //
        // Pause also stops the card's fill at once.
        .onChange(of: running) { _, _ in fadeOutMark += 1; fillSet() }
    }

    // MARK: - Scrim

    /// **Flat, no gradients**: rgba(11,11,13,.42) as in the design and on iPhone. Without dimming, white text over bright scenes would be unreadable.
    /// **Pure black**: `Theme.reason` lifted dark scenes in the TV's HDR mode; see `Ebenengrund`.
    private var scrim: some View { PlayerScrim() }

    // MARK: - Header and bar

    /// For an episode the series, otherwise the title itself.
    private var titleLine: String {
        if item.type == "Episode", let series = item.seriesName, !series.isEmpty { return series }
        return item.name
    }

    /// "Season 1 · Episode 3"; for a movie year, runtime and genre.
    private var metaText: String? {
        if item.type == "Episode" {
            if let season = item.parentIndexNumber, let episode = item.indexNumber {
                return "\(String(localized: "S\(season) · F\(episode)")) · \(item.name)" // the catalog line the core and the phone use, plus the episode name
            }
            return item.contextLine
        }
        let row = item.secondaryLine
        return row.isEmpty ? nil : row
    }

    /// Only episodes of a series have an episode list.
    private var hasEpisodes: Bool { item.type == "Episode" && item.seriesId != nil }

    /// While scrubbing a marker is set; then only the bar counts.
    private var seeks: Bool { seekTarget != nil }

    /// **Title top left, bar at the bottom, nothing between.** No pause button or skip buttons in the middle: input is on the clickpad. No close button: the Back key does that.
    private var itemWitness: some View {
        VStack(alignment: .leading, spacing: 0) {
            header.swiftlyFollowsFade()

            Spacer(minLength: 0)

            TimeBar(position: position, duration: duration, mark: seekTarget,
                       back: Double(model.backSeconds),
                       forward: Double(model.forwardSeconds),
                       jump: { jump($0) }, wake: showItem, click: click,
                       running: running,
                       // The TV's scrub marker is its own (it never reports `scrubMove` to the core), so the core's preview stayed empty and
                       // no picture came: the tile is computed from the marker here.
                       preview: { trickplay.image(at: $0, model: model, core: nil) },
                       hasTrickplay: trickplay.detail != nil,
                       // Both bounds, not just the start: where the intro starts does not say where it ends.
                       sectionLimits: sections.flatMap { [$0.from, $0.until] },
                       chapter: chapter,
                       buffered: PlayerShoot.withoutImage ? PlayerShoot.buffered : nil,
                       focused: focus == .bar)
                .focused($focus, equals: .bar)
                // **One focus decision while a menu closes:** the timeline is not offered to the focus engine while the opener
                // button is the target (`targetShow`) or is still being set (`focusReturning`); the engine would take it in the
                // frames before the capsule has faded in (a visible blip on the timeline).
                .disabled(targetShow != .bar || focusReturning != nil)
                // The bar is a drawing: the position exists only as bar length. Without a value it would be silent.
                .accessibilityElement(children: .combine)
                .accessibilityLabel("Abspielstelle")
                .accessibilityValue(Text(verbatim: spokenState))
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { barTop = $0 }
                .swiftlyFollowsFade()

            buttonRow
                .padding(.top, PlayerMetric.rowTop)
                .swiftlyFade(!seeks)
                // Under the sheets (Folgen, Untertitel & Ton, Einstellungen) the buttons take no focus: it goes into the sheet.
                .disabled(seeks || (menu.isOpen && (menu.kind == .tracks || menu.kind == .settings || menu.kind == .folgen)))
                .focusSection()
        }
        .padding(.horizontal, Theme.edgePage)
        .padding(.top, Theme.edgeTop)
        .padding(.bottom, PlayerMetric.rowBottom)
        .background(SubtitleLiftWatch(area: area, controlsShown: controlsPresent, barTop: barTop))
    }

    /// For VoiceOver: position, length and, if there is one, the chapter.
    private var spokenState: String {
        let spot = String(localized: "\(PlayTime.text(position)) von \(PlayTime.text(duration))")
        guard let name = ChapterBar.chapter(at: position, in: chapter)?.name, !name.isEmpty
        else { return spot }
        return String(localized: "\(spot), \(name)")
    }

    /// Space on the left for the title with the meta line below, the icons on the right. `stateTitle` shows the title itself. While scrubbing, the icons give way to the preview.
    private var header: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.md) {
            VStack(alignment: .leading, spacing: PlayerMetric.titleSpacing) {
                Text(verbatim: titleLine)
                    .font(PlayerMetric.title)
                    .tracking(PlayerMetric.titleTracking)
                    .lineLimit(1)
                    .frame(height: PlayerMetric.titleLine)
                    .hidden()
                    .accessibilityHidden(true)
                HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                    // **In a group, the group shows here**, where season and episode otherwise stand. It is state, so accent color.
                    if groupShow, let group = gemeinsam.group {
                        TVGroupsEntry(name: group.name, withWhom: gemeinsam.withWhom)
                    } else if let metaText { Text(verbatim: metaText) }
                    if !plan.isLossless {
                        Label(plan.method.rawValue, icon: "exclamationmark.triangle.fill")
                            .foregroundStyle(Theme.warning)
                    }
                }
                .font(PlayerMetric.meta)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(1)
                .frame(height: PlayerMetric.metaLine)
            }

            Spacer(minLength: 0)
        }
    }

    /// **The iPad's row of glass pills under the timeline**: Folgen (a series, or a film with chapters), Untertitel & Ton,
    /// Einstellungen, from the left. No AirPlay and no hand-over on the TV, no X (Back closes). The offers (skip intro, next
    /// episode) take the free place at the right end, as on the iPad (`offeringLayer`).
    private var buttonRow: some View {
        HStack(spacing: SwiftlyPending.playerControlGap * SwiftlyPending.sheetTV) {
            if showsFolgen {
                SwiftlyPlayerPill(symbol: "rectangle.stack.fill", title: Text(verbatim: playerListLabel(live: false, episode: hasEpisodes)),
                                  icon: { Image(icon: $0, size: $1) }) {
                    openMenu(.folgen, panel: hasEpisodes ? .episodes : .chapters)
                }
                .focused($focus, equals: pillTarget)
            }
            SwiftlyPlayerPill(symbol: "captions.bubble.fill", title: Text("Untertitel & Ton"), icon: { Image(icon: $0, size: $1) }) {
                openMenu(.tracks)
            }
            .focused($focus, equals: .tracks)
            SwiftlyPlayerPill(symbol: "slider.horizontal.3", title: Text("Einstellungen"), icon: { Image(icon: $0, size: $1) }) {
                openMenu(.settings)
            }
            .focused($focus, equals: .settings)
            Spacer(minLength: 0)
        }
        .frame(height: SwiftlyPlayerPill.height)
    }

    /// Folgen is there for a series and for a film with chapters (Kapitel).
    private var showsFolgen: Bool { hasEpisodes || !chapter.isEmpty }

    private var pillTarget: FocusTarget { hasEpisodes ? .episodes : .chapters }

    /// Where focus lands when the row is asked for.
    private var rowFirst: FocusTarget { showsFolgen ? pillTarget : .tracks }

    /// **The head, one layer above everything.** The title stays where it is with a layer open; if it lived in the header it would fade out with the controls and back in within the layer, flickering. Over the audio and settings layers the meta line stays too (design: "head stays"); the icons do not (see below).
    private var stateTitle: some View {
        let present = controlsPresent || layerOpen
        let copy = menu.isOpen && menu.kind != .folgen
        return HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.md) {
            VStack(alignment: .leading, spacing: PlayerMetric.titleSpacing) {
                Text(verbatim: titleLine)
                    .font(PlayerMetric.title)
                    .tracking(PlayerMetric.titleTracking)
                    .foregroundStyle(Theme.font)
                    .lineLimit(1)
                    .frame(height: PlayerMetric.titleLine)
                if copy, let metaText {
                    Text(verbatim: metaText)
                        .font(PlayerMetric.meta)
                        .foregroundStyle(Theme.fontQuiet)
                        .lineLimit(1)
                        .frame(height: PlayerMetric.metaLine)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Theme.edgePage)
        .padding(.top, Theme.edgeTop)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .allowsHitTesting(false)
        .opacity(present ? 1 : 0)
        .animation(Theme.motion(SwiftlyMotion.select), value: present)
    }

    // MARK: - Menus

    /// The button again closes its menu; another button swaps it. Without the core there is nothing to draw: the core builds every level.
    private func openMenu(_ kind: PlayerMenuKind, panel: PlayerMenuPanelTab = .episodes) {
        // The season list is a second box over the Folgen box; every other button takes the place of what is open.
        let session = kind == .seasons ? seasonMenu : menu
        if kind != .seasons { seasonMenu.close() }
        if session.isOpen, session.kind == kind { kind == .seasons ? session.close() : closeMenu(); return }
        guard let core = area?.playerModel else {
            AppLog.writeOut("[Menü] kein Kern, \(kind) bleibt zu")
            return
        }
        fadeOutMark += 1
        switch kind {
        case .tracks: focusReturn.opened(from: .tracks)
        case .settings: focusReturn.opened(from: .settings)
        case .folgen: focusReturn.opened(from: panel == .chapters && !hasEpisodes ? .chapters : .episodes)
        case .seasons, .handoff: focusReturn.opened(from: nil)
        }
        session.open(kind, player: core, panel: panel)
        // **Focus goes into the sheet** ("Folgen", "Untertitel & Ton", "Einstellungen"). The opening button keeps it otherwise (it is disabled, not gone):
        // let go of it, and the sheet's rows are the only thing left to take it. Set again a beat later, as everywhere here.
        if kind == .tracks || kind == .settings || kind == .folgen {
            focus = nil
            focusCatchUp {
                for wait in [80, 250] {
                    try? await Task.sleep(for: .milliseconds(wait))
                    guard !Task.isCancelled, menu.isOpen, menu.kind == kind else { return }
                    if focus != nil { focus = nil }
                }
            }
        }
    }

    /// Back to the button that opened the menu; the season box leaves the panel where it is.
    ///
    /// **Why this sets `targetShow`:** the controls are hidden while a menu is open, so closing it makes them appear, and
    /// `onChange(of: controlsPresent)` then puts focus on `targetShow` (the timeline) after this function ran and cancelled
    /// its catch-up. The opener goes in there, so the one rule that places focus when the controls return lands on the button.
    /// That rule then keeps setting the button until it holds (`focusReturning`): the capsule takes focus only after its fade-in, the first
    /// assignments are dropped, and the paused tick or the focus engine's own choice would leave it on the timeline (measured with Einstellungen and Folgen).
    private func closeMenu() {
        guard menu.isOpen else { return }
        let kind = menu.kind
        menu.close()
        let opener = focusReturn.closed()
        guard kind != .seasons, let opener else { return }
        let target = focusTarget(for: opener)
        targetShow = target
        showItem()
        focus = target
        focusCatchUp {
            for _ in 0..<8 {
                try? await Task.sleep(for: .milliseconds(60))
                guard !Task.isCancelled, !menu.isOpen else { return }
                if focus == target { break }
                if controlsPresent { focus = target }
            }
            // The controls' rule consumes `targetShow`; if it never ran, do not leave the opener behind for the next time.
            if targetShow == target { targetShow = .bar }
        }
    }

    private func focusTarget(for button: PlayerBarButton) -> FocusTarget {
        switch button {
        case .tracks: .tracks
        case .settings: .settings
        case .episodes: .episodes
        case .chapters: .chapters
        }
    }

    /// What the menus need from the screen: the inputs only it knows and the host actions.
    private var menuHost: PlayerMenuHost {
        var host = PlayerMenuHost()
        host.inputs = { menuInputs() }
        host.perform = { performMenu($0) }
        host.quality = { limit in qualitySelection?.select(limit.map(Int.init)) }
        host.fill = { on in
            UserDefaults.standard.set(on, forKey: "bildfuellend")
            area?.fillFrame(on)
        }
        host.picture = { mode in
            PictureModeStore.save(mode)
            area?.pictureFormat(mode)
        }
        host.afterPlayerAction = { pollCoreSwitch() }
        return host
    }

    private func menuInputs() -> PlayerMenusInputs {
        let group = inGroup ? gemeinsam.group.map { current in
            PlayerMenuGroup(name: current.name,
                            members: gemeinsam.participants.map { PlayerMenuGroupMember(name: $0, me: false, status: .watching) })
        } : nil
        let seasons = seasonPicker.seasons.map { SeasonRow(id: $0.id, name: $0.shownSeasonName, number: $0.indexNumber.map(Int64.init)) }
        return PlayerMenusInputs(language: AppCore.language,
                                 techBadge: UserDefaults.standard.bool(forKey: "technikschild"), group: group,
                                 look: model.subtitleLook.info, seasons: seasons, shownSeason: seasonPicker.selected?.id,
                                 handoff: .devices(devices: []), system: .here)
    }

    /// The actions the core hands back: only the screen can do them.
    private func performMenu(_ action: PlayerMenuAction) {
        switch action {
        case let .look(info): model.subtitleLook = SubtitleLook(info)
        case let .techBadge(on): UserDefaults.standard.set(on, forKey: "technikschild")
        case .leaveGroup: closeMenu(); leave()
        // "Gemeinsam schauen" outside a group: the card that starts one, over the player (it did nothing on the TV).
        case .startTogether: closeMenu(); SharedModel.shared.openCreate(for: item, on: .player)
        case let .selectSeason(id): AppLog.writeOut("[Staffel] perform selectSeason \(id)"); seasonPicker.chosen = id; seasonMenu.close()
        // Run by the core, or never offered on Apple TV (`MenuSystem::can`). No `default`: a new action of the core has to be answered here.
        case .player, .open, .lockScreen, .reportProblem, .searchSubtitles, .handoff, .airPlay: break
        }
    }

    // MARK: - Folgen box

    /// Cancels the previous deferred placement and remembers the new one; see `focusPostPull`.
    private func focusCatchUp(_ labor: @escaping @MainActor () async -> Void) {
        focusPostPull?.cancel()
        focusPostPull = Task { @MainActor in await labor() }
    }

    /// The Folgen box's content: the episodes panel (with the Kapitel tab and the season button), or for a film its chapters.
    @ViewBuilder
    private func folgenPanel(_ tab: PlayerMenuPanelTab) -> some View {
        TVFolgenBox(model: model, item: item, hasEpisodes: hasEpisodes, picker: seasonPicker,
                    seasonText: menu.model?.menus.episodes.seasonButton?.value.text,
                    frozen: seasonMenu.isOpen, openSeasons: { openMenu(.seasons) },
                    hasChapters: !chapter.isEmpty, chosenSeason: seasonPicker.chosen, area: area,
                    chapterPreview: { trickplay.image(at: $0, model: model, core: .some($1)) },
                    close: closeMenu, startTab: tab, sheet: true) { episode in
            closeMenu()
            // Choosing the current episode means: keep watching.
            guard episode.id != item.id else { return }
            // In a group nobody switches alone: the choice sets the queue and everyone loads the episode (as on iOS).
            if inGroup { gemeinsam.bitTitle(episode.id); return }
            changeInto(episode, since: episode.resumeFrom ?? 0)
        }
        // **Not on every tick**; see `TVFolgenBox.==`.
        .equatable()
    }

    // MARK: - Skip

    /// **The offer button**, right above the bar, in the same place whether the controls are open or closed. During the countdown the pill fills from the left. A click executes; Back closes only the overlay.
    private var offeringLayer: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            HStack(spacing: 0) {
                Spacer(minLength: 0)
                offeringPill
                    .disabled(!pillPresent)
                    .focused($focus, equals: .offering)
                    // Without controls a direction key fetches them, otherwise focus would be trapped in the pill. A "Next episode" card is thereby cancelled (`OfferingLayer.controls`), a skip button stays. With the controls open, focus moves as usual.
                    .onMoveCommand { _ in
                        area?.corePresent()
                        guard !controlsPresent else { return }
                        AppLog.writeOut("[Angebot] Richtung holt die Steuerung")
                        wakeControls()
                    }
                    .accessibilityValue(countdownShare.map {
                        _ in Text("Startet in \(layer.countdownRest) Sekunden")
                    } ?? Text(verbatim: ""))
            }
        }
        .padding(.horizontal, Theme.edgePage)
        // At the right end of the button row, as on the iPad: the same place with the controls open or closed.
        .padding(.bottom, PlayerMetric.rowBottom)
    }

    private var offeringPill: some View {
        Button(action: offeringRun) {
            // **White pill with the skip icon**, for both offers, as in the design and on iPhone. The label is built as a `String` in the package; `verbatim` prevents a second lookup.
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Image(icon: "forward.end.fill", size: 28)
                Text(verbatim: offering.label)
            }
        }
        // With automatic skipping the underline is the countdown to the skip.
        // **Lit while the picture holds focus**: a click there runs the offer (`onTapGesture` on the rest layer), so the pill
        // shows it is the one a click means, as the Apple TV app's skip button does, whether or not focus reached it.
        .buttonStyle(PillsStyle(underline: PlayerShoot.withoutImage ? PlayerShoot.countdown : layer.skipShare,
                                lit: pillPresent && !controlsPresent && focus == .idle))
        .animation(SwiftlyMotion.standard, value: layer.skipShare)
        .accessibilityLabel(Text(verbatim: offering.label))
    }

    private var countdownShare: Double? {
        if case let .card(share) = layer.display { return share }
        return nil
    }

    /// Which button applies. Same rule as on iOS; it lives in the package so the four platforms do not drift apart.
    private var offering: ButtonOffering {
        // Shoot path: the pill is always there.
        if PlayerShoot.withoutImage { return .nextEpisode }
        // No button during the switch: a second press meant two switches.
        guard !switches else { return .nobody }
        let base = SectionLogic.offering(position: position, duration: duration,
                                sections: sections,
                                hasNextEpisode: next != nil)
        return area?.coreOffering(base: base) ?? base
    }

    /// The card was tapped: the core's switch that follows is a card switch (zoom).
    @State private var cardTapped = false

    private func cardClick(_ episode: Item) {
        layer.pressed()
        AppLog.writeOut("[Karte] geklickt")
        if area?.coreDecides == true { cardTapped = true; area?.corePressOffer(); pollCoreSwitch() }
        else { changeInto(episode, fromCard: true) }
    }

    /// The core decided to switch (press, auto skip, card countdown out, end of file): the screen runs the switch.
    private func pollCoreSwitch() {
        guard let calls = area?.coreTakeCalls() else { return }
        // The title ran out and nothing follows (the core's rule): back to the page before it, as with Menu.
        if calls.close {
            // The end, not the last tick before it: the page behind reads it on the way out.
            if let core = area?.coreTransport?.value { position = core.position }
            leave()
            return
        }
        if let chosen = calls.quality {
            model.alwaysDirectPlay = chosen.directPlay
            if !chosen.directPlay { model.bitratesLimit = Int(chosen.limit) }
            AppLog.writeOut("[Qualität] \(chosen.directPlay ? "Direct Play" : "\(chosen.limit) Mbit/s") — neu laden bei \(Int(position)) s")
            
            area?.coreQualityWish = true
        }
        if calls.forgetPrepared { preparation.forget() }
        guard let call = calls.switchTo else { return }
        // The same id is the reload of a quality choice.
        guard let episode = call.id == item.id ? item : next.flatMap({ $0.id == call.id ? $0 : nil }) else { return }
        let fromCard = call.fromCard || cardTapped
        cardTapped = false
        if call.fromCard { AppLog.writeOut("[Karte] Countdown abgelaufen") }
        changeInto(episode, since: call.since, fromCard: fromCard)
    }

    /// The overlay's action without its button: the card if it shows, otherwise the pill.
    private func offerClick() {
        if episodesCardPresent, cardsSwitch == nil, let episode = cardsEpisode ?? next, !inGroup {
            cardClick(episode)
        } else {
            offeringRun()
        }
    }

    private func offeringRun() {
        layer.pressed()
        AppLog.writeOut("[Angebot] gedrückt \(offering)")
        switch offering {
        case .nobody:
            break
        case let .skip(to, _):
            // The core's countdown stops with the press (it would act again at its end), and the press already seeks: the
            // screen's jump then only moves the display. Two seeks on top of each other left the paused picture standing.
            let way = OfferSkip(inGroup: inGroup, coreDecides: area?.coreDecides == true)
            if way.pressesCore { area?.corePressOffer() }
            jumpRun(to, seeks: way.screenSeeks)
        case .nextEpisode:
            if area?.coreDecides == true { area?.corePressOffer(); pollCoreSwitch() }
            else if let episode = next { changeInto(episode) }
        }
    }

    // MARK: - Commands

    /// **Leaving the player.** The engine gives the output back to the UI mode when `onDisappear` stops it (`stop(resetDisplay: true)`); the app writes no display criteria itself any more.
    private func leave() {
        close()
    }

    /// **Playback moves to another device** (``Uebergabeabgang``). The position goes to the server at once (the other side waits for it), the controls go, and the picture stops at 0.12 s and leaves as a card.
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
                                done: { leave() })
    }

    /// "Das startet nicht" with a way out; focus lands on "Erneut versuchen".
    private var startFailedVeil: some View {
        failurePage(title: Text("Das startet nicht"),
                    text: Text("Die Datei oder der Server liefert kein Bild. Prüf die Verbindung und versuch es noch einmal."),
                    retry: { startNewTry() })
    }

    /// The core's words for a stream that broke off; "Erneut versuchen" loads again where the last picture or jump was.
    private func midFailurePage(_ failure: PlayerFailure) -> some View {
        failurePage(title: Text(LocalizedStringKey(failure.header)), text: Text(LocalizedStringKey(failure.text))) {
            AppLog.writeOut("[Player] Wiedergabe erneut versucht ab \(Int(position)) s")
            midFailure = nil
            focus = .idle
            area?.coreRetry()
        }
    }

    private func failurePage(title: Text, text: Text, retry: @escaping () -> Void) -> some View {
        VStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
            Image(icon: "exclamationmark.triangle")
                .font(.app(size: 88))  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(Theme.fontVeryQuiet)
            title
                .font(Theme.rail)
                .foregroundStyle(Theme.font)
            text
                .font(Theme.body)
                .foregroundStyle(Theme.fontQuiet)
                .multilineTextAlignment(.center)
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Button("Erneut versuchen", action: retry)
                    .buttonStyle(SwiftlyButtonStyle(.secondary, size: .regular, stretches: false, radius: Theme.corner))
                    .focused($focus, equals: .startRetry)
                Button("Schließen") { leave() }
                    .buttonStyle(SwiftlyButtonStyle(.secondary, size: .regular, stretches: false, radius: Theme.corner))
                    .focused($focus, equals: .startClose)
            }
            .padding(.top, SwiftlyTokens.TV.Spacing.xs)
        }
        .padding(.horizontal, 120)  // lint-components: allow tv layout offset above the 48 pt scale step, no spacing token
        .transition(.opacity)
    }

    /// "Try again" in the start veil: same title, same position, fresh setup.
    private func startNewTry() {
        AppLog.writeOut("[Player] Start erneut versucht")
        startFailed = false
        startAttempt += 1
        focus = .idle
        area?.buffer = model.bufferLevel
        area?.trackRequest = trackRequest(item, plan)
        area?.play(url: plan.url, offSeconds: position > 0 ? position : startAt, container: plan.container,
                   subtitle: model.subtitleFiles(plan), softwareDecoder: plan.softwareDecoder)
    }

    /// Focus back to the bar and show the controls.
    /// Focus to where it can sit now: the bar with the controls, the offer card, otherwise the rest layer.
    private func focusHome() {
        // The start error's own buttons keep it.
        if focus == .startRetry || focus == .startClose { return }
        switch PlayerRest.home(controlsShown: controlsPresent, cardShown: cardPresent) {
        case .bar: focus = .bar
        case .offering: focus = .offering
        case .idle: focus = .idle
        }
    }

    /// The picture stands and nothing is about to change that.
    private var standsStill: Bool {
        midFailure == nil && PlayerRest.showsControls(running: running, pictureShown: firstImagePresent, menuOpen: layerOpen, cardShown: cardPresent,
                                 switching: switches || cardsSwitch != nil || handoverRuns,
                                 atEnd: duration > 0 && position >= duration - 1 && !(inGroup && groupHasNext))
    }

    private func wakeControls() {
        focus = .bar
        showItem()
    }

    /// Menu / Back. Called by `onExitCommand`, and by `BackWatch` when that stays silent.
    private func back() {
        area?.corePresent()
        // **An open menu answers first**: one level back, then closed (the focus returns to the button that opened it).
        // The season list lies over the Folgen box, so it answers first; a stale scrub marker must not take the press instead.
        if seasonMenu.isOpen {
            seasonMenu.close()
            AppLog.writeOut("[Zurück] Staffelliste")
            return
        }
        if menu.isOpen {
            if seekTarget != nil || probing { markDiscard() }
            if menu.navigator.current != nil { menu.back() } else if menu.innerBack?() == true {} else { closeMenu() }
            AppLog.writeOut("[Zurück] Menü")
            return
        }
        // **Menu cancels scrubbing and takes the bar with it**, not playback. Someone who overshot wants to return to their place, not leave the film; one press has to clear the picture, or Back seems to do nothing until the bar times out.
        else if seekTarget != nil || probing {
            markDiscard()
            controlsVisible = false
            AppLog.writeOut("[Zurück] Marke verworfen, Steuerung aus")
        }
        // **If the controls are showing, they go first**; only the second press leaves the film. Whoever just woke them wants to keep watching.
        else if controlsPresent {
            controlsVisible = false
            AppLog.writeOut("[Zurück] Steuerung aus")
        }
        // Back closes only the overlay; the film keeps playing.
        else if cardPresent {
            if layer.close() { area?.coreDismissOffer() }
            AppLog.writeOut("[Angebot] Zurück schließt")
        }
        else { leave() }
    }

    private func showItem() {
        controlsVisible = true
        fadeOutMark += 1
    }

    /// Pause or resume: **one path for everything**.
    ///
    /// Two pitfalls are explicitly switched off here:
    ///
    /// 1. **What the system sends decides nothing.** On Apple TV the Play/Pause press arrives via the playback center, and tvOS chooses itself between "play", "pause" and "toggle". It always chose "pause": the first press paused, every further one had nothing to do. So **all three** commands lead here, and the toggle happens here.
    ///
    /// 2. **The state is not read from the view.** `area` is a class and tells the truth, even from a callback that could be weeks old. `running` in a captured view copy only says what applied at registration.
    private func haltOrNext(_ source: String = "Klick") {
        // **Follow our own state, not VLC's**; see `Switchgear.running`. Read from the class, not from `@State`, since this is also called from retained callbacks.
        //
        // And without setting the state at once: the rocker only says "the other one", so it may only command. VLC reports how it turned out; see `runsReported`.
        //
        // **Toggling is against the intended state, not VLC's report.** The report comes after the command; whoever pressed twice quickly toggled against the old state, so the second press commanded the same again and was lost.
        //
        // **In a group this is a request.** The button flips only when the command comes back from the server, then for everyone at once.
        if inGroup {
            AppLog.writeOut("[Taste] \(source): Bitte an die Gruppe")
            markDiscard(resume: false)
            gemeinsam.bitToggle(runningCurrently: switchgear.running)
            showItem()
            return
        }
        AppLog.writeOut("[Taste] \(source): \(switchgear.intent.plays ? "anhalten" : "abspielen")")
        setDown(running: !switchgear.intent.plays, immediateShow: false)
    }

    /// **The remote's Play/Pause key**, when tvOS hands it to the focused view. The other way is the playback center (`fromHub`);
    /// `PlayKeyPresses` says when both bring the same press.
    private func playbackKey() {
        area?.corePresent()
        guard switchgear.presses.key(at: Self.now) else {
            AppLog.writeOut("[Taste] Wiedergabetaste verworfen, die Zentrale war es schon")
            return
        }
        haltOrNext("Wiedergabetaste")
        switchgear.presses.done(at: Self.now)
    }

    /// **Playback center commands**: the remote's key while the film plays, Control Center, the iPhone as remote.
    ///
    /// They act at once. They used to wait 150 ms for the key and were dropped when it came within 300 ms of them: that made every
    /// pause late and swallowed a second press soon after a first one.
    private func fromHub(_ name: String, runningCount should: Bool?) {
        // No press: the app's own halt and resume (an interruption, another output). It sets a state and never toggles.
        guard let press = hub.press else {
            if let should, should != switchgear.intent.plays {
                AppLog.writeOut("[Taste] System \(name)")
                setDown(running: should)
            }
            return
        }
        let delivered = press.delivered.timeIntervalSinceReferenceDate
        let kind = press.asks.map { $0 ? "abspielen" : "anhalten" } ?? "umschalten"
        let late = Int((Self.now - delivered) * 1000)
        guard switchgear.presses.center(delivered: delivered, now: Self.now, asks: press.asks, plays: switchgear.intent.plays) else {
            AppLog.writeOut("[Taste] Zentrale \(kind) verworfen, die Taste war es schon (\(late) ms)")
            hub.pressTaken(running: switchgear.intent.plays)
            return
        }
        area?.corePresent()
        // Which command tvOS chose decides nothing here: it goes by the state it was told last, and that lags. A press changes the state.
        haltOrNext("Zentrale (\(kind), \(late) ms)")
        switchgear.presses.done(at: Self.now)
    }

    /// A jump has not landed or data is missing: the engine answers a pause or a resume only afterwards.
    private var engineBusy: Bool { leap != nil || stalls }

    private static var now: Double { Date().timeIntervalSinceReferenceDate }

    /// Both halves of the run state at once: the view draws from `@State`, the callbacks read from the class.
    /// `asked: false`: read from the engine, not commanded.
    private func runsSet(_ new: Bool, asked: Bool = true) {
        running = new
        switchgear.running = new
        if asked { switchgear.intent.ask(plays: new, at: Self.now) } else { switchgear.intent.report(plays: new, at: Self.now) }
    }

    /// **VLC's report.** Shortly after a command it is that command's echo or an older one's; only afterwards does it update the intended state, because then it is something VLC did by itself (end, interruption).
    private func runsReported(_ new: Bool) {
        running = new
        switchgear.running = new
        switchgear.intent.report(plays: new, at: Self.now)
    }

    /// Pause or resume, **absolute**, not toggling.
    ///
    /// `play`, `halt` and `toggle` used to all become the same toggle. While both sides hold the same state, that goes unnoticed. When they diverge, it is why it can no longer be straightened out: the phone sends "pause", we switch to play, and the more you press the more twisted it gets.
    ///
    /// An explicit command therefore sets a state; only the rocker on the remote toggles.
    ///
    /// `immediateShow` separates command from display: an explicit "play" or "pause" from outside says what should hold and may set the state. The rocker only says "the other one", so there the display waits for VLC's report.
    private func setDown(running should: Bool, immediateShow: Bool = true) {
        guard let area else { return }
        // In a group an explicit play/pause is a request, and only if it would change something.
        if inGroup {
            markDiscard(resume: false)
            if should != switchgear.running {
                gemeinsam.bitToggle(runningCurrently: switchgear.running)
            }
            showItem()
            return
        }
        if should, area.coreGoOn() { return pollCoreSwitch() }
        // In the Schaltwerk, not in the state: otherwise an old callback reads an old value.
        switchgear.intent.ask(plays: should, at: Self.now)
        // Pause/resume means "here", not "there": the marker is discarded, not confirmed. Confirming stays with the middle button.
        markDiscard(resume: false)

        if should { resume() } else { area.pause() }
        // While a jump is under way or data is missing the engine confirms nothing until the picture is there: the press shows at once.
        if immediateShow || engineBusy { runsSet(should) }
        hub.stateCatchUp(position: position, running: should, tempo: tempo)
        showItem()
    }

    /// Resume at the viewer's request, a bit earlier after a long pause (``Pausenruecksprung``, as on iPhone). The display takes the target at the same moment. Not in a group (`setzen` does not get this far there) and not at the end of scrubbing, which calls `resume()` without it.
    private func resume() {
        guard let target = area?.resume(jumpBack: !inGroup) else { return }
        jumped(on: target)
    }

    /// Whether VLC still delivers what it should.
    ///
    /// Two signs, because there are two kinds of stall. **The time stands still**: data is missing, after a seek or a network dropout. **There is no video output**: audio keeps playing and only the picture is frozen; this is how VLC returns from the background when tvOS has taken away its access to the picture.
    ///
    /// The core knows more than the clock: it waits 400 ms, counts a clock without a picture as standing, and gives up in the end.
    private func stallAdopt(_ core: PlayerTransport) {
        let failure = firstImagePresent && core.phase == .failed ? core.failure : nil
        if failure != midFailure {
            withAnimation(Theme.motion(SwiftlyMotion.leap)) { midFailure = failure }
            // The film went on by itself: the page's buttons go and must not keep the focus.
            if failure == nil, focus == .startRetry || focus == .startClose { focus = .idle }
            if let failure {
                // Not `closeMenu`: it hands the focus back to a button that is gone now.
                if menu.isOpen { menu.close(); _ = focusReturn.closed() }
                if seasonMenu.isOpen { seasonMenu.close() }
                AccessibilityNotification.Announcement(String(localized: String.LocalizationValue(failure.header))).post()
            }
        }
        let new = firstImagePresent && core.phase.stalls
        if new != stalls { withAnimation(Theme.motion(SwiftlyMotion.leap)) { stalls = new } }
        let long = new && core.phase.stallsLong
        if long != stallsLong { withAnimation(Theme.motion(SwiftlyMotion.leap)) { stallsLong = long } }
    }

    /// Not an error but an intermediate state, so calm and without a button; it goes by itself once the stream runs again. The iPhone's
    /// `connectionHint` in the TV's sizes. It takes no focus.
    private var connectionHint: some View {
        VStack(spacing: SwiftlyTokens.TV.Spacing.railTitle) {
            Text("Verbindung unterbrochen")
                .font(Theme.listTitle)
            Text("Läuft weiter, sobald das Netz zurück ist.")
                .font(Theme.small)
                .foregroundStyle(Theme.fontQuiet)
        }
        .foregroundStyle(Theme.font)
        .padding(.horizontal, SwiftlyTokens.TV.Spacing.xl)
        .padding(.vertical, SwiftlyTokens.TV.Spacing.rowPadH)
        .background(SwiftlyPending.scrimNotice.color, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
        .transition(.opacity)
    }

    /// Only after just under a second: every seek stalls briefly, and a spinner flashing on every key press is worse than none.
    private func checkStall(_ area: VLCPlayerView) {
        // Only the core knows how long a stall lasts.
        if stallsLong { stallsLong = false }
        guard running, firstImagePresent else {
            stillSince = nil
            stalls = false
            lastVLCTime = area.positionSeconds
            return
        }

        let now = area.positionSeconds
        if abs(now - lastVLCTime) < 0.05 {
            stillSince = stillSince ?? Date()
        } else {
            stillSince = nil
        }
        lastVLCTime = now

        // **Only the clock, not `showsImage`.**
        //
        // `hasVideoOut` says whether an output module is attached, not whether frames arrive. Used as a second sign, a module that reports nothing for other reasons would have left the spinner up permanently, and a spinner that is always there says nothing. The stalled clock is unambiguous: with no data, time does not advance.
        let timeStands = stillSince.map { Date().timeIntervalSince($0) > 0.9 } ?? false
        let new = timeStands
        if new != stalls {
            withAnimation(Theme.motion(SwiftlyMotion.leap)) { stalls = new }
        }
    }

    private func hubAdopt() {
        hub.adopt(.init(
            // **Explicit commands set a state, the rocker toggles.**
            //
            // Before, all three did the same. That was right against the problem of the time: callbacks read a frozen state, so none of them could ask. Now the state lives in the `Switchgear` and is always current by reference, so asking is allowed again.
            //
            // And necessary: toggling commands make a diverged state incurable. Whoever presses "pause" on the phone and gets playback cannot fix it with any number of attempts.
            play:   { fromHub("abspielen", runningCount: true) },
            halt:    { fromHub("anhalten", runningCount: false) },
            toggle:  { fromHub("umschalten", runningCount: nil) },
            jumpOn: { target in hubJump(target) },
            forward:         { jump(Double(model.forwardSeconds)) },
            back:     { jump(-Double(model.backSeconds)) },
            // No next episode in a group; see `lookUp`.
            next:    inGroup ? nil : next.map { episode in { changeInto(episode) } }))
        hubReport()
    }

    /// A seek from the playback center; in a group a request. Reads `switchgear` because the callback is retained.
    private func hubJump(_ target: Double) {
        if inGroup { gemeinsam.bitJump(on: target) }
        else { area?.seek(toSeconds: target) }
        jumped(on: target)
    }

    private func hubReport() {
        hub.report(item: item, position: position, duration: duration, tempo: tempo,
                        running: running,
                        jumpDistance: (model.backSeconds, model.forwardSeconds),
                        imageUrl: model.lockImageURL(for: item))
    }

    /// Seeking: collect, accelerate, jump **once**.
    ///
    /// Four rules; the third is where it failed twice.
    ///
    /// 1. **The first press with hidden controls only shows them.** On the phone you tap a visible button; here you press a direction blind, and that must not seek at once.
    ///
    /// 2. **A single press seeks immediately**: ten back, thirty forward, as on the phone. Before, even a single press first collected a marker; you pressed and nothing happened until you confirmed.
    ///
    /// 3. **Fast tapping still collects.** VLC rebuilds the stream on every seek; one seek per press made the player audibly rush through the file. So continued tapping only moves the marker, and the seek happens once when tapping rests. How fast that is exists nowhere as a number; it is in the times below the bar.
    ///
    /// 4. **Swipe beats step.** A swipe across the surface produces the same step commands as a press on the ring. During and shortly after a swipe the step is therefore ignored, or every swipe would seek twice.
    /// - Parameter pressed: a real press on the surface, not a step command. A swipe fires step commands of its own, so those
    ///   are ignored while a finger moves; a press on the edge never comes from a swipe, and the finger always slides a little before it.
    private func jump(_ seconds: Double, pressed: Bool = false) {
        guard duration > 0, !probing else { return }
        guard controlsPresent else { showItem(); return }
        guard pressed || (!swipes && Date().timeIntervalSince(swipeEnd) > 0.35) else { return }

        let sinceLast = Date().timeIntervalSince(lastStep)
        lastStep = Date()
        showItem()

        let target = min(max((seekTarget ?? position) + seconds, 0), duration)

        // A grabbed marker waits for the middle button. The ring then only moves it; it must not confirm it behind the back of someone still searching.
        if markSwipe {
            seekTarget = target
            showItem()
            return
        }

        seekTask?.cancel()
        if seekTarget == nil, sinceLast > 0.45 {
            jumpRun(target)
            return
        }

        seekTarget = target
        seekTask = Task {
            try? await Task.sleep(for: .milliseconds(350))
            guard !Task.isCancelled, let spot = seekTarget else { return }
            jumpRun(spot)
        }
    }

    // MARK: - Holding

    /// **Holding left/right seeks in steps**, as in the system player.
    ///
    /// Holding used to collect only single jumps. Now, after half a second the film pauses and the marker runs: 10, then 30, then 90 seconds of film per second, a step faster every two seconds. Releasing jumps there and lets it play; Menu cancels.
    ///
    /// **The marker, not the playback rate.** Apple plays faster when fast-forwarding; VLC cannot do that backwards at all, and with 4K HEVC in direct play forwards only stutteringly. This way both directions behave the same and the decoder is left alone.
    private func holdBegins(_ bearing: Int) {
        edgeConfirms = markSwipe
        guard duration > 0, !layerOpen else { return }
        // **Not in the first moments.** Measured: right after opening a title the film paused by itself and the scrub bar came up, without anyone meaning to; Back then went dead. Whoever rests a thumb on the edge of the click ring while the player opens must lift it first.
        let since = imageSince.map { Date().timeIntervalSince($0) }
        guard let since, since > 1.5 else {
            AppLog.writeOut("[Spulen] Halten \(bearing < 0 ? "links" : "rechts") am Anfang ignoriert (Bild seit \(since.map { String(format: "%.1f", $0) } ?? "—") s)")
            return
        }
        AppLog.writeOut("[Spulen] Halten \(bearing < 0 ? "links" : "rechts") nach \(String(format: "%.1f", since)) s")
        sampleTask?.cancel()
        sampleTask = Task {
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled else { return }
            probing = true
            seekTask?.cancel()
            seekTask = nil
            rollOut?.cancel()
            // In a group scrubbing does not pause: that would be a pause bypassing the group. The seek happens on release, as a request.
            if !ranBeforeScrubbing, !inGroup, switchgear.running, let area {
                area.pause()
                runsSet(false)
                ranBeforeScrubbing = true
            }
            markSwipe = true
            if seekTarget == nil { seekTargetSet(leap?.target ?? position) }
            let beginning = Date()
            while !Task.isCancelled {
                let t = Date().timeIntervalSince(beginning)
                let tempo: Double = t < 2 ? 10 : (t < 4 ? 30 : 90)
                seekTargetSet((seekTarget ?? position) + Double(bearing) * tempo * 0.1)
                try? await Task.sleep(for: .milliseconds(100))
            }
        }
    }

    private func holdEnds(_ edge: Int?) {
        sampleTask?.cancel()
        sampleTask = nil
        guard probing else {
            if let edge { edgeClicked(edge) }
            return
        }
        probing = false
        if let target = seekTarget { jumpRun(target) }
    }

    /// **A click on the edge of the first Siri Remote's surface is a direction**, as in the system player: back on the left, forward on the right, by the distances from the settings.
    ///
    /// That remote has no ring. Its whole surface is one button, so tvOS reports every click as the middle button, and the edge paused the film instead of seeking. The later remotes send their ring as direction presses, which `onMoveCommand` already handles; ``ClickRing`` reports an edge only for the first one, so nothing seeks twice. What the direction does is left to the same handlers: on the idle layer it fetches the controls or, once they are there, seeks; on the bar it seeks.
    private func edgeClicked(_ bearing: Int) {
        // After a swipe the thumb often rests on an edge; the click that follows confirms the marker, as in the system player.
        guard !layerOpen, !edgeConfirms else { return }
        AppLog.writeOut("[Spulen] Klick \(bearing < 0 ? "links" : "rechts") (Fokus \(focus.map { "\($0)" } ?? "—"))")
        switch focus {
        case .idle: pressedAtRest(bearing < 0 ? -Double(model.backSeconds) : Double(model.forwardSeconds), pressed: true)
        case .bar:  jump(bearing < 0 ? -Double(model.backSeconds) : Double(model.forwardSeconds), pressed: true)
        default:    break
        }
    }

    /// The meaning of a press that arrives on the rest layer (`PlayerPress`).
    private var restMeaning: PlayerPress {
        .meaning(onBar: false, controlsShown: controlsPresent, openedByThisTouch: swipeOnlyOpened)
    }

    /// **Left or right while the focus is still on the rest layer.** Hidden controls: the press shows them. If they are on
    /// screen and tvOS has only not moved the focus yet, the press seeks by the same rules as on the bar and takes the focus along.
    private func pressedAtRest(_ seconds: Double, pressed: Bool = false) {
        let meaning = restMeaning
        wakeControls()
        if meaning == .act { jump(seconds, pressed: pressed) }
    }

    // MARK: - Hold for 2x

    /// **Holding the middle of the ring on the idle layer runs the film at 2x**, as holding the picture does on iPhone: the same `holdBoost` in the engine, the chosen speed untouched, nothing if it is already 2x or more. The edges of the ring keep scrubbing (`holdBegins`).
    ///
    /// Reads and writes `switchgear`, not `@State`: the ring's callbacks were registered once and linger.
    private func holdMiddleBegins() {
        guard switchgear.holdTask == nil, !switchgear.holdOn else { return }
        switchgear.holdTask = Task {
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled else { return }
            holdStart()
        }
    }

    private func holdMiddleEnds() {
        switchgear.holdTask?.cancel()
        switchgear.holdTask = nil
        holdStop()
    }

    private func holdStart() {
        guard !switchgear.holdOn else { return }
        guard switchgear.holdAllowed, switchgear.running, area?.isPlaying == true else {
            AppLog.writeOut("[Player] Halten: abgelehnt (Ruheebene \(switchgear.holdAllowed) spielt \(switchgear.running))")
            return
        }
        guard area?.holdBoost(true) == true else {
            AppLog.writeOut("[Player] Halten: abgelehnt, Engine")
            return
        }
        switchgear.holdOn = true
        holdShows = true
    }

    private func holdStop() {
        switchgear.holdTask?.cancel()
        switchgear.holdTask = nil
        guard switchgear.holdOn else { return }
        switchgear.holdOn = false
        switchgear.holdEnded = Date()
        holdShows = false
        area?.holdBoost(false)
    }

    // MARK: - Swiping

    /// A finger on the surface sets a marker and the middle button confirms it, as the system player and Infuse do.
    private func swipeStart() {
        guard duration > 0, !layerOpen else { return }
        guard focus == .bar || focus == .idle else { return }
        // **Note before `show()`.** Afterwards `controlsPresent` is true and "was it already there?" can no longer be answered.
        swipeOnlyOpened = !controlsPresent
        swipes = true
        AppLog.writeOut("[Spulen] Wischen beginnt (Steuerung \(controlsPresent ? "da" : "aus"), Bild seit \(imageSince.map { String(format: "%.1f", Date().timeIntervalSince($0)) } ?? "—") s)")
        showItem()
    }

    /// **Dragging slowly means hitting a spot, swiping fast means arriving.**
    ///
    /// A fixed scale suits neither: map the whole file onto the surface and the smallest wobble moves half a minute; map finely and a two-hour film needs a dozen swipes. The finger's speed decides, weighted quadratically so a steady hand keeps the fine step.
    private func swiped(distance: CGFloat, tempo: CGFloat) {
        guard swipes, duration > 0 else { return }
        guard controlsPresent else { showItem(); return }
        // This finger fetched the controls. It may keep them up but not seek; the next swipe is for that.
        guard !swipeOnlyOpened else { showItem(); return }

        seekTask?.cancel()
        seekTask = nil
        rollOut?.cancel()
        // **Scrubbing pauses, as in the system player.** Before, the film kept playing while the bar was somewhere else entirely: picture and sound said one thing, the marker another (Apple's player and Swiftfin both pause). Not in a group; see `holdBegins`.
        if !markSwipe, !inGroup, switchgear.running, let area {
            area.pause()
            runsSet(false)
            ranBeforeScrubbing = true
        }
        markSwipe = true
        markPush(distance: distance, tempo: tempo)
    }

    /// Move the marker by a finger distance. The finger's speed decides, weighted quadratically (see `swiped`).
    private func markPush(distance: CGFloat, tempo: CGFloat) {
        let fine = 0.10
        let coarse = max(duration / 1600, fine)
        let share = min(Double(abs(tempo)) / 3000, 1)
        let tick = fine + (coarse - fine) * share * share
        seekTargetSet((seekTarget ?? position) + Double(distance) * tick)
    }

    /// Also when the click has already disarmed swiping: `swipeEnd` holds back the step commands the same swipe triggered.
    private func swipeFinish(tempo: CGFloat) {
        let rolling = swipes && markSwipe && seekTarget != nil && abs(tempo) > 600
        swipes = false
        swipeEnd = Date()
        swipeOnlyOpened = false
        fadeOutMark += 1
        guard rolling else { return }
        // **After a fast swipe the marker coasts and slows**, as in Apple's player and Swiftfin (x0.78 every 30 ms there). Without it the marker stopped dead under the finger and felt harsh.
        rollOut?.cancel()
        rollOut = Task {
            var v = tempo
            while !Task.isCancelled, abs(v) > 60, seekTarget != nil {
                try? await Task.sleep(for: .milliseconds(30))
                guard !Task.isCancelled, seekTarget != nil else { return }
                markPush(distance: v * 0.03, tempo: v)
                v *= 0.78
            }
        }
    }

    /// The middle button.
    ///
    /// **Two meanings, as in the system player.** If a marker is set, it is confirmed and only then does the seek happen. If none is set, the click pauses or resumes.
    ///
    /// Before, the player seeked by itself once tapping rested for 350 ms. It then walked through the episode in steps instead of staying at one spot until you decided, and because VLC rebuilds the stream on every seek, it audibly stuttered.
    private func click() {
        // An edge of the first Siri Remote is a direction, unless it confirms a marker; see `edgeClicked`. The marker can be gone by now
        // (a hold confirms it on release), and then the click is done: it must not pause the film.
        if clickRing.takeTap(), !edgeConfirms || seekTarget == nil { return }
        if let target = seekTarget {
            jumpRun(target)
        } else {
            haltOrNext()
        }
    }

    /// **A marker must not hide the position permanently.**
    ///
    /// The bar shows time and head at the marker while one is set, with the light stretch to the real position between. It was only confirmed or discarded with the middle button or Menu. Whoever rested a thumb on the surface while paused (swipe, marker at the current position) and then resumed with Play/Pause kept it for the rest of the film: time frozen, head at 4 %, the light stretch growing with the film. VLC and `TimeAssumption` were innocent: against a server that closes idle connections after 25 s, `time` kept advancing without gaps after the pause.
    private func markDiscard(resume: Bool = true) {
        // A hold still running would set the marker again a tenth of a second later; `holdEnds` then has nothing to confirm.
        sampleTask?.cancel()
        sampleTask = nil
        probing = false
        seekTask?.cancel()
        seekTask = nil
        rollOut?.cancel()
        rollOut = nil
        seekTarget = nil
        markSwipe = false
        // Discarded means: back to the old position and carry on as before.
        if resume, ranBeforeScrubbing, let area {
            area.resume()
            runsSet(true)
        }
        ranBeforeScrubbing = false
    }

    /// Set the target, display it, keep the controls up; do not seek.
    private func seekTargetSet(_ raw: Double) {
        guard duration > 0 else { return }
        let target = min(max(raw, 0), duration)
        seekTarget = target
        showItem()
    }

    /// `seeks: false`: the core has already been told to jump there; bar, marker and swipe state follow, the engine is left alone.
    private func jumpRun(_ target: Double, seeks: Bool = true) {
        guard let area else { return }

        let before = leap?.target ?? position
        // **Record before `jumped` whether the previous seek is still in flight.** `jumped` registers the new seek as open; asked afterwards, one was always open: its own. Every seek then waited for itself until the 3 s cap hit: the time stood at the target at once, the picture kept playing and jumped seconds later.
        let previousTarget = leap?.target
        jumped(on: target)
        seekTarget = nil
        // Only a jump that ends a swipe has an aftershock to hold back (below). Set for every jump, the lock swallowed each
        // second of several fast presses on the ring.
        let endsSwipe = markSwipe || swipes
        markSwipe = false
        seekTask?.cancel()
        seekTask = nil
        rollOut?.cancel()
        rollOut = nil
        // **In a group this is a request.** The display is already at the target; the seek happens when the command comes from the server, for everyone.
        if inGroup {
            ranBeforeScrubbing = false
            swipes = false
            if endsSwipe { swipeEnd = Date() }
            gemeinsam.bitJump(on: target)
            return
        }
        // Confirmed: seek and, if it was playing before, resume.
        if ranBeforeScrubbing {
            ranBeforeScrubbing = false
            area.resume()
            runsSet(true)
        }

        // **The finger is still on the surface at the click.**
        //
        // On the remote the middle button is the surface itself: clicking presses it down and it slips a little. That aftershock arrived as `changed`, set a new marker, and the bar stayed in scrubbing state with frozen times until the player was left.
        //
        // A new swipe starts again at `began`; until then it is disarmed.
        swipes = false
        if endsSwipe { swipeEnd = Date() }

        guard seeks else { return }
        // Under one second it is not a seek but a stream rebuild for nothing.
        guard abs(target - before) >= 1 else { return }

        // **Never two seeks on top of each other.**
        //
        // `seek(toSeconds:)` computes the distance from VLC's **own** time. Until the previous seek has landed, that still sits at the old position; the second computed from there and landed too far. VLC then corrected itself: it played, jumped a bit, then played on.
        //
        // **Wait until the previous one has arrived, not sit out a fixed delay.** Measured against VLC's own time, not `sprung`: `jumped` above has already set that to the new target. The cap exists only so a seek that never arrives does not swallow the next.
        if let previousTarget {
            seekTask = Task {
                let cap = Date().addingTimeInterval(3)
                while !Task.isCancelled, Date() < cap,
                      abs(area.positionSeconds - previousTarget) > 2 {
                    try? await Task.sleep(for: .milliseconds(80))
                }
                guard !Task.isCancelled else { return }
                jumped(on: target)
                area.seek(toSeconds: target)
            }
            return
        }

        area.seek(toSeconds: target)
    }

    /// **Every seek:** bar and button stand at the target at once, and the tick hands over to VLC's time as soon as VLC is there.
    private func jumped(on target: Double) {
        var state = PlaybackTick.Snapshot(position: position, duration: duration)
        PlaybackTick.jumped(&state, target: target)
        position = state.position
        leap = state.leap
        // A seek into the outro or to the end: the countdown starts over, as on iPhone.
        layer.jumped()
        if countdownShare != nil { fillClock = FillClock() }
        offeringCatchUp(elapsed: 0)
    }

    /// Align the overlay with the displayed position: with `elapsed: 0` right after a seek, otherwise once per tick.
    @discardableResult
    private func offeringCatchUp(elapsed: Double) -> Bool {
        guard !switches else { return false }
        var new = layer
        // "Skip intro and outro automatically": the offer shows first (underline / card countdown)
        // and acts only when that has run out; closing it cancels the action.
        new.autoSkip = autoSkip
        let autoNext = autoSkip && SectionLogic.automatic(position: position, duration: duration,
                                                          sections: sections,
                                                          hasNextEpisode: next != nil) != nil
        // **The core decides the card** (its offer is the card; the screen only draws it with its layer). The old
        // rule below plays only when the old way plays (`coreOfferFeed` is `nil` then).
        let fed = area?.coreOfferFeed(base: offering, position: position, duration: duration)
        let done = new.tick(offering: fed?.offering ?? offering,
                          cardDue: fed?.cardDue ?? ((model.nextAutomatic || autoNext) && SectionLogic.cardDue(position: position, duration: duration,
                                                                     sections: sections,
                                                                     hasNextEpisode: next != nil,
                                                                     remainingWindow: EpisodeCard.remainingWindow)),
                          // Count only while it could be seen, not under the loading screen.
                          running: OfferingLayer.clocksRun(playing: running && firstImagePresent, menuOpen: menu.isOpen),
                          elapsed: elapsed,
                          countdown: fed?.countdown ?? SectionLogic.countdown(position: position, duration: duration,
                                                               sections: sections,
                                                               remainingWindow: EpisodeCard.remainingWindow),
                          atEnd: EpisodeEnd.atEnd(position: position, duration: duration) && seekTarget == nil)
        // If the skip button fades out by itself (`buttonDuration`), it should go as softly as it came. The tick runs without animation, so animate the visibility change explicitly here.
        if new.display.visible != layer.display.visible {
            withAnimation(Theme.motion(SwiftlyMotion.emphasized)) { layer = new }
        } else {
            layer = new
        }
        fillSet()
        if layer.takeAutoSkip(), area?.coreDecides != true { offeringRun() }
        return done
    }

    private func fillSet() {
        defer {
            #if DEBUG
            LiveRun.fillClockProbe = fillClock
            LiveRun.countdownRunProbe = layer.countdownRun
            #endif
        }
        fillClock.set(share: countdownShare,
                             running: OfferingLayer.clocksRun(playing: running && firstImagePresent, menuOpen: menu.isOpen),
                             length: layer.countdownLength)
    }

    /// Switch to the next episode in the running player instead of jumping back to the overview.
    ///
    /// **The flow lives in the package** (`EpisodeSwitch`), shared with iOS and macOS. This used to lack the latch: a second press started a second switch, leaving two sessions open on the server. Stop and plan ran one after the other instead of side by side, and a failed switch said nothing.
    /// - Parameter ab: start position, from the episode layer the resume position, otherwise the beginning.
    /// Direct play or ceiling, only if played from the server and the account may convert.
    ///
    /// **And not in a group** (as on iOS): the switch reloads the title and reports stop and start bypassing the group.
    private var qualitySelection: QualitySelection? {
        guard model.downloads.file(for: item.id) == nil, model.convertAllowed,
              !groupShow else { return nil }
        return QualitySelection(directPlay: model.alwaysDirectPlay, limit: model.bitratesLimit) { value in
            // The group can join while the layer is open.
            guard !inGroup else { return }
            // **The core decides** (changed? reload at the position, forget the prepared plan); the screen files it.
            if area?.coreDecides == true {
                area?.coreChooseQuality(value)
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
            // A prepared plan for the next episode carries the old choice.
            preparation.forget()
            qualitySwitched = true
            changeInto(item, since: position)
        }
    }

    private func changeInto(_ episode: Item, since: Double = 0, fromCard: Bool = false) {
        guard !switches else { return }
        switches = true
        seasonMenu.close()
        menu.close()
        // From the card: it zooms over the whole picture and covers the switch.
        let zooms = fromCard && !inGroup && episode.id != item.id
        if zooms {
            cardsEpisode = episode
            cardsClock = fillClock
            cardsSwitch = CardsSwitch(episodeID: episode.id)
            AppLog.writeOut("[Karte] Start → \(episode.id)")
            withAnimation(Self.spring(EpisodeCard.zoomOmega)) { cardsZoom = 1 }
            if let beginning = cardsSwitch?.beginning { Task { await cardGuard(beginning) } }
        }
        let swapOff = zooms ? Date().addingTimeInterval(EpisodeCard.swap) : nil
        // **The scrub marker belongs to the old episode.**
        //
        // It shows a position *in this* title; the next episode starts at zero and knows nothing of it. If it stayed, the timeline in the new title kept showing the old time and the button at its spot: the display stood still while the picture played. It used to be cleared only by click, Menu, pause or when the controls hid (`markDiscard`), and hiding rests while paused: whoever paused, swiped, opened the episode list and chose the next episode carried the marker over.
        markDiscard()
        Self.claimAudio()
        let closing = area?.coreClosing(at: position)
        if closing?.counts != false { model.doneWatch(position: position, duration: duration) }
        let alt = (item: item, plan: plan, spot: closing?.seconds ?? position)
        // Already fetched in the last minutes (``EpisodePreparation``)? Then the switch does not wait for the server again.
        let prepared = preparation.take(episode.id)
        switchStart = Date()
        AppLog.writeOut("[Wechsel] Beginn → \(episode.id) · Plan vorbereitet: \(prepared != nil ? "ja" : "nein")")
        Task {
            let result = await episodesSwitch.execute(.init(
                stopNow: { await model.reportStopped(item: alt.item, plan: alt.plan,
                                                     seconds: alt.spot) },
                planOut: {
                    let newPlan: PlaybackPlan?
                    if let prepared { newPlan = prepared }
                    else { newPlan = await model.plan(for: episode.id) }
                    // Swap only once the card covers the picture.
                    if let swapOff, newPlan != nil {
                        let rest = swapOff.timeIntervalSinceNow
                        if rest > 0 { try? await Task.sleep(for: .seconds(rest)) }
                    }
                    return newPlan
                },
                apply: { newPlan in episodeApply(episode, newPlan, since: since) },
                start: { newPlan in await model.reportStart(item: episode, plan: newPlan,
                                                           seconds: since) },
                failed: {
                    hintShow(String(localized: "Nächste Folge konnte nicht geladen werden."))
                    // The core asked for this switch and stopped the old title: it puts it back at its position.
                    area?.coreSwitchFailed()
                    // The old episode keeps playing but the server already knows it as finished. The loop registers it again.
                    startReported = false
                }))
            AppLog.writeOut("[Wechsel] \(result) → \(episode.id)")
            switches = false
            guard result == .switched else {
                if cardsSwitch != nil { cardBack() }
                return
            }
            // After the switch focus would otherwise sit nowhere: the episode list is closed and the bar never had it. From the card the controls stay closed, so focus goes to the rest layer.
            if cardsSwitch == nil { wakeControls() } else { focus = .idle }
            await lookUp(for: episode)
        }
    }

    /// The new episode's first frame is up: the preview image fades out, at the earliest from the swap. Same flow as on iPhone.
    private func cardHandOver() async {
        guard let k = cardsSwitch, let imageSince = k.imageSince else { return }
        let wait = EpisodeCard.fadeOff(imageSince: imageSince) - k.since
        if wait > 0 { try? await Task.sleep(for: .seconds(wait)) }
        withAnimation(Theme.motion(.easeInOut(duration: EpisodeCard.imageFade))) { cardImage = 0 }  // lint-motion: allow EpisodeCard spec (JellyfinKit, shared with Android TV)
        try? await Task.sleep(for: .seconds(EpisodeCard.imageFade))
        guard cardsSwitch?.beginning == k.beginning else { return }
        AppLog.writeOut("[Karte] Ende nach \(Int(k.since * 1000)) ms")
        cardCleanUp()
    }

    private func cardBack() {
        AppLog.writeOut("[Karte] Wechsel gescheitert, zurück")
        cardCleanUp()
        wakeControls()
    }

    /// **Without a first frame the card yields to the loading screen.** While it is zoomed there is neither control nor loading screen, so no way out; if the frame does not come (``Folgenkarte/weicht``), the ordinary loading screen with close takes over. The switch continues underneath.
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

    /// The card at the bottom right stays in the tree as long as there is a next episode, so entering and leaving are springs from the current state.
    @ViewBuilder
    private var cardsLayer: some View {
        if let episode = cardsEpisode ?? next, !inGroup {
            TVEpisodesPane(
                episode: episode,
                imageAddress: model.imageURL(for: episode, maxHeight: 1080)
                    ?? model.landscapeImageURL(for: episode, width: 1920),
                present: episodesCardPresent, zoom: cardsZoom,
                detailsPresent: episodesCardPresent && cardsSwitch == nil,
                image: cardImage,
                fillContent: cardsClock ?? fillClock,
                rest: layer.countdownRest,
                focus: $focus,
                onTap: { cardClick(episode) })
            .animation(episodesCardPresent ? Self.spring(EpisodeCard.appearOmega)
                                        .delay(cardsSwitch == nil ? EpisodeCard.appearLag : 0)
                                     : Self.spring(EpisodeCard.distanceOmega),
                       value: episodesCardPresent)
        }
    }

    /// Adopt the new episode: everything that belonged to the old one goes back.
    /// Track choice at open: same inputs as `wendeLanguagesAn`, but before `play`, so VLC starts with the right track.
    private func trackRequest(_ title: Item, _ plan: PlaybackPlan) -> VLCPlayerView.TrackRequest {
        VLCPlayerView.TrackRequest(audio: model.audioLanguage, subtitle: model.subtitleLanguage,
                                 automatic: model.subtitleAutomatic, source: plan.source,
                                 title: StartTracks.key(for: title, account: model.session?.storageAccount),
                                 ordered: ordered?.itemID == title.id ? ordered?.tracks : nil,
                                 engine: model.engineRequest(for: title.id, plan: plan),
                                 coreStart: .init(item: title, plan: plan, model: model))
    }

    private func episodeApply(_ episode: Item, _ newPlan: PlaybackPlan, since: Double = 0) {
        if let cardsSwitch {
            AppLog.writeOut("[Karte] Tausch nach \(Int(cardsSwitch.since * 1000)) ms")
        }
        // **State first, then the stream.**
        //
        // `item` and `plan` are the running title, not the opened one. If they stay, the loop keeps reporting the old episode to the server, the sheet shows its name and the episode list highlights the wrong row.
        //
        // Delay: the same series keeps it, otherwise zero.
        area?.delayForNewTitle(oldTitle: item.id, oldSeries: item.seriesId,
                                            newTitle: episode.id, addedSeries: episode.seriesId)
        item = episode
        plan = newPlan
        // A limit was chosen but the original plays: either the file already fits or the server does not convert. Say so rather than stay silent.
        if qualitySwitched {
            qualitySwitched = false
            if !model.alwaysDirectPlay, newPlan.method == .directPlay {
                hintShow(String(localized: "Läuft in Originalqualität. Der Server wandelt nichts um."))
            }
        }

        // A new title in the same loop: position, tracks, start report, first frame. `startReported: true` because the switch reports the start.
        var state = PlaybackTick.Snapshot(position: position, duration: duration,
                                         running: running, firstImagePresent: firstImagePresent,
                                         tracksSet: tracksSet,
                                         startReported: startReported)
        PlaybackTick.newTitle(&state, startReported: true)
        position = state.position
        leap = state.leap
        tracksSet = state.tracksSet
        startReported = state.startReported
        firstImagePresent = state.firstImagePresent
        // **Starting mid-episode is a seek**, as on iOS. The display stands at the start position at once and holds it until VLC is there; the loop sets the same after its restart.
        if since > 0 {
            position = since
            leap = PlaybackTick.Jump(target: since)
            startPostSwitch = since
        }
        titleSwitch += 1
        // **The clock starts over.**
        //
        // `TimeAssumption` measures everything against this point. If it stayed at the player's opening, the new episode counted as long since set up from the first tick, while VLC still reported the end of the old one. The display took it over, and advancing jumped again at once, from episode three to five.
        sinceStart = Date()
        // **Nothing points at the old episode any more.**
        next = nil
        groupHasNext = false
        sections = []
        area?.coreForgetLookup()
        chapter = []
        layer.newEpisode()
        hubAdopt()
        startFailed = false
        startAttempt += 1

        // **Here too, or the next episode keeps the level from opening.** Whoever changes it during an episode means the next one as well, and `play` reads the value at setup.
        area?.buffer = model.bufferLevel
        area?.trackRequest = trackRequest(episode, newPlan)
        area?.play(url: newPlan.url, offSeconds: since, container: newPlan.container,
                      subtitle: model.subtitleFiles(newPlan),
                      softwareDecoder: newPlan.softwareDecoder)
    }

    /// Next episode and sections for the running title. A result arriving after the next switch is discarded by `EpisodeSwitch`.
    private func lookUp(for title: Item) async {
        // **No next episode in a group.** Otherwise everyone would advance on their own and the group would drift apart.
        await episodesSwitch.lookUp(fetch: { await model.episodePost(title) },
                                         adopt: { (n: Item?) in groupHasNext = n != nil; next = switchgear.gemeinsam ? nil : n; if !switchgear.gemeinsam { area?.coreAdopt(next: n, sections: nil) } })
        // **The new episode has its own sections.** Otherwise it would carry its predecessor's and the button would appear at its positions.
        await episodesSwitch.lookUp(fetch: { await model.sections(for: title.id) },
                                         adopt: { (g: [JellyfinKit.Segment]) in sections = g; area?.coreAdopt(next: nil, sections: g) })
        // Only now is it settled whether a "Continue" handle may exist.
        hubAdopt()
    }

    /// A short notice at the bottom of the picture that goes by itself.
    private func hintShow(_ text: String) {
        hint = text
        Task {
            try? await Task.sleep(for: .seconds(4))
            if hint == text { hint = nil }
        }
    }

    /// Commands from the Jellyfin dashboard, and later from the iPhone when playback is handed over.
    private func execute(_ command: RemoteCommand) {
        area?.corePresent()
        guard let area else { return }
        if inGroup {
            switch command {
            case .pause:      if switchgear.running { gemeinsam.bitToggle(runningCurrently: true) }
            case .proceed:     if !switchgear.running { gemeinsam.bitToggle(runningCurrently: false) }
            case .toggle: gemeinsam.bitToggle(runningCurrently: switchgear.running)
            case .stop:      leave()
            case let .jumpOn(seconds): gemeinsam.bitJump(on: seconds)
            case .forward:        jump(Double(model.forwardSeconds))
            case .back:    jump(-Double(model.backSeconds))
            case .next, .previous: break
            }
            showItem()
            return
        }
        switch command {
        case .pause:      markDiscard(resume: false); area.pause();  runsSet(false); showItem()
        case .proceed where area.coreGoOn(): pollCoreSwitch()
        case .proceed:     markDiscard(resume: false); resume(); runsSet(true);  showItem()
        case .toggle: haltOrNext("Fernbefehl")
        // **Another device takes over** (notice came shortly before): the picture leaves as a card. Otherwise (dashboard, other app) as usual.
        case .stop:
            if let target = model.handoffTargetTake() { handIn(an: target, area: area) } else { leave() }
        case .forward:        jump(Double(model.forwardSeconds))
        case .back:    jump(-Double(model.backSeconds))
        case let .jumpOn(seconds):
            jumped(on: seconds)
            area.seek(toSeconds: seconds)
            showItem()
        case .next:
            if let episode = next { changeInto(episode) }
        case .previous:
            break
        }
    }


    /// Carries the current state into the bridge to the group and gives it the tick; see ``Gemeinsamspieler`` for why an object and not a closure.
    private func bridgeCatchUp() {
        bridge.area = area
        bridge.titleID = item.id
        bridge.isReady = (area?.startReady ?? false) && firstImagePresent
            && !switches
        bridge.jumpShow = { target in jumped(on: target) }
        bridge.switchTitle = { episode, _, since in changeInto(episode, since: since) }
        gemeinsam.playerTick()
    }

    // MARK: - Observing and reporting

    private func observe() async {
        // The rules live in `PlaybackTick`, shared with the other platforms. Only what the TV does differently stays here.
        var state = PlaybackTick.Snapshot()
        var lastSwitch = titleSwitch
        var beats = 0
        // The core's own hint ("plays in the original quality" after a quality choice), shown once.
        var coreHint: String?
        // "Schaust du noch?" stands until it is answered (`PlaybackTick.asksToGoOn`).
        var question: String?

        var onlyTime = false
        while !Task.isCancelled {
            try? await Task.sleep(for: PlaybackTick.displayTick)
            guard let area else { continue }
            // A closed player reports nothing more (no Start after the Stop).
            guard !area.finallyStopped else { break }
            if switchgear.gemeinsam { bridgeCatchUp() }
            // **The core runs the tick rules** for a title it plays; the old computation below stays for a group,
            // Plex and `-alterWiedergabeweg`.
            // `episodeApply` starts the new title's core in the same step it moves `titleSwitch`, so what is read here is never the old title's.
            let core = switchgear.gemeinsam ? nil : area.coreTransport?.value

            // **In between, only the time**, as on iOS.
            onlyTime.toggle()
            if onlyTime {
                // At the end the core's close is taken at once, not on the next full tick.
                if !switches, core?.phase == .ended { pollCoreSwitch() }
                if !switches, let core {
                    if firstImagePresent || core.leap != nil, position != core.position { position = core.position }
                    if leap?.target != core.leap { leap = core.leap.map { PlaybackTick.Jump(target: $0) } }
                } else if !switches {
                    state.position = position
                    state.leap = leap
                    state.firstImagePresent = firstImagePresent
                    PlaybackTick.timeAdopt(&state, reported: area.positionSeconds,
                                                   atPush: false, sinceStart: sinceStart)
                    position = state.position
                    leap = state.leap
                }
                continue
            }

            // **Arrived means arrived.** Whether VLC is at a seek's target is decided by `PlaybackTick` from `state.sprung`. The latch before it fell after 1.2 or 2 s even when VLC was not there yet, and the bar jumped back.

            if let core { stallAdopt(core) } else { checkStall(area) }

            // Take the view's state: seek, episode switch and pause change it between two ticks.
            state.position = position
            state.leap = leap
            state.duration = duration
            state.running = running
            state.firstImagePresent = firstImagePresent
            state.tracksSet = tracksSet
            state.startReported = startReported
            if titleSwitch != lastSwitch {
                lastSwitch = titleSwitch
                PlaybackTick.newTitle(&state, startReported: true)
                // From the episode layer into the middle of an episode: see `episodeApply`.
                if let since = startPostSwitch {
                    startPostSwitch = nil
                    state.afterChange = false
                    state.position = since
                    state.leap = PlaybackTick.Jump(target: since)
                }
            }

            var job = PlaybackTick.WorkItem()
            if let core, core.hint != coreHint {
                coreHint = core.hint
                if let h = core.hint {
                    if PlaybackTick.asksToGoOn(running: core.running, position: core.position, duration: core.duration) {
                        question = h
                        hint = h
                        wakeControls()
                    } else { hintShow(h) }
                }
            }
            if let asked = question,
               core.map({ !PlaybackTick.asksToGoOn(running: $0.running, position: $0.position, duration: $0.duration) }) ?? true {
                question = nil
                if hint == asked { hint = nil }
            }
            area.coreAsks(question != nil)
            if let core {
                // Read, do not compute: the core adopted the time, decided the jump and the report spacing.
                state.duration = core.duration
                if core.pictureShown, !state.firstImagePresent {
                    state.firstImagePresent = true
                    job.loadingScreenGone = true
                }
                if state.firstImagePresent || core.leap != nil { state.position = core.position }
                if state.leap?.target != core.leap { state.leap = core.leap.map { PlaybackTick.Jump(target: $0) } }
                if state.firstImagePresent { state.running = core.running }
                if !state.tracksSet, state.firstImagePresent, !area.audioTracks.isEmpty {
                    state.tracksSet = true
                    job.tracksApply = true
                }
            } else {
            job = PlaybackTick.compute(
                &state,
                measurement: .init(duration: area.durationSeconds,
                               position: area.positionSeconds,
                               goodPoint: area.goodPoint,
                               showsImage: area.showsImage,
                               seeksToStart: area.seeksToStart,
                               running: area.isPlaying,
                               // **Read the track list only while it is needed.** `PlaybackTick` asks `hasAudioTracks` alone until the tracks are set; afterwards the value is unused. It was read anyway, twice a second for the whole film. `player.audioTracks` rebuilds the list each time, under the lock of the running player: a constant grip on a medium that is playing. The `||` short-circuits it once it carries nothing.
                               hasAudioTracks: tracksSet || !area.audioTracks.isEmpty),
                restoring: false,
                // On a TV there is no finger on a slider.
                atPush: false,
                sinceStart: sinceStart)
            }

            position = state.position
            leap = state.leap
            duration = state.duration
            // **The tick is the aligner.** `PlaybackTick` pulls the state from `area.isPlaying` once a frame is up. Both halves must receive it, or the class drifts against the view and the old bug reappears elsewhere.
            // Not while a command is on its way: the engine still shows the state before it, and the next press would ask for that again.
            // Nor while it cannot confirm one (a jump, missing data): what was pressed stands until it reports.
            if switchgear.intent.settled(at: Self.now), !(engineBusy && switchgear.intent.plays != state.running) {
                runsSet(state.running, asked: false)
            }
            tracksSet = state.tracksSet
            startReported = state.startReported

            // During the mode switch the output is black. Removing the loading screen then would show a dead picture.
            if job.loadingScreenGone {
                StartMeasurement.shared.mark("Ladeschirm weicht")
                if let beginning = switchStart {
                    switchStart = nil
                    AppLog.writeOut("[Wechsel] erstes Bild nach \(Int(Date().timeIntervalSince(beginning) * 1000)) ms")
                }
                withAnimation(Theme.motion(SwiftlyMotion.land)) { firstImagePresent = true } completion: {
                    StartMeasurement.shared.mark("Ladeschirm ausgeblendet")
                }
                // From a handover: the card now zooms over the picture.
                HandoffStage.shared.imagePresent(item.id)
                if let k = cardsSwitch, k.imageSince == nil {
                    cardsSwitch?.imageSince = k.since
                    AppLog.writeOut("[Karte] erstes Bild nach \(Int(k.since * 1000)) ms")
                    Task { await cardHandOver() }
                }
            }
            if job.tracksApply {
                area.wendeLanguagesAn(audio: model.audioLanguage,
                                        subtitle: model.subtitleLanguage,
                                        automatic: model.subtitleAutomatic,
                                        source: plan.source,
                                        title: StartTracks.key(for: item, account: model.session?.storageAccount),
                                        originalLanguage: item.originalLanguage)
            }
            // Stay silent during the switch, as on iOS: otherwise progress for the old episode goes out after the stop.
            //
            // **Detached, not awaited**: this had an `await`, and the timeline stood still while the server did not answer, up to 20 s without network, up to 40 at start.
            if job.startReport, !switches {
                // The position reached, not the target: if the start seek misses, the first report is wrong otherwise.
                model.reportStart(item: item, plan: plan, seconds: position)
            }
            if job.progressReport, !switches {
                model.reportProgress(item: item, plan: plan,
                                     seconds: area.coreClosing(at: position).seconds, paused: !running)
            }

            // **Keep focus while paused.**
            //
            // The detour through settings does exactly this: the sheet closes and `wakeControls` puts focus back on the bar, after which playback works again. Doing it once on toggle was not enough; SwiftUI clears focus afterwards. So while paused and with no sheet open, it is set again on every tick.
            //
            // Only while paused: during playback focus should be free to move to the buttons at the top. And only if it is **nowhere**; on a button it belongs there.
            if !running, !layerOpen, focus == nil, focusReturning == nil {
                focusHome()
            }

            beats += 1
            // The display needs the position only once a second.
            if beats % 2 == 0 {
                hub.stateCatchUp(position: position, running: running, tempo: tempo)
                #if DEBUG
                // Heartbeat for the measurement run (`-measurementRun` of MainView): if the tick stands, lines are missing here.
                if ProcessInfo.processInfo.arguments.contains("-messlauf") {
                    AppLog.writeOut("[Takt] \(String(format: "%.1f", position)) laeuft \(running)")
                }
                if OfflineRun.an {
                    AppLog.writeOut("[Sprungtakt] \(item.id) Anzeige \(String(format: "%.1f", position)) · Angebot \(offering)")
                }
                #endif
            }

            // **Prepare the next episode** while this one still plays, not in a group, which advances by itself. Once per episode; when and over which network is decided by `Prebuffer`.
            if let episode = next, !inGroup, !switches,
               Prebuffer.now(position: position, duration: duration,
                               creditsFrom: sections.first { $0.art == .credits }?.from,
                               networkFavorable: preparation.networkFavorable) {
                preparation.prepare(episode) { await model.plan(for: episode.id, still: true) }
            }


            // **The overlay.** The countdown runs only while the film plays; paused, it holds.
            let cardBefore = episodesCardPresent
            if offeringCatchUp(elapsed: PlaybackTick.tickLength / .seconds(1)),
               area.coreDecides != true, let episode = next {
                AppLog.writeOut("[Karte] Countdown abgelaufen")
                changeInto(episode, fromCard: cardBefore)
            }

            // Continue by itself at the end, only with the card (outro section from the server) and not if it was cancelled. With "Next episode automatically" off there is no card (see `offeringCatchUp`), so nothing advances.
            area.coreKeepOpen(layerOpen || seekTarget != nil || probing || (inGroup && groupHasNext))
            pollCoreSwitch()
            if layer.nextAtEnd, area.coreDecides != true, let episode = next, !switches,
               // Only once the new episode is really up. Otherwise the old one's time still counts, and that is naturally at the end.
               firstImagePresent,
               EpisodeEnd.advance(position: position, duration: duration,
                                         sinceOpen: Date().timeIntervalSince(sinceStart),
                                         cardCounts: layer.cardCounts) {
                AppLog.writeOut("[Wechsel] Dateiende ohne Karte")
                changeInto(episode)
            }
        }
    }

    /// **Takes the audio exclusively** (`.playback` without `.mixWithOthers`): playing a title interrupts whatever another app (a streaming app's trailer, say) still plays, and the system does not hand the sound back to it in the middle of an episode. Set at open and again for every episode, because the previous switch may have left the session in another state. Only the category is set here; VLC activates the session itself before it plays.
    private static func claimAudio() {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .moviePlayback, options: [])
            AppLog.writeOut("[Ton] Sitzung exklusiv (\(session.category.rawValue), mischen=\(session.categoryOptions.contains(.mixWithOthers)))")
        } catch {
            AppLog.writeOut("[Ton] Sitzung nicht setzbar: \(error.localizedDescription)")
        }
    }
}

// MARK: - Timeline

/// Time at the left, remaining time at the right, the bar between: the layout of the iPhone version.
///
/// It is the only focusable piece in the lower area, and left/right seek on it. A slider that has to be focused first would be one step too many on the remote.
///
/// **Paused: only the line; while scrubbing a handle in accent color**, the only place in the player where the accent color appears. Above it the preview image from Jellyfin's trickplay with the target time; without trickplay just the time.
struct TimeBar: View {
    /// Where the film really is.
    let position: Double
    let duration: Double
    /// The target while a marker is set, when swiping and tapping fast. `nil` means the bar shows the position, not an intention.
    let mark: Double?
    /// From the settings, not hardwired; the same values the remote control uses.
    let back: Double
    let forward: Double
    let jump: (Double) -> Void
    let wake: () -> Void
    /// The middle button: confirms a marker, otherwise pause/resume.
    let click: () -> Void
    /// While paused, the pause icon sits before the time.
    var running = true
    /// The trickplay image for the position, or `nil`.
    var preview: (Double) -> CGImage? = { _ in nil }
    var hasTrickplay = false
    /// **Section boundaries in seconds: notches on the bar.**
    ///
    /// The player loads them anyway, for the skip card and the countdown; the bar knew nothing of them. A bar with notches shows at a glance how the film is built: where the intro ends and the outro begins. Same addition as on iPhone.
    var sectionLimits: [Double] = []
    /// **Chapters divide the bar into pieces.** While scrubbing, the one containing the target is raised, and its name appears above the preview. Same addition as on iPhone.
    var chapter: [Chapter] = []
    /// Buffered up to this second, drawn as a lighter stretch behind the played part. `nil`: not known (VLC reports no amount); only the shoot path sets it.
    var buffered: Double? = nil
    /// The timeline holds remote focus: the bar grows and brightens like the scrubber of Apple TV+, so the focus is visible.
    var focused = false

    private var seeks: Bool { mark != nil }
    /// Scrubbing or focused: the raised bar.
    private var lifted: Bool { seeks || focused }

    /// The smallest piece in points; the gap is the notch (four points, at three meters double the iPhone's).
    private static let minWidth: CGFloat = 16

    private func pieces(width: CGFloat) -> [ChapterBar.Piece] {
        ChapterBar.pieces(limits: ChapterBar.limits(chapter, duration: duration), duration: duration,
                              width: Double(width), minWidth: Double(Self.minWidth))
    }

    /// The boundaries as fractions, without those at the two edges: a notch right at the edge reads as fraying.
    private func notches() -> [Double] {
        guard duration > 0 else { return [] }
        return sectionLimits.map { $0 / duration }.filter { $0 > 0.01 && $0 < 0.99 }
    }
    /// Where the handle points: the target, otherwise the position.
    private var shown: Double { mark ?? position }

    private func share(_ seconds: Double) -> Double {
        guard duration > 0 else { return 0 }
        return min(max(seconds / duration, 0), 1)
    }

    var body: some View {
        // Only the drawing is the shared player part (`.tv` device, `.remote` scrubber); the remote's input stays here.
        SwiftlyPlayerTimeRow(
            device: .tv, elapsed: PlayTime.text(position), held: seeks, share: share(shown),
            previewImage: seeks ? preview(shown) : nil, hasTrickplay: hasTrickplay,
            chapterName: ChapterBar.chapter(at: shown, in: chapter)?.name ?? "",
            previewTime: PlayTime.text(shown),
            // **Paused shows here**, beside the bar, not in the middle of the picture where it lay over the technical badge. Only the pause icon: whoever plays needs no sign for it.
            sign: AnyView(Image(icon: "pause.fill")), signShown: !running,
            elapsedReserve: widest, remainingReserve: asEnd ? widestEnd : "\u{2212}" + widest,
            remaining: { remainingTime },
            scrubber: {
                SwiftlyPlayerScrubber(
                    position: .constant(position), duration: duration,
                    notches: notches().map { CGFloat($0) }, hitTop: 0,
                    label: Text("Abspielstelle"), spokenValue: "",
                    pieces: { width in pieces(width: width).map { SwiftlyPlayerPiece(from: $0.from, until: $0.until) } },
                    snap: { _, _ in nil }, onActive: { _ in },
                    interaction: .remote, device: .tv,
                    remote: SwiftlyRemoteState(marker: mark, buffered: buffered, focused: focused))
            })
        .appParts()
        .frame(height: PlayerMetric.bar)
        .foregroundStyle(Theme.fontQuiet)
        .focusable()
        // The middle button lands on the focused view.
        .onTapGesture { click() }
        .onMoveCommand { bearing in
            switch bearing {
            case .left:  jump(-back)
            case .right: jump(forward)
            default:     wake()
            }
        }
    }

    /// **Remaining time or end**, as on iPhone: "-12:34" or "Ends at 22:41", same place, same type.
    /// The choice is the shared setting Endzeit im Player (off by default), not a remote gesture.
    @AppStorage(PlayerEndTime.key) private var asEnd = PlayerEndTime.standard

    /// The room of the elapsed time: the title's own length, digits as 8. It is the longest text there is, so the bar's
    /// ends stand still from the first second to the last.
    private var widest: String { Self.widest(PlayTime.text(duration)) }
    private var widestEnd: String {
        let noon = Calendar.current.date(bySettingHour: 22, minute: 58, second: 0, of: Date()) ?? Date()
        return Self.widest(String(localized: "Endet um \(AppClock.text(noon))"))
    }
    private static func widest(_ text: String) -> String { String(text.map { $0.isNumber ? "8" : $0 }) }

    private var remainingTime: some View {
        let rest = max(duration - position, 0)
        return Group {
            if asEnd {
                Text("Endet um \(AppClock.text(Date().addingTimeInterval(rest)))")
            } else {
                Text(verbatim: "−" + PlayTime.text(rest))
            }
        }
        .lineLimit(1)
    }
}

/// **The skip pill:** dark surface with white text at rest, white capsule with dark text when focused, like the icon buttons.
///
/// Design: h72, 36 pt inset, capsule, 28 / 600, no growth on focus, a 6 pt underline at the bottom showing the countdown.
struct PillsStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    /// Share of the underline (countdown), `nil` without.
    var underline: Double? = nil
    /// Drawn as focused although focus is elsewhere (the click on the picture means this button).
    var lit = false

    func makeBody(configuration: Configuration) -> some View {
        ContentBody(configuration: configuration, underline: underline, lit: lit)
    }

    private struct ContentBody: View {
        let configuration: ButtonStyleConfiguration
        let underline: Double?
        let lit: Bool
        @Environment(\.isFocused) private var isFocused
        private var focus: Bool { isFocused || lit }

        var body: some View {
            configuration.label
                .font(.app(size: SwiftlyPending.tvSkipLabel.size, weight: .semibold))
                // **Focus = the surface turns white**, as with the icon buttons (`IconButtonStyle`).
                .foregroundStyle(focus ? Theme.reason : Theme.font)
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.groupTop)
                .frame(height: 72)
                .background {
                    ZStack(alignment: .bottomLeading) {
                        Capsule().fill(focus ? Theme.focusWhite : Color.black.opacity(0.55))
                        if let underline {
                            GeometryReader { g in
                                Rectangle()
                                    .fill(Color(red: 16 / 255, green: 16 / 255, blue: 16 / 255).opacity(0.35))  // lint-components: allow tv colour without token pending (Design)
                                    .frame(width: g.size.width * underline, height: 6)
                                    .frame(maxHeight: .infinity, alignment: .bottom)
                            }
                        }
                    }
                    .clipShape(Capsule())
                }
                .scaleEffect(configuration.isPressed ? 0.97 : (focus ? Theme.focusPillMagnifier : 1), anchor: .trailing)
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}

/// **The subtitles make room for the controls** (as on iPhone, iPad and Mac): tells the engine where the bar starts while the
/// controls show, and that they are gone when they hide. The engine raises text and picture subtitles alike. `moved` is for a
/// surface whose engine is not its own (Live TV): it passes the change on.
struct SubtitleLiftWatch: View {
    let area: VLCPlayerView?
    let controlsShown: Bool
    let barTop: CGFloat?
    var moved: (Spring?) -> Void = { _ in }

    var body: some View {
        Color.clear
            .allowsHitTesting(false)
            .onChange(of: controlsShown, initial: true) { _, _ in lift(spring) }
            .onChange(of: barTop) { _, _ in lift(nil) }
            .onChange(of: area.map(ObjectIdentifier.init)) { _, _ in lift(nil) }
    }

    /// The controls' own fade as a spring, so both move as one; none with reduced motion.
    private var spring: Spring? {
        guard !Theme.motionReduced else { return nil }
        let token = SwiftlyMotion.token(for: .controlsFade)
        return Spring(response: token.response, dampingRatio: token.damping)
    }

    private func lift(_ spring: Spring?) {
        guard let area else { return }
        let top = controlsShown ? barTop.map { area.convert(CGPoint(x: 0, y: $0), from: nil).y } : nil
        area.setSubtitleLift(controlsTop: top, spacing: PlayerMetric.overBar, spring: spring)
        moved(spring)
    }
}

// MARK: - Drawing surface

/// Hosts VLC's video surface in SwiftUI.
///
/// Without `dismantleUIView` the watchdog timer of the torn-down view runs forever, the same trap as on iPhone. `stop()` in `onDisappear` cannot be relied on: it hits the view the state points to, not necessarily every one SwiftUI created.
struct VideoSurface: UIViewRepresentable {
    let url: URL
    let startAt: Double
    let container: String?
    /// **Before `play`, not after.** The level goes to libvlc as a start option; set afterwards it only applies at the next open.
    let buffer: BufferLevel
    /// External subtitles, also before `play`.
    var subtitle: [SubtitleFile] = []
    /// Open with the software decoder at once; ``PlaybackPlan/softwareDekoder``.
    var softwareDecoder = false
    /// The wanted tracks, also before `play`.
    var tracks: VLCPlayerView.TrackRequest?
    /// Where in the title the delivered stream begins; see `PlaybackPlan`.
    let created: (VLCPlayerView) -> Void

    func makeUIView(context: Context) -> VLCPlayerView {
        let view = VLCPlayerView()
        view.buffer = buffer
        view.trackRequest = tracks
        view.play(url: url, offSeconds: startAt, container: container, subtitle: subtitle,
                  softwareDecoder: softwareDecoder)
        DispatchQueue.main.async { created(view) }
        return view
    }

    func updateUIView(_ view: VLCPlayerView, context: Context) {}

    static func dismantleUIView(_ view: VLCPlayerView, coordinator: ()) {
        MainActor.assumeIsolated { view.stop() }
    }
}


/// The player's switch, as a class.
///
/// Everything a lingering callback must **read** belongs here. `@State` in a view is copied when captured; a class is read by reference and is therefore always current.
@MainActor
final class Switchgear {
    /// The Play/Pause key's presses; against their second delivery via the playback center.
    var presses = PlayKeyPresses()
    /// **What was last intended.** Toggling follows it; the engine's report (`running`) comes only afterwards.
    var intent = PlayIntent()

    /// **Whether it is playing now, as the viewer sees it.**
    ///
    /// This used to exist only as `@State` in the view, and `haltOrNext` asked `area.isPlaying` instead. The comment above it already said the right thing ("follow `laeuft`, not VLC"), but the code did the opposite.
    ///
    /// The consequence: `isPlaying` lags the command; whoever asks then chooses the direction from a state that no longer exists and toggles back what was just toggled. If VLC is rebuilding its video output, the lag lasts seconds instead of milliseconds, and then it diverges for good.
    ///
    /// Here and not in the view, because the remote reads from retained callbacks. See the explanation at the top of this class.
    var running = true
    /// The player belongs to a group (watching together); see `PlayerScreen.inGroup`.
    var gemeinsam = false
    /// The idle layer is the click target (no controls, menu or offer card): only then a held middle press starts the 2x hold.
    var holdAllowed = false
    /// The 2x hold runs; `holdEnded` when it stopped last, `holdTask` the wait before it starts.
    var holdOn = false
    var holdEnded = Date.distantPast
    var holdTask: Task<Void, Never>?
    /// **The click that comes with the release of a hold is not a click.** It arrives before or after the ring's release, so a running hold and the half second after it both swallow it.
    var holdSwallowsClick: Bool { holdOn || Date().timeIntervalSince(holdEnded) < 0.5 }
}

/// The remote's swipe surface.
///
/// **Why UIKit.** SwiftUI reports only `onMoveCommand` from the trackpad: one step per swipe, without distance or speed. Seeking needs the finger movement itself, which tvOS releases only through a `UIPanGestureRecognizer` with indirect touches.
///
/// **Why on the window.** Indirect touches have no location on the picture; tvOS delivers them to the focused view and lets them travel up the chain. A layer in the ZStack is a sibling of the bar, not its ancestor, so nothing would ever arrive there. The window is the only point where both meet. The player fills it entirely, and `dismantleUIView` removes the recognizer on teardown.
struct SwipeField: UIViewRepresentable {
    let begins: () -> Void
    /// Distance since the last call and the speed, both in points.
    let moved: (CGFloat, CGFloat) -> Void
    let ends: (CGFloat) -> Void

    func makeUIView(context: Context) -> Carrier {
        let carrier = Carrier()
        carrier.isUserInteractionEnabled = false
        let recognizer = UIPanGestureRecognizer(
            target: context.coordinator,
            action: #selector(Reporter.swiped(_:)))
        recognizer.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirect.rawValue)]
        // Focus must keep moving: the same swipe moves it too, and a recognizer that swallows the touch cripples the controls.
        recognizer.cancelsTouchesInView = false
        recognizer.delaysTouchesBegan = false
        recognizer.delegate = context.coordinator
        carrier.recognizer = recognizer
        return carrier
    }

    func updateUIView(_ carrier: Carrier, context: Context) {
        context.coordinator.parent = self
    }

    static func dismantleUIView(_ carrier: Carrier, coordinator: Reporter) {
        guard let recognizer = carrier.recognizer else { return }
        recognizer.view?.removeGestureRecognizer(recognizer)
    }

    func makeCoordinator() -> Reporter { Reporter(self) }

    /// Attaches the recognizer to the window as soon as there is one.
    final class Carrier: UIView {
        var recognizer: UIPanGestureRecognizer?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard let recognizer else { return }
            recognizer.view?.removeGestureRecognizer(recognizer)
            window?.addGestureRecognizer(recognizer)
        }
    }

    final class Reporter: NSObject, UIGestureRecognizerDelegate {
        var parent: SwipeField
        private var last: CGFloat = 0
        /// Only a clearly horizontal swipe is seeking.
        private var active = false

        init(_ parent: SwipeField) { self.parent = parent }

        /// **Only horizontal seeks.** Before, any touch sufficed: whoever swiped up to reach "Next episode" or settings got the scrub marker. Now seeking starts only after 40 points that go at least twice as far sideways as up or down. Everything else is left to focus.
        @objc func swiped(_ recognizer: UIPanGestureRecognizer) {
            let t = recognizer.translation(in: nil)
            switch recognizer.state {
            case .began:
                active = false
                last = 0
            case .changed:
                if !active {
                    guard abs(t.x) > 40, abs(t.x) > abs(t.y) * 2 else { return }
                    active = true
                    last = t.x
                    parent.begins()
                    return
                }
                let distance = t.x - last
                last = t.x
                parent.moved(distance, recognizer.velocity(in: nil).x)
            case .ended:
                if active { parent.ends(recognizer.velocity(in: nil).x) }
                active = false
            case .cancelled, .failed:
                if active { parent.ends(0) }
                active = false
            default:
                break
            }
        }

        // Alongside the focus system, not instead of it.
        func gestureRecognizer(_ recognizer: UIGestureRecognizer,
                               shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            true
        }
    }
}

/// Reads the Siri Remote's click ring directly, on press **and** release.
///
/// SwiftUI's `onMoveCommand` reports single steps only; whether someone is holding it does not learn. GameController delivers the press with its location on the surface: far left, far right, or middle (which stays with focus).
@MainActor
final class ClickRing {
    private var begins: ((Int) -> Void)?
    /// Called on release with the edge of a first-generation remote's press.
    private var ends: ((Int?) -> Void)?
    /// The middle of the ring pressed and released (hold for 2x); the edges above are unaffected.
    private var middleBegins: (() -> Void)?
    private var middleEnds: (() -> Void)?
    private var observer: NSObjectProtocol?
    private var held = false
    private var middleHeld = false
    /// **The edge of the last press on a first-generation Siri Remote.**
    ///
    /// Its surface is one button, so the click also arrives as the middle button on the focused view; the view's tap handler asks `takeTap` whether it was an edge and stays out of the way.
    private var edgeClick = EdgeClick()
    /// The edge under the finger right now: -1 left, 1 right, `nil` in the middle or on any other remote.
    var heldEdge: Int? { edgeClick.held }
    /// Whether the tap that just arrived is the second report of an edge press.
    func takeTap() -> Bool { edgeClick.takeTap(at: Date()) }

    func observe(begins: @escaping (Int) -> Void, ends: @escaping (Int?) -> Void,
                 middleBegins: (() -> Void)? = nil, middleEnds: (() -> Void)? = nil) {
        self.begins = begins
        self.ends = ends
        self.middleBegins = middleBegins
        self.middleEnds = middleEnds
        allSetUp()
        observer = NotificationCenter.default.addObserver(
            forName: .GCControllerDidConnect, object: nil, queue: .main
        ) { [weak self] _ in
            // Do not pass the device from the notification; that crosses the actor boundary. Just set all up again; it is cheap and idempotent.
            MainActor.assumeIsolated { self?.allSetUp() }
        }
    }

    /// `last` false: the ring belongs to the next player already.
    func resolve(last: Bool) {
        if let observer { NotificationCenter.default.removeObserver(observer) }
        observer = nil
        for c in GCController.controllers() where last {
            c.microGamepad?.buttonA.pressedChangedHandler = nil
            c.microGamepad?.reportsAbsoluteDpadValues = false
        }
        begins = nil
        ends = nil
        middleBegins = nil
        middleEnds = nil
        middleHeld = false
        edgeClick = EdgeClick()
    }

    private func allSetUp() {
        GCController.controllers().forEach(setUp)
    }

    private func setUp(_ c: GCController) {
        guard let pad = c.microGamepad else { return }
        pad.reportsAbsoluteDpadValues = true
        // Only the first remote has no ring; the later ones and the Control Center remote send edges as direction presses.
        let firstGeneration = c.productCategory == GCProductCategorySiriRemote1stGen
        AppLog.writeOut("[Spulen] Fernbedienung: \(c.productCategory)")
        // **Right here, not one turn later.** GameController calls on its `handlerQueue`, which is the main queue, the same guarantee as for the observer above. `DispatchQueue.main.async` pushed every press back by a turn and bypassed the check on which actor it arrives.
        pad.buttonA.pressedChangedHandler = { [weak self, weak pad] _, _, pressed in
            MainActor.assumeIsolated {
                let x = pad?.dpad.xAxis.value ?? 0
                self?.pressed(x: x, an: pressed, firstGeneration: firstGeneration)
            }
        }
    }

    private func pressed(x: Float, an: Bool, firstGeneration: Bool) {
        if an {
            let bearing = abs(x) > 0.5 ? (x < 0 ? -1 : 1) : nil
            edgeClick.pressed(firstGeneration ? bearing : nil)
            guard let bearing else {
                middleHeld = true
                middleBegins?()
                return
            }
            held = true
            begins?(bearing)
        } else {
            let edge = edgeClick.released(at: Date())
            if held {
                held = false
                ends?(edge)
            }
            if middleHeld {
                middleHeld = false
                middleEnds?()
            }
        }
    }
}


/// Dark green radial placeholder for the video on the shoot path (`-ohneBild`); the design's `playerBack` (ellipse 1200 x 700 at 1100 / 420, #4a5a3a to #141a10 at 75 %).
struct ShootBackdrop: View {
    var body: some View {
        ZStack {
            Color(red: 0x14 / 255, green: 0x1a / 255, blue: 0x10 / 255)  // lint-components: allow tv colour without token pending (Design)
            RadialGradient(colors: [Color(red: 0x4a / 255, green: 0x5a / 255, blue: 0x3a / 255),  // lint-components: allow tv colour without token pending (Design)
                                    Color(red: 0x14 / 255, green: 0x1a / 255, blue: 0x10 / 255)],  // lint-components: allow tv colour without token pending (Design)
                           center: .center, startRadius: 0, endRadius: 900)
                .frame(width: 1800, height: 1800)
                // A circle squeezed to the ellipse 1200 x 700.
                .scaleEffect(x: 1, y: 700.0 / 1200.0)
                .position(x: 1100, y: 420)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .clipped()
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }
}

/// The player's scrim while its controls show (film and live player): the design's one gradient over the whole picture,
/// .65 black at the top, clear from 32 % to 62 %, .8 black at the bottom. Pure black: `Theme.reason` lifted dark scenes in HDR.
struct PlayerScrim: View {
    var body: some View {
        LinearGradient(stops: [.init(color: .black.opacity(0.65), location: 0),
                               .init(color: .clear, location: 0.32),
                               .init(color: .clear, location: 0.62),
                               .init(color: .black.opacity(0.8), location: 1)],
                       startPoint: .top, endPoint: .bottom)
            .ignoresSafeArea()
            .allowsHitTesting(false)
    }
}
