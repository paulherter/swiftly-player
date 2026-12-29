import SwiftUI

/// **The waves beside the song that plays**: the icon set's `audio-lines` drawn line by line, so the lines can move. At rest it is
/// that icon; while music plays every line breathes around its own middle, each in its own time. One picture for every device: the
/// numbers are shared with Android, Windows and Linux.
///
/// It draws in the foreground style of its place. The clock is the placeholders' shared one: at most 30 frames a second, none
/// while nothing moves, off screen, in the background or behind the open player.
public struct SwiftlyPlayingBars: View {
    let playing: Bool
    let size: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyLoopsStopped) private var stopped
    /// The clock runs: while music plays, and until the lines have come to rest after it.
    @State private var runs = false
    /// 0 the resting icon, 1 the full movement.
    @State private var swing: Double = 0

    /// `size`: the type size the icon would have at this place.
    public init(playing: Bool, size: CGFloat) {
        self.playing = playing
        self.size = size
    }

    private var moves: Bool { SwiftlyLoop.runs(active: playing, reduceMotion: reduceMotion, stopped: stopped) }

    public var body: some View {
        // The icon set's glyph is 1.12 times its type size wide.
        let side = size * 1.12   // token-lint: allow the glyph's own box
        SwiftlyLoopFrame(active: runs) { _, time in
            SwiftlyPlayingLines(time: time, swing: swing)
                .stroke(style: StrokeStyle(lineWidth: side * 1.9 / 24, lineCap: .round))   // token-lint: allow the icon set's stroke
        }
        .frame(width: side, height: side)
        .accessibilityHidden(true)
        .task(id: moves) {
            if moves {
                runs = true
                // The clock's view stands first, then the lines swell inside it.
                try? await Task.sleep(for: .milliseconds(20))   // token-lint: allow one frame, no motion
                guard !Task.isCancelled else { return }
                withAnimation(SwiftlyMotion.easeInOut(Self.blend)) { swing = 1 }
            } else if reduceMotion || stopped {
                swing = 0
                runs = false
            } else {
                withAnimation(SwiftlyMotion.easeInOut(Self.blend)) { swing = 0 }
                try? await Task.sleep(for: .seconds(Self.blend + 0.05))
                if !Task.isCancelled { runs = false }
            }
        }
    }

    /// From rest into the movement and back.
    private static let blend = 0.3   // token-lint: allow the blend agreed for every platform
}

/// The six lines of the icon at a moment of the clock.
struct SwiftlyPlayingLines: Shape {
    let time: Double
    var swing: Double

    var animatableData: Double {
        get { swing }
        set { swing = newValue }
    }

    /// One line on the icon's 24 grid.
    struct Line {
        let x, middle, rest, low, high, period, phase: Double

        func length(time: Double, swing: Double) -> Double {
            let wave = 0.5 + 0.5 * sin(2 * Double.pi * time / period + phase)
            return rest + (low + (high - low) * wave - rest) * min(max(swing, 0), 1)
        }
    }

    static let lines = [
        Line(x: 2, middle: 11.5, rest: 3, low: 2, high: 7, period: 0.90, phase: 0),
        Line(x: 6, middle: 11.5, rest: 11, low: 5, high: 14, period: 1.10, phase: 2.1),
        Line(x: 10, middle: 12, rest: 18, low: 8, high: 18, period: 0.82, phase: 4.0),
        Line(x: 14, middle: 11.5, rest: 7, low: 4, high: 13, period: 1.02, phase: 1.0),
        Line(x: 18, middle: 11.5, rest: 13, low: 6, high: 16, period: 0.88, phase: 5.1),
        Line(x: 22, middle: 11.5, rest: 3, low: 2, high: 7, period: 1.16, phase: 3.0),
    ]

    func path(in rect: CGRect) -> Path {
        let unit = min(rect.width, rect.height) / 24
        var path = Path()
        for line in Self.lines {
            let half = line.length(time: time, swing: swing) / 2, x = rect.minX + line.x * unit
            path.move(to: CGPoint(x: x, y: rect.minY + (line.middle - half) * unit))
            path.addLine(to: CGPoint(x: x, y: rect.minY + (line.middle + half) * unit))
        }
        return path
    }
}
