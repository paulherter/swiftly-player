// `VOLUME_STATE_TEST`: `Werkzeuge/mac-volume-test.sh` compiles this file alone.
#if targetEnvironment(macCatalyst) || VOLUME_STATE_TEST
import Foundation
import Observation

/// What makes the sound: the engine's view.
@MainActor protocol PlayerMacVolumeSurface: AnyObject {
    func volumeSet(_ percent: Int)
}

/// The app's own volume while a player is open, and whether its slider is out.
@MainActor @Observable
final class PlayerMacVolume {
    /// 0 to 1; muted is 0.
    private(set) var level: Double
    private(set) var open = false
    /// The value the speaker brings back: the one before the last mute or before the movement that ended at 0.
    @ObservationIgnored private var prior: Double
    /// The last value above 0 from before the running movement (a drag, or steps of the wheel and the keys).
    @ObservationIgnored private var before = 0.0
    /// Steps up to then go on with the running movement.
    @ObservationIgnored private var runUntil: ContinuousClock.Instant?
    @ObservationIgnored private let store: (Double, Double) -> Void
    @ObservationIgnored private var onButton = false
    @ObservationIgnored private var onPanel = false
    @ObservationIgnored private var dragging = false
    @ObservationIgnored private var closing: Task<Void, Never>?

    /// How long a key or the wheel shows the slider, and how long the pointer may be between the button and the slider.
    private static let shown = 1.2
    private static let crossing = 0.2
    /// One step of a key; a touchpad moves by the same step per 24 pt.
    static let step = 0.05
    static let scrollPerStep = 24.0

    /// From this percentage on the speaker is drawn loud (two waves), below it quiet (one wave). Windows and Linux have the
    /// same number (`VOL_LOUD`, `player_screen.rs`); a test there holds the two together.
    static let loudFrom = 50

    /// `level`: the kept volume, `nil` while none was ever set. `keep`: stores the volume and the one from before a mute.
    init(level: Double?, prior: Double, keep: @escaping (Double, Double) -> Void) {
        self.level = level ?? 1
        self.prior = prior
        store = keep
    }

    var percent: Int { Int((level * 100).rounded()) }

    /// The speaker for the value: muted, quiet or loud.
    var symbol: String { percent == 0 ? "speaker.slash" : percent < Self.loudFrom ? "speaker.wave.1" : "speaker.wave.2" }

    private func set(_ value: Double, on surface: (any PlayerMacVolumeSurface)?) {
        level = min(max(value, 0), 1)
        surface?.volumeSet(percent)
    }

    /// A drag, or a row of steps, starts: the value it starts from is the one the speaker brings back when it ends at 0.
    private func beginMove() { before = percent > 0 ? level : prior }

    /// Sets the volume within the running movement.
    private func move(to value: Double, on surface: (any PlayerMacVolumeSurface)?) {
        set(value, on: surface)
        if percent == 0 { prior = before }
    }

    /// A step by key or wheel: the slider shows what it did. Steps that follow each other while it still shows the last one are
    /// one movement.
    func change(by delta: Double, on surface: (any PlayerMacVolumeSurface)?) {
        let now = ContinuousClock.now
        if runUntil.map({ now >= $0 }) ?? true { beginMove() }
        runUntil = now + .seconds(Self.shown)
        move(to: level + delta, on: surface)
        keep()
        show(for: Self.shown)
    }

    /// Mute remembers the value, a second time brings it back (or 1 %).
    func toggleMute(on surface: (any PlayerMacVolumeSurface)?) {
        runUntil = nil
        if percent > 0 {
            prior = level
            set(0, on: surface)
        } else {
            set(prior > 0 ? prior : 0.01, on: surface)
        }
        keep()
        show(for: Self.shown)
    }

    func drag(to value: Double, on surface: (any PlayerMacVolumeSurface)?) {
        if !dragging { runUntil = nil; beginMove() }
        dragging = true
        move(to: value, on: surface)
        show(for: Self.crossing)
    }

    /// The pointer let go, or the system took the drag away.
    func dragEnded() {
        guard dragging else { return }
        dragging = false
        keep()
        show(for: Self.crossing)
    }

    func hover(button: Bool) { onButton = button; hovered() }
    func hover(panel: Bool) { onPanel = panel; hovered() }

    /// The bar went or a menu came: the slider goes with it.
    func close() {
        closing?.cancel()
        if dragging { keep() }
        onButton = false
        onPanel = false
        dragging = false
        open = false
    }

    private var held: Bool { onButton || onPanel || dragging }

    private func hovered() { show(for: Self.crossing) }

    /// Opens the slider and closes it after `seconds`, unless the pointer is on it by then.
    private func show(for seconds: Double) {
        closing?.cancel()
        if !open {
            // The pointer's leaving alone opens nothing.
            guard held || seconds > Self.crossing else { return }
            open = true
        }
        guard !held else { return }
        closing = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled, let self, !self.held else { return }
            self.open = false
        }
    }

    private func keep() { store(level, prior) }
}
#endif
