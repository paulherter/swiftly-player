import SwiftUI

/// **The cold start's first frame stands still.** The blur veils (header, tab bar, the "Wer schaut?" backdrop) blur what
/// is behind them. At launch nothing is behind them yet: the page's rows and glow come a few frames later, so a veil that
/// is drawn from frame one shows its bare material (a grey haze, then a blink when the page arrives under it). The app
/// holds the gate at launch (`hold()`); the veils draw nothing while it is held and come up once, softly (`blurIn`), when
/// the first content frame stands (`releaseAfterFirstFrame()`). Apps that never hold it see the veils as before.
@MainActor @Observable
public final class SwiftlyVeilGate {
    public static let shared = SwiftlyVeilGate()

    /// `true` when veils may draw. Starts open; only `hold()` closes it.
    public private(set) var open = true
    private var failsafe: Task<Void, Never>?

    /// Closes the gate at the very start of the process, before the first frame. Opens by itself after
    /// `SwiftlyPending.veilFailsafe` seconds, so a page that never reaches its first frame cannot lose its veils.
    public func hold() {
        guard open else { return }
        open = false
        failsafe = Task { [weak self] in
            try? await Task.sleep(for: .seconds(SwiftlyPending.veilFailsafe))
            if !Task.isCancelled { self?.release() }
        }
    }

    /// Opens the gate now.
    public func release() {
        failsafe?.cancel()
        failsafe = nil
        guard !open else { return }
        open = true
    }

    /// Opens the gate once two display frames have been shown after the call: the first puts the page that was just built
    /// on screen, the second is the first frame that stands with it. (Nested `DispatchQueue.main.async` is not enough: it
    /// can run before the commit.)
    public func releaseAfterFirstFrame() {
        guard !open else { return }
        #if canImport(UIKit)
        guard ticker == nil else { return }
        ticker = FrameTicker(frames: 2) { [weak self] in
            self?.ticker = nil
            self?.release()
        }
        #else
        release()
        #endif
    }

    #if canImport(UIKit)
    private var ticker: FrameTicker?
    #endif
}

#if canImport(UIKit)
import UIKit

/// Counts display frames, then calls back once on the main actor.
@MainActor
private final class FrameTicker: NSObject {
    private var link: CADisplayLink?
    private var left: Int
    private let done: () -> Void

    init(frames: Int, done: @escaping () -> Void) {
        left = frames
        self.done = done
        super.init()
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    @objc private func tick() {
        left -= 1
        guard left <= 0 else { return }
        link?.invalidate()
        link = nil
        done()
    }
}
#endif
