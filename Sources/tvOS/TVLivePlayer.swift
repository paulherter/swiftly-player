import JellyfinKit
import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// The core's engine surface as a SwiftUI view (the same `VLCPlayerView` the facade's engine was built on).
private struct LiveSurface: UIViewRepresentable {
    let view: VLCPlayerView
    func makeUIView(context: Context) -> VLCPlayerView { view }
    func updateUIView(_ view: VLCPlayerView, context: Context) {}
}

/// **Live player on Apple TV: the film player's frame with a channel in it.** Title top left (channel), the programme's
/// live row and the pill row at the bottom (Sender, Untertitel & Ton, Einstellungen), the same scrim, the same full-screen
/// sheets. Controls hide after the film player's wait; then Up/Down zap and a click brings them back. Back closes what is
/// open, then hides the controls, then leaves. Every text of a failure comes from the core (`tuneFailureText`).
struct TVLivePlayerView: View {
    let live: TVLiveModel
    let app: AppModel
    var onClose: () -> Void

    /// The name of this player for what only one can hold (`PlayerClaim`).
    @State private var claimID = UUID()
    @State private var menu = PlayerMenuSession()
    @State private var controlsVisible = true
    @State private var hideMark = 0
    /// Top edge of the bottom controls on screen, measured (see `SubtitleLiftWatch`).
    @State private var barTop: CGFloat?
    @FocusState private var focus: Target?

    private enum Target: Hashable { case picture, channels, tracks, settings }

    private var isFailed: Bool { if case .failed = live.phase { return true } else { return false } }
    private var layerOpen: Bool { menu.isOpen }
    private var controlsShown: Bool { controlsVisible && !layerOpen && !isFailed }

    var body: some View {
        ZStack {
            SwiftlyTokens.Colors.baseBlack.color.ignoresSafeArea()
            LiveSurface(view: live.surface).ignoresSafeArea()
            PlayerScrim().swiftlyVeilFade(controlsShown || layerOpen)
            // The picture holds focus while the controls are away: Up/Down zap, a click or a side step fetches them.
            // **A click is a button's press**, not a tap gesture: the real Siri Remote's click got lost on the gesture
            // (the controls could not be opened; the same tvOS 18 loss as in the guide).
            Button { show() } label: { Color.clear.contentShape(Rectangle()) }
                .buttonStyle(.bare)
                .disabled(controlsShown || layerOpen || isFailed)
                .focused($focus, equals: .picture)
                .focusEffectDisabled()
                .onMoveCommand { direction in
                    switch direction {
                    case .up: live.zapUp()
                    case .down: live.zapDown()
                    default: show()
                    }
                }
            controls
                .swiftlyFadeOverVeil(controlsShown)
                .disabled(!controlsShown)
            status
            if menu.kind == .folgen || menu.kind == .tracks || menu.kind == .settings {
                PlayerOptionsLayer(session: menu, anchors: PlayerMenuAnchors(), host: host, canReport: false, sheet: true,
                                   folgen: { _ in AnyView(TVLiveChannelPane(live: live, sheet: true) { id in live.select(id); closeMenu() }) },
                                   folgenTitle: Text(verbatim: playerListLabel(live: true, episode: false)))
                    .focusSection()
            }
        }
        .swiftlyGlassOverVideo()
        // The film player's frame: the whole screen, its own margins (the system's safe area added a second one).
        .ignoresSafeArea()
        .background(SubtitleLiftWatch(area: live.surface, controlsShown: controlsShown, barTop: barTop) { live.port.subtitleLiftChanged(spring: $0) })
        .animation(Theme.motion(SwiftlyMotion.quick), value: controlsShown)
        // A failure card takes the remote focus onto its button (OK = try again); Up/Down still zap through the press recognizers.
        .background { if isFailed { ZapPresses(up: { live.zapUp() }, down: { live.zapDown() }) } }
        .onAppear { live.vm.sendSession(intent: .visible(on: true)); show(); BackWatch.arm(claimID, back) }
        .onDisappear { live.vm.sendSession(intent: .visible(on: false)); BackWatch.disarm(claimID) }
        .onExitCommand { BackWatch.answered(); back() }
        .onChange(of: focus) { _, _ in if controlsShown { hideMark += 1 } }
        .onChange(of: live.phase) { _, _ in if controlsShown { hideMark += 1 } }
        .task(id: hideMark) {
            guard controlsVisible else { return }
            // The film player's wait before the controls go.
            try? await Task.sleep(for: .seconds(8))
            guard !Task.isCancelled, !layerOpen else { return }
            hide()
        }
    }

