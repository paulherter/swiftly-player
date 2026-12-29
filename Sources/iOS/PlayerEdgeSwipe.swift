import MediaPlayer
import SwiftUI
import SwiftlyDesign

/// **Edge swipe in the player: left edge = brightness, right edge = volume**. No box, no icon: while the finger drags, one thin vertical line at the edge shows
/// the level; it fades out half a second after release.
///
/// Stays clear of the scrubber (bottom), the title bar (top) and the system's back-swipe edge (`edgeInset`). A tap in the zone
/// passes through to the tap areas below (the drag is a simultaneous gesture and only takes a mostly vertical move).
private struct PlayerEdgeSwipe: ViewModifier {
    let enabled: Bool
    private enum Side { case brightness, volume }

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var side: Side?
    @State private var level: CGFloat = 0
    @State private var start: CGFloat = 0
    @State private var decided: Bool?
    @State private var visible = false
    @State private var hideTask: Task<Void, Never>?
    /// True exactly while a finger drags; SwiftUI sets it back by itself when the gesture is cancelled (Control Center, a call,
    /// another gesture winning), where `onEnded` never runs.
    @GestureState private var touching = false

    func body(content: Content) -> some View {
        GeometryReader { geo in
            content
                .simultaneousGesture(drag(in: geo.size))
                .overlay(alignment: .center) { line(in: geo.size) }
        }
        .ignoresSafeArea()
        .onChange(of: touching) { _, now in if !now { finish() } }
        // In the window only while the player is open: a hidden `MPVolumeView` in the window suppresses the system volume HUD.
        .onAppear { SystemLevels.attach() }
        .onDisappear { SystemLevels.detach() }
    }

    private func zone(for x: CGFloat, width: CGFloat) -> Side? {
        let z = SwiftlyPending.edgeZone, i = SwiftlyPending.edgeInset
        if x >= i, x <= i + z { return .brightness }
        if x <= width - i, x >= width - i - z { return .volume }
        return nil
    }

    private func drag(in size: CGSize) -> some Gesture {
        DragGesture(minimumDistance: 8)
            .updating($touching) { _, state, _ in state = true }
            .onChanged { g in
                guard enabled else { return }
                if decided == nil {
                    let inBand = g.startLocation.y > SwiftlyPending.edgeClearTop
                        && g.startLocation.y < size.height - SwiftlyPending.edgeClearBottom
                    let picked = zone(for: g.startLocation.x, width: size.width)
                    // Only a mostly vertical move that began in a zone and in the free band.
                    decided = inBand && picked != nil && abs(g.translation.height) > abs(g.translation.width) * 1.5
                    if decided == true, let picked {
                        side = picked
                        start = current(picked)
                        hideTask?.cancel()
                        // Answers at once: the line is there on the first move.
                        withAnimation(SwiftlyMotion.animation(.quick, reduceMotion: reduceMotion)) { visible = true }
                    }
                }
                guard decided == true, let side else { return }
                // 1:1 with the finger: the full free height is the full range.
                let span = max(size.height - SwiftlyPending.edgeClearTop - SwiftlyPending.edgeClearBottom, 1)
                level = min(max(start - g.translation.height / span, 0), 1)
                apply(level, to: side)
            }
    }

    /// The finger is gone - lifted or cancelled: the swipe state starts clean and the line fades out.
    private func finish() {
        decided = nil
        guard visible else { return }
        hideTask?.cancel()
        hideTask = Task {
            try? await Task.sleep(for: .seconds(SwiftlyPending.edgeLineHold))
            guard !Task.isCancelled else { return }
            // No blur here: the line sits over video, where a blur is not cheap.
            withAnimation(SwiftlyMotion.animation(.standard, reduceMotion: reduceMotion)) { visible = false }
        }
    }

    @ViewBuilder private func line(in size: CGSize) -> some View {
        let span = max(size.height - SwiftlyPending.edgeClearTop - SwiftlyPending.edgeClearBottom, 1)
        let leading = side == .brightness
        ZStack(alignment: .bottom) {
            Capsule().fill(SwiftlyTokens.Colors.progressTrack.color)
            Capsule().fill(.white).frame(height: span * level)
        }
        .frame(width: SwiftlyPending.edgeLineWidth, height: span)
        .shadow(color: .black.opacity(0.35), radius: 2)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: leading ? .leading : .trailing)
        .padding(leading ? .leading : .trailing, SwiftlyPending.edgeInset / 2)
        .padding(.top, SwiftlyPending.edgeClearTop - SwiftlyPending.edgeClearBottom)
        .opacity(visible ? 1 : 0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func current(_ side: Side) -> CGFloat {
        switch side {
        case .brightness: CGFloat(SystemLevels.brightness)
        case .volume: CGFloat(AVAudioSessionVolume.value)
        }
    }

    private func apply(_ value: CGFloat, to side: Side) {
        switch side {
        case .brightness: SystemLevels.brightness = Float(value)
        case .volume: SystemLevels.setVolume(Float(value))
        }
    }
}

import AVFAudio

private enum AVAudioSessionVolume {
    static var value: Float { AVAudioSession.sharedInstance().outputVolume }
}

/// The screen's brightness and the system volume (through the hidden slider of an `MPVolumeView`, the only public way).
@MainActor private enum SystemLevels {
    static var screen: UIScreen? {
        UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.screen }.first
    }
    static var brightness: Float {
        get { Float(screen?.brightness ?? 0.5) }
        set { screen?.brightness = CGFloat(newValue) }
    }
    private static let volumeView: MPVolumeView = {
        let v = MPVolumeView(frame: CGRect(x: -2000, y: -2000, width: 1, height: 1))
        v.alpha = 0.001
        return v
    }()
    /// Builds the hidden volume view (once; the first build is the costly part) without putting it in the window.
    static func build() { _ = volumeView }
    /// Puts it in the window while the player is open.
    static func attach() {
        if volumeView.superview == nil {
            UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.addSubview(volumeView)
        }
    }
    /// Takes it out again when the player closes, so the system volume display works everywhere else.
    static func detach() { volumeView.removeFromSuperview() }
    static func setVolume(_ value: Float) {
        attach()
        (volumeView.subviews.first { $0 is UISlider } as? UISlider)?.value = value
    }
}

/// Lets ``FirstOpenPrewarm`` build the one-time system volume view before the player opens (not attached to the window).
@MainActor enum PlayerSystemPrewarm {
    static func volumeView() { SystemLevels.build() }
}

extension View {
    /// Brightness (left edge) and volume (right edge) by a vertical swipe; see ``PlayerEdgeSwipe``.
    func playerEdgeSwipe(enabled: Bool) -> some View { modifier(PlayerEdgeSwipe(enabled: enabled)) }
}
