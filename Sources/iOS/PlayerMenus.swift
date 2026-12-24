import AVKit
import SwiftUI
import SwiftlyDesign

// MARK: - AirPlay and the screen lock

/// A hidden system route picker; `show` counts up to open it (the core's "AirPlay" row asks for it).
///
/// **Discovery starts when the player opens, not when the list is first asked for.** The picker is a 1 x 1 view at
/// almost no opacity, which the system does not count as shown, so its devices were searched for only after the row
/// was tapped (Bau 51: the list stayed empty for 10-60 s). A route detector keeps the search running while the
/// player is open; the log line `[AirPlay] Geräte erkannt nach … ms` gives the time to the first answer.
struct AirPlayPickerTrigger: UIViewRepresentable {
    let show: Int

    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView()
        view.alpha = 0.011
        view.isUserInteractionEnabled = false
        context.coordinator.startDetecting()
        return view
    }

    func updateUIView(_ view: AVRoutePickerView, context: Context) {
        guard show > context.coordinator.shown else { return }
        context.coordinator.shown = show
        let waited = context.coordinator.sinceStart
        AppLog.writeOut("[AirPlay] Liste geöffnet nach \(waited) ms, erkannt: \(context.coordinator.detector.multipleRoutesDetected)")
        (view.subviews.compactMap { $0 as? UIButton }.first)?.sendActions(for: .touchUpInside)
    }

    static func dismantleUIView(_ view: AVRoutePickerView, coordinator: Coordinator) {
        coordinator.stopDetecting()
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator {
        var shown = 0
        let detector = AVRouteDetector()
        private let opened = ContinuousClock.now
        private var observer: NSObjectProtocol?

        var sinceStart: Int { Self.ms(since: opened) }

        private static func ms(since start: ContinuousClock.Instant) -> Int {
            let d = ContinuousClock.now - start
            return Int(d.components.seconds * 1000 + d.components.attoseconds / 1_000_000_000_000_000)
        }

        func startDetecting() {
            let (detector, opened) = (detector, opened)
            observer = NotificationCenter.default.addObserver(
                forName: .AVRouteDetectorMultipleRoutesDetectedDidChange, object: detector, queue: .main
            ) { _ in
                AppLog.writeOut("[AirPlay] Geräte erkannt nach \(Self.ms(since: opened)) ms: \(detector.multipleRoutesDetected)")
            }
            detector.isRouteDetectionEnabled = true
        }

        func stopDetecting() {
            detector.isRouteDetectionEnabled = false
            if let observer { NotificationCenter.default.removeObserver(observer) }
            observer = nil
        }
    }
}

/// "Bildschirm sperren": swallows every touch; a tap says how to unlock, holding unlocks.
struct ScreenLockOverlay: View {
    let unlock: () -> Void
    @State private var hint = false
    @State private var hideTask: Task<Void, Never>?

    var body: some View {
        ZStack {
            Color.clear.contentShape(Rectangle())
            if hint {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Image(icon: "lock.fill", size: 14).font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelActionSmall))
                    Text("Zum Entsperren gedrückt halten").font(.swiftlyFixed(SwiftlyTokens.TypeScale.labelActionSmall))
                }
                .foregroundStyle(Theme.font)
                .padding(.horizontal, SwiftlyTokens.Spacing.lg).frame(height: SwiftlyTokens.Size.playerGlass)
                .background(Theme.raised, in: Capsule())
                .transition(.opacity)
            }
        }
        .onTapGesture {
            withAnimation(Theme.toggle) { hint = true }
            hideTask?.cancel()
            hideTask = Task { @MainActor in
                try? await Task.sleep(for: .seconds(2))
                guard !Task.isCancelled else { return }
                withAnimation(Motion.select) { hint = false }
            }
        }
        .onLongPressGesture(minimumDuration: 0.6) { unlock() }
        .swiftlySuccessTick(hint, when: { _, shown in shown })
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text("Bildschirm gesperrt"))
        .accessibilityHint(Text("Zum Entsperren gedrückt halten"))
        .accessibilityAction(named: Text("Entsperren"), unlock)
    }
}
