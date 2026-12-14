import SwiftUI

private typealias Tok = SwiftlyDesignTokens.Touch

/// **The Wiedergabe sheet and its stage** (the whole moving picture between mini player and open sheet).
///
/// Only the cover flies. Title, artist, seek bar, transport and actions live in the sheet content and come in
/// by the path (0.5 → 0.97); the card draws the mini player's pixels on the first stretch of the way
/// (`SheetPillRest`). From path 0.7 the top turns black (status bar and island), and it is gone again after the
/// first 30 % of a close. Everything is placed from one `SheetFlight`, frame by frame, by animatable
/// modifiers (`SheetFlight.swift`); the state and every transition live in `SheetState`.
///
/// Reduced Motion: no travel, the sheet stands at its place and cross-fades over the mini player.
///
/// Scope: Wiedergabe only (A3, A4). Lyrics and queue (`head`) come in phase B. A new song slides the cover in as a
/// carousel and cross-fades title and artist (`SongChange.swift`); the ground carries grain (`GrainOverlay.swift`).
struct NowPlayingSheet: View {
    let sheet: SheetState
    let now: NowPlayingSource
    let geo: SheetGeometry

    /// Reads nothing that changes while the sheet moves: not the share, not the offset, not the position. The layers
    /// below read what they need themselves, so a touch event or a tick of the clock re-runs only the small view
    /// that shows it (`SheetLayers` for the flight, `SeekRow` for the position).
    var body: some View {
        let _ = SheetProbe.body("NowPlayingSheet")
        SheetLayers(sheet: sheet, now: now, geo: geo)
            .modifier(SheetStage(sheet: sheet))
    }
}

/// The stage as a whole: on or off, hit testing and the named accessibility container. Reads the phase and the stage
/// only (they change a few times per gesture), the share only under Reduced Motion.
private struct SheetStage: ViewModifier {
    let sheet: SheetState

    func body(content: Content) -> some View {
        let _ = SheetProbe.body("SheetStage")
        // Hard: the stage is on or off. Under Reduced Motion it cross-fades with the share.
        let visible: CGFloat = Theme.motionReduced ? sheet.share : (sheet.stage ? 1 : 0)
        content
            .modifier(SheetFade(visible: visible))
            .allowsHitTesting(sheet.stage)
            // One named container, so a check can tell the sheet's controls from same-named ones on the page below.
            .accessibilityElement(children: .contain)
            .accessibilityIdentifier("wiedergabe")
            .accessibilityHidden(sheet.phase != .open)
    }
}

/// **The layers of the flight**: the only body that follows every touch event (share, offset, head). Everything it
/// builds below is either an animatable modifier (the spring runs there) or a view whose inputs do not change per event.
private struct SheetLayers: View {
    let sheet: SheetState
    let now: NowPlayingSource
    let geo: SheetGeometry

    @State private var dragAnchor: CGFloat?
    @State private var holding = false

    /// Black above the sheet shows from this share of the way.
    private static let blackFrom: CGFloat = 0.7
    private static let blackBelow: CGFloat = 18   // token-lint: allow old app: the black runs out behind the corners

