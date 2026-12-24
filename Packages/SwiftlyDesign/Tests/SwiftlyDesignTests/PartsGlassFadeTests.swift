import Testing
@testable import SwiftlyDesign

/// The glass takes its layers back by itself when its group fades: never brighter on the way than at one of the two ends.
struct PartsGlassFadeTests {
    private let steps = (0...100).map { Double($0) / 100 }
    private let tint = SwiftlyTokens.Colors.glassButton

    private func light(_ ground: Double, _ p: Double) -> Double {
        let a = tint.alpha * p
        return SwiftlyGlassTone(presence: p).apply(ground * (1 - a) + Double((tint.dark >> 8) & 0xFF) / 255 * a)
    }

    @Test func fullPresenceIsExactlyTheTokens() {
        let tone = SwiftlyGlassTone(presence: 1)
        func rgb(_ t: ColorToken) -> SIMD3<Double> {
            SIMD3(Double((t.dark >> 16) & 0xFF), Double((t.dark >> 8) & 0xFF), Double(t.dark & 0xFF)) / 255
        }
        #expect(tone.multiply == rgb(SwiftlyTokens.Colors.glassMultiply))
        #expect(tone.brightScale == rgb(SwiftlyTokens.Colors.glassBrightScale))
        #expect(tone.brightKnee == rgb(SwiftlyTokens.Colors.glassBrightKnee))
        #expect(tone.cap == rgb(SwiftlyTokens.Colors.glassDarkenCap))
        #expect(tone.lift == 1)
    }

    @Test func goneIsTheBareGround() {
        for ground in steps { #expect(abs(light(ground, 0) - ground) < 1e-9) }
    }

    /// The bend sits where the stretch puts it back (`0.5 * (1 - scale)`), as on the PC, on the whole way.
    @Test func theBendFollowsTheStretch() {
        for p in steps {
            let tone = SwiftlyGlassTone(presence: p)
            #expect(abs(tone.brightKnee.x - 0.5 * (1 - tone.brightScale.x)) < 0.002)
        }
    }

    @Test func neverBrighterThanBothEnds() {
        for ground in steps {
            let top = max(ground, light(ground, 1))
            for p in steps { #expect(light(ground, p) <= top + 0.004, "ground \(ground), presence \(p)") }
        }
    }

    /// On black and on white the way is one direction, without a turn.
    @Test func steadyOnBlackAndWhite() {
        let black = steps.map { light(0, $0) }, white = steps.map { light(1, $0) }
        #expect(zip(black, black.dropFirst()).allSatisfy { $0 <= $1 + 1e-9 })
        #expect(zip(white, white.dropFirst()).allSatisfy { $0 + 1e-9 >= $1 })
    }

    /// Glass fading together with its veil: over a film of any brightness it never stands out more than 2.5 of 255 stronger on
    /// the way than at rest (or than a trace of 5 of 255). On one straight line for both it did (the last expectation).
    @Test func neverStandsOutMoreThanAtRestOverAVeil() {
        func edge(_ film: Double, _ veil: Double, _ glass: Double) -> Double { let g = film * (1 - veil); return abs(g - light(g, glass)) }
        for film in steps {
            for full in [0.65, 0.7, 0.75, 0.8] {
                let rest = edge(film, full, 1)
                for p in steps {
                    #expect(edge(film, full * SwiftlyVeilCurve.veil(p), SwiftlyVeilCurve.glass(p)) <= max(rest, 5.0 / 255) + 2.5 / 255, "film \(film), veil \(full), presence \(p)")
                }
            }
        }
        #expect(edge(0.75, 0.68 * 0.6, 0.6) > 2 * edge(0.75, 0.68, 1))
    }

    @Test func theVeilCurvesKeepBothEnds() {
        #expect(SwiftlyVeilCurve.glass(0) == 0 && SwiftlyVeilCurve.glass(1) == 1)
        #expect(SwiftlyVeilCurve.veil(0) == 0 && SwiftlyVeilCurve.veil(1) == 1)
    }
}
