#if targetEnvironment(macCatalyst)
import SwiftUI
import SwiftlyDesign
import UIKit

// The Mac player's speaker button with its slider (F-576). It sets the sound of the app (`VLCPlayerView.volumeSet`, the engine's
// own volume), never the system's. The iPhone and the iPad have their volume keys and get nothing of this.

extension VLCPlayerView: PlayerMacVolumeSurface {}

extension PlayerMacVolume {
    /// With the volume kept from the last player.
    convenience init() {
        self.init(level: VLCPlayerView.storedVolume.map { Double($0) / 100 }, prior: VLCPlayerView.storedVolumePrior,
                  keep: { VLCPlayerView.storeVolume($0, prior: $1) })
    }
}

/// The speaker circle and the slider hanging under it.
struct PlayerMacVolumeEntry: View {
    let volume: PlayerMacVolume
    let surface: VLCPlayerView?
    /// The bar is up and no menu covers it.
    let reachable: Bool
    /// The slider opened or closed: the controls' idle clock starts over.
    let moved: () -> Void

    var body: some View {
        BarCircleEntry(symbol: volume.symbol, label: volume.percent == 0 ? "Ton an" : "Ton aus") {
            volume.toggleMute(on: surface)
        }
        .onHover { volume.hover(button: $0 && reachable) }
        .overlay(alignment: .top) {
            PlayerMacVolumeSlider(volume: volume, surface: surface)
                // The gap belongs to the slider, so the pointer never leaves both on the way down.
                .padding(.top, SwiftlyTokens.Spacing.xs)
                .contentShape(Rectangle())
                .onHover { volume.hover(panel: $0 && reachable) }
                .allowsHitTesting(volume.open)
                .accessibilityHidden(!volume.open)
                .offset(y: SwiftlyTokens.Size.playerGlass)
        }
        .onChange(of: volume.open) { _, _ in moved() }
        .onChange(of: reachable) { _, now in if !now { volume.close() } }
        .onDisappear { volume.close() }
    }
}

/// A glass pill as wide as the button: the track (the top is 100 %) and the value. It grows down from the button.
private struct PlayerMacVolumeSlider: View {
    let volume: PlayerMacVolume
    let surface: VLCPlayerView?

    /// Falls back by itself when the system takes the drag away, where `onEnded` stays silent.
    @GestureState private var held = false

    private static let track = CGFloat(88)
    private static let thumb = SwiftlyTokens.Spacing.md
    private static let pad = SwiftlyTokens.Spacing.md
    private static let figure = SwiftlyTokens.Spacing.lg
    private static let height = pad + track + SwiftlyTokens.Spacing.xs + figure + pad

    var body: some View {
        let width = SwiftlyTokens.Size.playerGlass
        let line = SwiftlyTokens.Size.progressHeight
        // The thumb's centre runs from half a thumb over the bottom to half a thumb under the top.
        let filled = Self.thumb / 2 + (Self.track - Self.thumb) * volume.level
        VStack(spacing: SwiftlyTokens.Spacing.xs) {
            ZStack(alignment: .bottom) {
                // White on the player's track, as the time bar: in the player only a held time handle has the accent.
                Capsule().fill(SwiftlyTokens.Colors.playerTrack.color).frame(width: line)
                Capsule().fill(SwiftlyTokens.Colors.textOnGlass.color).frame(width: line, height: filled)
                Circle().fill(SwiftlyTokens.Colors.textOnGlass.color)
                    .frame(width: Self.thumb, height: Self.thumb)
                    .offset(y: Self.thumb / 2 - filled)
            }
            .frame(width: width, height: Self.track)
            // The bare number: with a percent sign it filled the pill from edge to edge. VoiceOver still says the percent.
            Text(verbatim: "\(volume.percent)")
                .font(.swiftlyFixed(SwiftlyTokens.TypeScale.captionSmall))
                .monospacedDigit()
                .foregroundStyle(SwiftlyTokens.Colors.textOnGlass.color)
                .lineLimit(1)
                .fixedSize()
                .frame(height: Self.figure)
        }
        .padding(.vertical, Self.pad)
        .frame(width: width, height: Self.height)
        .swiftlyGlass(.knopf, in: Capsule())
        .contentShape(Rectangle())
        .gesture(DragGesture(minimumDistance: 0)
            .onChanged { volume.drag(to: Self.level(at: $0.location.y), on: surface) }
            .updating($held) { _, held, _ in held = true }
            .onEnded { _ in volume.dragEnded() })
        .onChange(of: held) { _, now in if !now { volume.dragEnded() } }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Lautstärke"))
        .accessibilityValue(Text(verbatim: "\(volume.percent) %"))
        .accessibilityAdjustableAction { way in
            switch way {
            case .increment: volume.change(by: PlayerMacVolume.step, on: surface)
            case .decrement: volume.change(by: -PlayerMacVolume.step, on: surface)
            @unknown default: break
            }
        }
        .frame(height: volume.open ? Self.height : 0, alignment: .top)
        .clipped()
        .swiftlyFade(volume.open)
        .swiftlyAnimation(SwiftlyMotion.leap, value: volume.open)
    }

    private static func level(at y: CGFloat) -> Double {
        1 - Double((y - pad - thumb / 2) / (track - thumb))
    }
}

/// When the keys and the wheel belong to the volume: nothing lies over the picture that has them for itself. One answer for both.
@MainActor struct PlayerMacVolumeReach {
    /// All but the menus, which the player's body must not read (see `PlayerMenuWatch`).
    let free: Bool
    let menus: [PlayerMenuSession]

    var given: Bool { free && !menus.contains { $0.holdsPlayback } }
}

/// **The wheel or two fingers anywhere over the player set the volume**, as on Windows and Linux. The recognizer sits on the topmost
/// view above the player, like the pointer's (`PointerAnchor`), and takes scroll events only: no finger, no held button. With a
/// list, a menu or a sheet open (`allowed` false) it does not begin, so theirs is the wheel.
struct PlayerMacWheel: UIViewRepresentable {
    let allowed: () -> Bool
    /// Points since the last call, positive for louder.
    let scrolled: (Double) -> Void

    func makeUIView(context: Context) -> WheelAnchor { WheelAnchor() }

    func updateUIView(_ view: WheelAnchor, context: Context) {
        view.allowed = allowed
        view.scrolled = scrolled
    }

    static func dismantleUIView(_ view: WheelAnchor, coordinator: ()) { view.release() }

    final class WheelAnchor: UIView, UIGestureRecognizerDelegate {
        var allowed: () -> Bool = { false }
        var scrolled: (Double) -> Void = { _ in }
        private lazy var pan: UIPanGestureRecognizer = {
            let pan = UIPanGestureRecognizer(target: self, action: #selector(moved))
            pan.allowedScrollTypesMask = .all
            pan.allowedTouchTypes = []
            pan.delegate = self
            return pan
        }()

        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
        }
        required init?(coder: NSCoder) { fatalError("not used") }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            release()
            guard let window else { return }
            var top: UIView = self
            while let above = top.superview, above !== window { top = above }
            top.addGestureRecognizer(pan)
        }

        func release() { pan.view?.removeGestureRecognizer(pan) }

        override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool { allowed() }

        @objc private func moved() {
            guard pan.state == .began || pan.state == .changed, allowed() else { return }
            let y = pan.translation(in: pan.view).y
            pan.setTranslation(.zero, in: pan.view)
            if y != 0 { scrolled(Double(y)) }
        }
    }
}
#endif