    // MARK: - Controls

    private var playingRow: LiveChannelRow? { live.playingRow }

    private var controls: some View {
        VStack(alignment: .leading, spacing: 0) {
            header.swiftlyFollowsFade()
            // The end of the free space is where the bottom controls start, with or without a programme line.
            Spacer(minLength: 0)
                .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxY } action: { barTop = $0 }
            if let row = playingRow, let now = row.now {
                // The programme's range, how far it is and when it ends: the shared live row, `.live` mode on the TV.
                SwiftlyPlayerLiveRow(start: Self.clock(now.start),
                                     share: Double(min(max(row.progress ?? 0, 0), 1)),
                                     end: Text("Endet um \(Self.clock(now.end))"),
                                     after: row.afterText, barHeight: PlayerMetric.bar,
                                     spoken: row.remainingText ?? "", device: .tv)
                    .appParts()
                    .swiftlyFollowsFade()
            }
            pills.padding(.top, PlayerMetric.rowTop)
        }
        .padding(.horizontal, Theme.edgePage)
        .padding(.top, Theme.edgeTop)
        .padding(.bottom, PlayerMetric.rowBottom)
    }

    /// The film player's head: the channel where the title stands, the programme where the meta line stands.
    private var header: some View {
        VStack(alignment: .leading, spacing: PlayerMetric.titleSpacing) {
            Text(verbatim: playingRow.map { "\($0.channel.number)  \($0.channel.name)" } ?? "")
                .font(PlayerMetric.title)
                .tracking(PlayerMetric.titleTracking)
                .lineLimit(1)
                .frame(height: PlayerMetric.titleLine)
            Text(verbatim: playingRow?.now?.title ?? playingRow?.remainingText ?? "")
                .font(PlayerMetric.meta)
                .foregroundStyle(Theme.fontQuiet)
                .lineLimit(1)
                .frame(height: PlayerMetric.metaLine)
        }
        .foregroundStyle(Theme.font)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The film player's pill row: Sender in Folgen's place, then Untertitel & Ton and Einstellungen.
    private var pills: some View {
        HStack(spacing: SwiftlyPending.playerControlGap * SwiftlyPending.sheetTV) {
            SwiftlyPlayerPill(symbol: "rectangle.stack.fill", title: Text(verbatim: playerListLabel(live: true, episode: false)),
                              icon: { Image(icon: $0, size: $1) }) { openMenu(.folgen, from: .channels) }
                .focused($focus, equals: .channels)
            SwiftlyPlayerPill(symbol: "captions.bubble.fill", title: Text("Untertitel & Ton"), icon: { Image(icon: $0, size: $1) }) {
                openMenu(.tracks, from: .tracks)
            }
            .focused($focus, equals: .tracks)
            SwiftlyPlayerPill(symbol: "slider.horizontal.3", title: Text("Einstellungen"), icon: { Image(icon: $0, size: $1) }) {
                openMenu(.settings, from: .settings)
            }
            .focused($focus, equals: .settings)
            Spacer(minLength: 0)
        }
        .frame(height: SwiftlyPlayerPill.height)
        .focusSection()
    }

    @ViewBuilder
    private var status: some View {
        switch live.phase {
        case .failed(_, let failure):
            FailurePane(live: live, failure: failure)
        case .opening, .selecting, .retuning:
            ProgressView().scaleEffect(2)
        default:
            if live.waitingForPicture { ProgressView().scaleEffect(2) }
        }
    }

    private var host: PlayerMenuHost {
        var host = PlayerMenuHost()
        host.inputs = {
            PlayerMenusInputs(language: AppCore.language, techBadge: UserDefaults.standard.bool(forKey: "technikschild"), group: nil,
                              look: app.subtitleLook.info, seasons: [], shownSeason: nil, handoff: .devices(devices: []), system: .here)
        }
        host.perform = { action in
            switch action {
            case let .look(info): app.subtitleLook = SubtitleLook(info)
            case let .techBadge(on): UserDefaults.standard.set(on, forKey: "technikschild")
            default: break
            }
        }
        return host
    }

    // MARK: - Moves

    @State private var opener: Target?
    @State private var focusReturn: Task<Void, Never>?

    private func openMenu(_ kind: PlayerMenuKind, from target: Target) {
        opener = target
        focusReturn?.cancel()
        menu.open(kind, player: live.player, panel: .episodes)
        focus = nil
    }

    private func closeMenu() {
        guard menu.isOpen else { return }
        menu.close()
        show(at: opener ?? .channels)
    }

    private func show(at target: Target = .channels) {
        controlsVisible = true
        hideMark += 1
        focusReturn?.cancel()
        // The buttons come back with a fade: until they can hold the focus, one assignment is lost and the first button wins.
        focusReturn = Task { @MainActor in
            focus = target
            for _ in 0..<8 {
                try? await Task.sleep(for: .milliseconds(60))
                guard !Task.isCancelled, controlsShown, focus != target else { return }
                focus = target
            }
        }
    }

    private func hide() {
        focusReturn?.cancel()
        controlsVisible = false
        Task { @MainActor in focus = .picture }
    }

    /// Back: a sheet closes, then the controls go, then the player.
    private func back() {
        if layerOpen {
            if menu.navigator.current != nil { menu.back() } else if menu.innerBack?() == true {} else { closeMenu() }
        }
        else if controlsShown { hide() }
        else { live.stop(); onClose() }
    }

    private static func clock(_ utcMs: Int64) -> String {
        AppClock.text(Date(timeIntervalSince1970: Double(utcMs) / 1000))
    }
}

