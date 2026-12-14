import SwiftUI
import SwiftlyDesign
import SwiftlyCore

/// The core's engine surface as a SwiftUI view (the same `VLCPlayerView` the facade's engine was built on).
private struct LiveSurface: UIViewRepresentable {
    let view: VLCPlayerView
    func makeUIView(context: Context) -> VLCPlayerView { view }
    func updateUIView(_ view: VLCPlayerView, context: Context) {}
}

/// **Live player on Apple TV: only the picture, four keys.** Up/Down zap, OK opens the channel list, Menu goes back.
/// Every text of a failure comes from the core (`tuneFailureText`); the session phase is the only state drawn.
struct TVLivePlayerView: View {
    let live: TVLiveModel
    var onClose: () -> Void

    @State private var listOpen = false
    @State private var tracksOpen = false
    @State private var hintShown = false
    @FocusState private var focused: Bool

    private var isFailed: Bool { if case .failed = live.phase { return true } else { return false } }

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            LiveSurface(view: live.surface).ignoresSafeArea()
            overlay.disabled(listOpen)
            if listOpen {
                Color.black.opacity(0.55).ignoresSafeArea().transition(.opacity).allowsHitTesting(false)
                HStack { Spacer(); VStack { TVLiveChannelPane(live: live) { id in live.select(id); closeList() }; Spacer() } }
                    .padding(.trailing, Theme.edgePage).padding(.top, Theme.edgeTop)
                    .ignoresSafeArea()
                    .transition(.move(edge: .trailing).combined(with: .opacity))
            }
            if hintShown { VStack { hint; Spacer() }.padding(Theme.edgePage).ignoresSafeArea(.container, edges: .horizontal).transition(.opacity).allowsHitTesting(false) }
        }
        .focusable(!isFailed && !listOpen)
        .focused($focused)
        .focusEffectDisabled()
        // A failure card takes the remote focus onto its button (OK = try again); Up/Down still zap through the press recognizers.
        .background { if isFailed { ZapPresses(up: { live.zapUp() }, down: { live.zapDown() }) } }
        .onChange(of: isFailed) { _, failed in if !failed { focused = true } }
        .onAppear { focused = true; live.vm.sendSession(intent: .visible(on: true)); showHintOnce() }
        .background(SwipeDown { pendingDown?.cancel(); tracksOpen = true })
        .onDisappear { live.vm.sendSession(intent: .visible(on: false)) }
        // While the channel card is open the focus engine owns the moves (no zapping under it).
        .onMoveCommand(perform: listOpen ? nil : { direction in
            switch direction {
            case .up: live.zapUp()
            case .down:
                // A swipe down also sends a "down" step: wait a moment; if the swipe follows, it opens the panel instead.
                pendingDown?.cancel()
                pendingDown = Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(220))
                    if !Task.isCancelled { live.zapDown() }
                }
            default: break
            }
        })
        .onTapGesture { if !listOpen { openList() } }
        .onExitCommand { if listOpen { closeList() } else { live.stop(); onClose() } }
        .sheet(isPresented: $tracksOpen) { TVLiveTracksPanel(live: live) { tracksOpen = false } }  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
    }

    @ViewBuilder
    private var overlay: some View {
        switch live.phase {
        case .failed(_, let failure):
            FailurePane(live: live, failure: failure)
        case .opening, .selecting, .retuning:
            ProgressView().scaleEffect(2)
        default:
            ZStack {
                if live.waitingForPicture { ProgressView().scaleEffect(2) }
                VStack { Spacer(); info }.padding(Theme.edgePage).ignoresSafeArea(.container, edges: .horizontal)
                    // A dark fade under the lines so they read on a bright picture.
                    .background(alignment: .bottom) {
                        LinearGradient(colors: [.clear, .black.opacity(0.75)], startPoint: .top, endPoint: .bottom)
                            .frame(height: 420).ignoresSafeArea().allowsHitTesting(false)
                    }
            }
        }
    }

    /// The info block bottom left while a channel plays (core `InfoBar` via the channel card).
    @ViewBuilder
    private var info: some View {
        if case .playing(let id, _) = live.phase, let row = live.channelRows.first(where: { $0.channel.id == id }) {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text("\(row.channel.number)  \(row.channel.name)").font(Theme.titleLarge).foregroundStyle(Theme.font)
                if let now = row.now {
                    // The programme's range, how far it is and when it ends: the shared live row, `.live` mode on the TV.
                    SwiftlyPlayerLiveRow(start: Self.clock(now.start),
                                         share: Double(min(max(row.progress ?? 0, 0), 1)),
                                         end: Text("Endet um \(Self.clock(now.end))"),
                                         after: row.afterText, barHeight: PlayerMetric.bar,
                                         spoken: row.remainingText ?? "", device: .tv)
                        .appParts()
                        .frame(maxWidth: 900, alignment: .leading)
                        .environment(\.swiftlyTypeScale, 1.3)
                } else if let line = row.remainingText {
                    Text(line).font(Theme.body).foregroundStyle(Theme.fontQuiet)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .shadow(radius: 12)
        }
    }

    private static func clock(_ utcMs: Int64) -> String {
        AppClock.text(Date(timeIntervalSince1970: Double(utcMs) / 1000))
    }

    /// Opens/closes the side card: a short slide in from the right with a fade (occasional surface, exit faster than enter).
    private func openList() { withAnimation(Theme.motion(SwiftlyMotion.standard)) { listOpen = true } }
    private func closeList() { withAnimation(Theme.motion(SwiftlyMotion.quick)) { listOpen = false }; focused = true }

    @State private var pendingDown: Task<Void, Never>?

    /// The one-time hint at the top, 6 s, then never again on this device.
    private func showHintOnce() {
        guard !live.hintSeen else { return }
        live.markHintSeen()
        withAnimation(Theme.motion(SwiftlyMotion.standard)) { hintShown = true }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(6))
            withAnimation(Theme.motion(SwiftlyMotion.quick)) { hintShown = false }
        }
    }

    private var hint: some View {
        Text("↑ ↓ Sender wechseln · OK Senderliste · Wischen nach unten: Ton und Untertitel")
            .font(Theme.small).foregroundStyle(Theme.font)
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.sm)
            .background(Theme.reason.opacity(0.7), in: Capsule())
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
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Button { live.retry() } label: { Text("Erneut versuchen") }
                    .buttonStyle(.tv())
                    .focused($retryFocused)
                if case .tunerBusy(_, let canEnd) = failure, canEnd, let other = live.busy?.candidates.first {
                    Button { live.endOtherSession(other.sessionId) } label: { Text("Anderen Stream beenden") }
                        .buttonStyle(.tv())
                }
            }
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