    var body: some View {
        let reduced = Theme.motionReduced
        let _ = now.washRevision   // the blurred cover arrives off the main thread; this re-reads it
        let p = sheet.share
        let flight = SheetFlight(share: reduced ? 1 : p, head: sheet.head, offset: sheet.offset,
                                 top: geo.full.minY, travel: geo.travel)
        // "Behind": the page disappears behind near-black as the sheet grows; hanging at the finger it returns.
        let behind = (reduced ? 1 : p) * max(0, 1 - max(sheet.offset, 0) / 400)

        ZStack(alignment: .topLeading) {
            Theme.reason
                .opacity(behind)
                .allowsHitTesting(false)

            // Pure black above the sheet: the clock and the island stand on black.
            LinearGradient(stops: [.init(color: .black, location: 0),                // token-lint: allow status bar black
                                   .init(color: .black, location: geo.full.minY / (geo.full.minY + Self.blackBelow)),
                                   .init(color: .black.opacity(0), location: 1)],   // token-lint: allow status bar black
                           startPoint: .top, endPoint: .bottom)
                .frame(height: geo.full.minY + Self.blackBelow)
                .modifier(SheetPathOpacity(flight: flight, from: Self.blackFrom, to: 1))
                .allowsHitTesting(false)
                .accessibilityHidden(true)

            Color.clear
                .modifier(SheetCardLayout(flight: flight, geo: geo,
                                          ground: GroundValue(id: now.id, tints: now.tints, wash: CoverWash.cached(for: now.cover)),
                                          now: now, stage: sheet.stage, presence: sheet.presence))
                .allowsHitTesting(false)
                .accessibilityHidden(true)

            if !SheetCut.on("content") {
                SheetContent(sheet: sheet, now: now, geo: geo, dragAnchor: $dragAnchor)
                    .modifier(SheetContentLayer(flight: flight, geo: geo))
                    .allowsHitTesting(sheet.contentLive)
            }

            MiniFace(now: now)
                .modifier(SheetPillRest(flight: flight, geo: geo))
                .allowsHitTesting(false)
                .accessibilityHidden(true)

            Color.clear
                .modifier(SheetCoverFlight(flight: flight, geo: geo, song: now.coverValue, step: now.step, playing: now.isPlaying))
                .allowsHitTesting(false)
                .accessibilityHidden(true)

            // Catches the running spring: only where the card is, only while a spring runs.
            if sheet.catchable {
                Color.clear
                    .modifier(SheetCatchArea(flight: flight, geo: geo))
                    .gesture(catching)
                    .accessibilityHidden(true)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// The finger lands on the card while it moves: it stays where it is shown and hangs on the finger; on
    /// release it takes the finger's velocity, and a tap opens.
    private var catching: some Gesture {
        DragGesture(minimumDistance: 0, coordinateSpace: .global)
            .onChanged { value in
                if !holding {
                    holding = true
                    sheet.send(.holdBegin)
                }
                sheet.send(.hold(down: value.translation.height))
            }
            .onEnded { value in
                holding = false
                let t = value.translation
                let tap = t.width * t.width + t.height * t.height < SheetPhysics.tapSlop * SheetPhysics.tapSlop
                sheet.send(.holdEnd(velocity: value.velocity.height, tap: tap))
            }
    }
}

/// The sheet's own content, laid out for the open sheet; the cover is not part of it (it flies).
///
/// Layout like Apple Music and Spotify (`SheetRows`): the grabber row, the cover as wide as the column, the info row
/// (title 20/600 + artist 17, favourite and more as 44 pt targets), the seek bar (the Player's `TimeSlider`, the times
/// 12 pt closer), the transport (shuffle 22, previous 28, play 40, next 28, repeat 22) and, just above the home
/// indicator, the action row (lyrics, AirPlay, queue as 22 pt icons, 32 pt in from the column). The page uses the
/// full height; spare height spreads over the gaps, and on a short phone the cover shrinks first.
/// Growth cap for the fixed-height rows of the Wiedergabe (info, times, device name): the largest size whose lines still fit.
let playerTextCap = DynamicTypeSize.xxxLarge

private struct SheetContent: View {
    let sheet: SheetState
    let now: NowPlayingSource
    let geo: SheetGeometry
    @Binding var dragAnchor: CGFloat?
    /// The "…" menu (sleep timer).
    @State private var more = PageMenuState()

    private static let grabberWidth: CGFloat = 36   // token-lint: allow grabber, no token yet
    private static let grabberHeight: CGFloat = 5   // token-lint: allow grabber, no token yet
    private static let grabberTop: CGFloat = 8      // token-lint: allow grabber 22 pt above the cover (draft 7), no token yet
    private static let actionsInset: CGFloat = 32   // token-lint: allow draft 7 action row inset, no token yet
    private static let paneGap: CGFloat = 8     // token-lint: allow head row to pane, no token yet
    private static let paneRise: CGFloat = 24    // token-lint: allow old app pane rise, no token yet
    private static let titleFont = Font.appScaled(size: 20, weight: .semibold, relativeTo: .title3)   // token-lint: allow draft 7 Wiedergabe title
    private static let artistFont = Font.appScaled(size: 17, relativeTo: .body)                     // token-lint: allow draft 7 Wiedergabe artist
    private static let deviceFont = Font.appScaled(size: 15, weight: .semibold, relativeTo: .subheadline)   // token-lint: allow draft 9 device name

    var body: some View {
        let _ = SheetProbe.body("SheetContent")
        ZStack(alignment: .topLeading) {
            base
            // The head: title row and pane (lyrics, queue) come in as the cover shrinks into the row.
            // Landscape has no head row: the cover stays left and the info row stays on the right.
            if !geo.landscape {
                HeadRow(sheet: sheet, now: now, geo: geo)
                    .modifier(HeadFade(head: sheet.head, toward: true, from: 0.3, to: 0.9))
                        .offset(y: geo.headCover.minY - geo.full.minY)
                    .contentShape(Rectangle())
                    .gesture(closing, isEnabled: !sheet.pinnedOpen)
                    .allowsHitTesting(sheet.pane != .player)
                    .accessibilityHidden(sheet.pane == .player)
            }
            PaneHost(sheet: sheet, now: now)
                .modifier(HeadFade(head: sheet.head, toward: true, from: 0.3, to: 1, rise: Self.paneRise))
                    .frame(width: geo.wide ? geo.column.width : geo.full.width, height: paneHeight)
                    .frame(width: geo.full.width, alignment: geo.landscape ? .leading : .center)
                    .padding(.leading, geo.landscape ? geo.column.minX : 0)
                .offset(y: paneTop)
                .allowsHitTesting(sheet.pane != .player)
        }
        .frame(width: geo.full.width, height: geo.full.height, alignment: .topLeading)
        .playerMoreMenu(more, now: now)
        #if DEBUG
        .onChange(of: ProofSteps.shared.step) { _, step in
            // Proof run (`-MusicProofSongsUI`): the "…" menu, then its sleep level.
            if step == "player-menu" || step == "sleep-level" {
                if !more.isOpen { more.navigator.reset(); more.open() }
                if step == "sleep-level" { more.navigator.push("sleep") }
            } else if more.isOpen { more.close() }
        }
        #endif
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape) { sheet.send(.close(velocity: 0)) }
    }

    /// Under the head row, over the seek bar's top.
    private var paneTop: CGFloat {
        geo.landscape ? geo.rows.infoTop + SheetGeometry.infoHeight + Self.paneGap
            : geo.headCover.minY - geo.full.minY + SheetGeometry.headCoverSide + Self.paneGap
    }
    private var paneHeight: CGFloat {
        max(geo.full.height - geo.paneBottomInset - paneTop, 0)
    }

    /// The Wiedergabe itself (cover area, info, seek bar, transport, actions, grabber) and its closing drag.
    private var base: some View {
        ZStack(alignment: .topLeading) {
            // Every row stands at its own top (`SheetRows`), so the free height sits in the gaps, not at the top.
            ZStack(alignment: .topLeading) {
                row(info.modifier(HeadFade(head: geo.landscape ? 0 : sheet.head, toward: false, from: 0, to: 0.5))
                        .allowsHitTesting(geo.landscape || sheet.pane == .player),
                    top: geo.rows.infoTop, height: SheetGeometry.infoHeight)
                row(SeekRow(sheet: sheet, now: now), top: geo.rows.seekTop, height: SheetGeometry.seekHeight)
                row(transport, top: geo.rows.transportTop, height: SheetGeometry.transportHeight)
                row(actions, top: geo.rows.actionsTop, height: SheetGeometry.actionsHeight)
            }
            .frame(width: geo.column.width, height: geo.full.height, alignment: .topLeading)
            .padding(.leading, geo.column.minX)

            // The grabber and its tap target: a tap closes, like Apple Music.
            Capsule()
                .fill(Color.white.opacity(0.18))   // token-lint: allow draft 7 grabber #FFFFFF2E, no token yet
                .frame(width: Self.grabberWidth, height: Self.grabberHeight)
                .frame(maxWidth: .infinity)
                .padding(.top, Self.grabberTop)
                    .allowsHitTesting(false)
            Color.clear
                .frame(width: 120, height: 36)       // minimum target around the grabber
                .frame(maxWidth: .infinity)
                .contentShape(Rectangle())
                .onTapGesture { sheet.send(.close(velocity: 0)) }
                .accessibilityLabel(Text("Schließen"))
                .accessibilityAddTraits(.isButton)
        }
        .frame(width: geo.full.width, height: geo.full.height, alignment: .topLeading)
        .contentShape(Rectangle())
        .gesture(closing, isEnabled: !sheet.pinnedOpen)
    }

    /// One row of the Wiedergabe at its own top, as wide as the column.
    private func row<Content: View>(_ content: Content, top: CGFloat, height: CGFloat) -> some View {
        content
            .frame(width: geo.column.width, height: height)
            .offset(y: top)
    }

    /// Title and artist (they cross-fade on a new song, they do not move), favourite and more.
    private var info: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 3) {   // token-lint: allow draft 7 title to artist
                CrossFadeText(value: now.titleLine) { line in
                    Text(verbatim: line.id == now.id ? now.title : line.text)
                        .font(Self.titleFont)
                        .foregroundStyle(Theme.font)
                        .lineLimit(1)
                }
                CrossFadeText(value: now.artistLine) { line in
                    Text(verbatim: line.id == now.id ? now.artist : line.text)
                        .font(Self.artistFont)
                        .foregroundStyle(Theme.font)
                        .lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: [now.title, now.artist].filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityAddTraits(.isHeader)
            button(now.isFavorite ? "heart.fill" : "heart", size: 22, box: 44, label: Text("Favorit"),
                   color: now.isFavorite ? now.tints.heart : Theme.font, selected: now.isFavorite) { now.toggleFavorite() }
            button("ellipsis", size: 22, box: 44, label: Text("Mehr")) { more.navigator.reset(); more.open() }
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { more.anchor = $0 }
        }
        .dynamicTypeSize(...playerTextCap)
    }

    private var transport: some View {
        HStack(spacing: 0) {
            button("shuffle", size: 22, box: 44, label: Text("Zufall"),
                   color: now.shuffle ? Theme.accent : Theme.font,
                   value: now.shuffle ? Text("An") : Text("Aus"), selected: now.shuffle) { now.toggleShuffle() }
            Spacer(minLength: 0)
            button("backward.end.fill", size: 28, box: 52, label: Text("Zurück")) { now.previous() }
            Spacer(minLength: 0)
            button(now.isPlaying ? "pause.fill" : "play.fill", size: 40, box: 64,
                   label: now.isPlaying ? Text("Pause") : Text("Abspielen")) { now.togglePlay() }
            Spacer(minLength: 0)
            button("forward.end.fill", size: 28, box: 52, label: Text("Weiter")) { now.next() }
            Spacer(minLength: 0)
            button(now.repeatMode == .one ? "repeat.1" : "repeat", size: 22, box: 44, label: Text("Wiederholen"),
                   color: now.repeatMode == .off ? Theme.font : Theme.accent,
                   value: now.repeatMode == .off ? Text("Aus") : now.repeatMode == .one ? Text("Ein Lied") : Text("Alle"),
                   selected: now.repeatMode != .off) { now.cycleRepeat() }
        }
    }

    /// Lyrics, AirPlay and queue as icons only, like Apple Music (the views come in phase B / A6).
    private var actions: some View {
        HStack(spacing: 0) {
            button("music.mic", size: 22, box: 44, label: Text("Liedtext"), selected: sheet.pane == .lyrics, highlight: true) { sheet.send(.pane(.lyrics)) }
            Spacer(minLength: 0)
            if let device = now.device {
                // Another device plays: the middle action becomes its name in accent (draft 9, `wiedergabe-pc`).
                Button { now.onDevices() } label: {
                    HStack(spacing: 6) {   // token-lint: allow draft 9 icon to name gap
                        Image(icon: device.icon, size: 18)
                        Text(verbatim: device.label)
                            .font(Self.deviceFont)
                            .lineLimit(1)
                    }
                    .foregroundStyle(Theme.accent)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(Theme.PressButton())
                .accessibilityLabel(Text("\(device.label), Abspielen auf"))
            } else {
                button("airplayvideo", size: 22, box: 44, label: Text("Abspielen auf")) { now.onDevices() }
            }
            Spacer(minLength: 0)
            button("music.note.list", size: 22, box: 44, label: Text("Warteschlange"), selected: sheet.pane == .queue, highlight: true) { sheet.send(.pane(.queue)) }
        }
        .padding(.horizontal, Self.actionsInset)
        .dynamicTypeSize(...playerTextCap)
    }

    private func button(_ icon: String, size: CGFloat, box: CGFloat, label: Text, color: Color = Theme.font,
                        value: Text? = nil, selected: Bool = false, highlight: Bool = false,
                        action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(icon: icon, size: size)
                .font(.app(size: size))
                .foregroundStyle(color)
                .frame(width: box, height: box)
                .background {
                    // The pane that is shown: a soft plate behind its icon, like Apple Music.
                    RoundedRectangle(cornerRadius: Theme.cornerTile, style: .continuous)
                        .fill(Theme.font.opacity(highlight && selected ? 0.18 : 0))   // token-lint: allow plate like the grabber
                }
                .animation(Motion.fadeShort, value: selected)
                .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityLabel(label)
        .accessibilityValue(value ?? Text(verbatim: ""))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// The vertical drag that closes: follows the finger 1:1 downward, rubber band upward; counted from where
    /// the gesture crossed its threshold so the sheet does not jump.
    private var closing: some Gesture {
        DragGesture(minimumDistance: 12, coordinateSpace: .global)
            .onChanged { value in
                // Candidate B: the system's pull-down closes, not this drag.
                guard !sheet.pinnedOpen else { return }
                let t = value.translation
                // Vertical only; horizontal belongs to the seek bar later.
                guard dragAnchor != nil || abs(t.height) > abs(t.width) else { return }
                let anchor = dragAnchor ?? t.height
                dragAnchor = anchor
                sheet.send(.drag(down: t.height - anchor))
            }
            .onEnded { value in
                guard dragAnchor != nil else { return }
                dragAnchor = nil
                sheet.send(.dragEnd(velocity: value.velocity.height))
            }
    }
}

/// **The seek row**: the Player's `TimeSlider` (4 pt line, 6 pt and a handle while dragged) against the source, and the times.
/// The only part of the sheet that reads the position, so the clock (ten ticks a second) re-runs this and nothing
/// else; while the sheet is not on stage it reads nothing at all.
private struct SeekRow: View {
    let sheet: SheetState
    let now: NowPlayingSource

    private static var timesClearance: CGFloat { Theme.edgeSpacing * 3 }   // token-lint: allow three edge units clear of the times
    private static let timesLift: CGFloat = -12     // token-lint: allow draft 7 time row closer to the bar, no token yet
    private static let timeFont = Font.appScaled(size: 13, weight: .medium, relativeTo: .caption)   // token-lint: allow same size as Theme.tile, scaled
    private static let qualityFont = Font.appScaled(size: 13, relativeTo: .caption)                    // token-lint: allow draft 7 quality line

    var body: some View {
        let _ = SheetProbe.body("SeekRow")
        let live = sheet.stage
        let position = live ? now.position : 0
        let duration = live ? now.duration : 1
        VStack(spacing: Self.timesLift) {
            TimeSlider(value: live ? Binding(get: { now.position }, set: { now.position = $0 }) : .constant(0),
                       until: max(duration, 1)) { holding in
                now.scrubbing = holding
                if !holding { now.onSeek(now.position) }
            }
            ZStack {
                HStack {
                    Text(verbatim: Self.clock(position))
                    Spacer()
                    Text(verbatim: "−" + Self.clock(max(duration - position, 0)))   // minus sign, like the draft
                }
                .font(Self.timeFont)
                .monospacedDigit()
                .accessibilityHidden(true)   // the slider already reads position and length
                HStack(spacing: 8) {   // token-lint: allow quality to sleep hint
                    if let quality = now.quality {
                        Text(verbatim: quality).lineLimit(1).minimumScaleFactor(0.8)
                    }
                    SleepHint(now: now)
                }
                .font(Self.qualityFont)
                .padding(.horizontal, Self.timesClearance)   // keeps clear of the two times
            }
            .foregroundStyle(Theme.fontQuiet)
            .dynamicTypeSize(...playerTextCap)
            .allowsHitTesting(false)
        }
    }

    private static func clock(_ seconds: TimeInterval) -> String { PlayerClock.text(seconds) }
}