/// The failure card. Its retry button takes the remote focus as soon as the card is on screen (also after a retry that fails again).
private struct FailurePane: View {
    let live: TVLiveModel
    let failure: LiveTuneFailure
    @FocusState private var retryFocused: Bool

    var body: some View {
        let text = live.failureText(failure)
        VStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text(text.text).font(Theme.titleLarge).foregroundStyle(Theme.font)
            if let detail = text.detail { Text(detail).font(Theme.body).foregroundStyle(Theme.fontQuiet) }
            HStack(spacing: TVActionBlock<EmptyView, EmptyView>.gap) {
                Button { live.retry() } label: { Text("Erneut versuchen") }
                    .buttonStyle(SwiftlyButtonStyle(.secondary, size: .regular, stretches: false, radius: Theme.corner))
                    .focused($retryFocused)
                if case .tunerBusy(_, let canEnd) = failure, canEnd, let other = live.busy?.candidates.first {
                    Button { live.endOtherSession(other.sessionId) } label: { Text("Anderen Stream beenden") }
                        .buttonStyle(SwiftlyButtonStyle(.secondary, size: .regular, stretches: false, radius: Theme.corner))
                }
            }
            .padding(.top, Theme.spacingAboveButtons)
        }
        .padding(SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs).background(Theme.reason.opacity(0.85), in: RoundedRectangle(cornerRadius: TVSpec.cornerArea))
        .onAppear { Task { @MainActor in retryFocused = true } }
    }
}

/// Up/Down presses on the remote while a failure card holds the focus: window-level press recognizers (focus keeps working).
private struct ZapPresses: UIViewRepresentable {
    var up: () -> Void
    var down: () -> Void

    func makeUIView(context: Context) -> Carrier {
        let carrier = Carrier()
        carrier.isUserInteractionEnabled = false
        for (type, action) in [(UIPress.PressType.upArrow, #selector(Coordinator.pressedUp)), (.downArrow, #selector(Coordinator.pressedDown))] {
            let tap = UITapGestureRecognizer(target: context.coordinator, action: action)
            tap.allowedPressTypes = [NSNumber(value: type.rawValue)]
            tap.cancelsTouchesInView = false
            tap.delegate = context.coordinator
            carrier.taps.append(tap)
        }
        return carrier
    }

    func updateUIView(_ carrier: Carrier, context: Context) { context.coordinator.up = up; context.coordinator.down = down }
    static func dismantleUIView(_ carrier: Carrier, coordinator: Coordinator) { carrier.taps.forEach { $0.view?.removeGestureRecognizer($0) } }
    func makeCoordinator() -> Coordinator { Coordinator(up, down) }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var up: () -> Void
        var down: () -> Void
        init(_ up: @escaping () -> Void, _ down: @escaping () -> Void) { self.up = up; self.down = down }
        @objc func pressedUp() { up() }
        @objc func pressedDown() { down() }
        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }

    final class Carrier: UIView {
        var taps: [UITapGestureRecognizer] = []
        override func didMoveToWindow() {
            super.didMoveToWindow()
            taps.forEach { $0.view?.removeGestureRecognizer($0); window?.addGestureRecognizer($0) }
        }
    }
}


/// The picture as a button without a look of its own.