/// A clear swipe down on the remote's surface (indirect touch). The recognizer sits on the window, so focus keeps working.
private struct SwipeDown: UIViewRepresentable {
    var fired: () -> Void

    func makeUIView(context: Context) -> Carrier {
        let carrier = Carrier()
        carrier.isUserInteractionEnabled = false
        let swipe = UISwipeGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.swiped))
        swipe.direction = .down
        swipe.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirect.rawValue)]
        swipe.cancelsTouchesInView = false
        swipe.delegate = context.coordinator
        carrier.swipe = swipe
        return carrier
    }

    func updateUIView(_ carrier: Carrier, context: Context) { context.coordinator.fired = fired }
    static func dismantleUIView(_ carrier: Carrier, coordinator: Coordinator) { carrier.swipe?.view?.removeGestureRecognizer(carrier.swipe!) }
    func makeCoordinator() -> Coordinator { Coordinator(fired) }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var fired: () -> Void
        init(_ fired: @escaping () -> Void) { self.fired = fired }
        @objc func swiped() { fired() }
        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }

    final class Carrier: UIView {
        var swipe: UISwipeGestureRecognizer?
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard let swipe else { return }
            swipe.view?.removeGestureRecognizer(swipe)
            window?.addGestureRecognizer(swipe)
        }
    }
}

/// **"Ton und Untertitel" in the live player**: the core's track lists, picked through the facade
/// (`changeTracks`: the same live stream stays open, no close/open).
struct TVLiveTracksPanel: View {
    let live: TVLiveModel
    var done: () -> Void

    var body: some View {
        let tracks = live.player.tracks
        ScrollView {
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text("Ton").font(Theme.titleLarge).foregroundStyle(Theme.font)
                ForEach(tracks.audio, id: \.index) { row in
                    pick(row.label, row.selected) { live.vm.changeTracks(audio: row.index, subtitle: nil); done() }
                }
                Text("Untertitel").font(Theme.titleLarge).foregroundStyle(Theme.font).padding(.top, SwiftlyTokens.TV.Spacing.md)
                pick(String(localized: "Aus"), tracks.subtitlesOff) { live.vm.changeTracks(audio: nil, subtitle: -1); done() }
                ForEach(tracks.subtitles, id: \.index) { row in
                    pick(row.label, row.selected) { live.vm.changeTracks(audio: nil, subtitle: row.index); done() }
                }
            }
            .padding(SwiftlyTokens.TV.Spacing.lg)
        }
        .onExitCommand(perform: done)
    }

    private func pick(_ title: String, _ on: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack { Text(title).font(Theme.tile); Spacer(); if on { Image(systemName: "checkmark") } }
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.tvRow())
    }
}
