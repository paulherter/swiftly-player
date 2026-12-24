import CoreGraphics
import Foundation

/// **The Winter snow field** (Rust-Pool/abn9-schnee-belege/REZEPT.md): where every flake stands at a moment, from the
/// recipe and a seeded hash. Nothing is stepped or stored, so the same moment always draws the same picture. The same
/// steps as `Werkzeuge/gen-snow-recipe.py` (its probe values are the test), `swiftly_design::snow_field` (Rust) and
/// `WinterSnowField` (Kotlin). The Apple app draws the moving snow with Core Animation emitters made from the same
/// rule (`SnowFall.swift`); this field draws the still picture for Reduce Motion and keeps the rule checkable.
public enum SnowField {
    /// lowbias32: one 32-bit integer hash.
    static func mix(_ value: UInt32) -> UInt32 {
        var x = value
        x ^= x >> 16; x = x &* 0x7FEB_352D
        x ^= x >> 15; x = x &* 0x846C_A68B
        return x ^ (x >> 16)
    }

    /// A repeatable number in [0, 1) for flake (or gust) `i` and a salt, from the recipe's seed.
    public static func unit(_ i: UInt32, _ salt: UInt32) -> Double {
        Double(mix(SnowRecipe.seed ^ mix(i &* 0x9E37_79B9 &+ salt))) / 4_294_967_296
    }

    /// What a flake is: all of it follows from one share `t` (big = near: fast, sharp, bright, most wind).
    public struct Flake: Equatable, Sendable {
        public let size: CGFloat, speed: CGFloat, opacity: Double, blur: CGFloat, windShare: CGFloat
        /// Whole falls per loop: its period is `loop / falls`.
        public let falls: Int
        /// A six-armed crystal in front of the content; otherwise a soft dot behind it.
        public let crystal: Bool
    }

    /// The flake for the size share `t` in [0, 1] (`t = u^sizePower`).
    public static func flake(share t: Double) -> Flake {
        func lerp(_ p: (CGFloat, CGFloat)) -> CGFloat { p.0 + (p.1 - p.0) * t }
        let size = SnowRecipe.size.lowerBound + (SnowRecipe.size.upperBound - SnowRecipe.size.lowerBound) * t
        let falls = falls(speed: lerp(SnowRecipe.speed))
        return Flake(size: size, speed: CGFloat(Double(falls) * Double(travel) / SnowRecipe.loop),
                     opacity: SnowRecipe.opacity.0 + (SnowRecipe.opacity.1 - SnowRecipe.opacity.0) * t,
                     blur: lerp(SnowRecipe.blur), windShare: lerp(SnowRecipe.windShare), falls: falls, crystal: false)
    }

    /// Whole falls per loop for this speed (at least one).
    static func falls(speed: CGFloat) -> Int {
        max(Int((SnowRecipe.loop * Double(speed) / Double(travel)).rounded()), 1)
    }

    /// Flake numbers from here on are the crystals in front; below it the soft dots behind the content.
    public static let crystal: UInt32 = 65_536

    /// A crystal: its own few, evenly spread between their bounds, sharp.
    static func crystalFlake(_ i: UInt32) -> Flake {
        let t = unit(i, 1)
        func lerp(_ p: (CGFloat, CGFloat)) -> CGFloat { p.0 + (p.1 - p.0) * t }
        let falls = falls(speed: lerp(SnowRecipe.crystalSpeed))
        return Flake(size: lerp(SnowRecipe.crystalSize), speed: CGFloat(Double(falls) * Double(travel) / SnowRecipe.loop),
                     opacity: SnowRecipe.crystalOpacity.0 + (SnowRecipe.crystalOpacity.1 - SnowRecipe.crystalOpacity.0) * t,
                     blur: 0, windShare: lerp(SnowRecipe.crystalWindShare), falls: falls, crystal: true)
    }

    /// Every flake number of a page this wide: the dots, then the crystals.
    public static func flakes(width: CGFloat) -> [UInt32] {
        let crystals = max(Int((CGFloat(SnowRecipe.crystalCount) * pow(width / SnowRecipe.crystalPerWidth, CGFloat(SnowRecipe.widthPower))).rounded()), 1)
        return (0..<UInt32(count(width: width))).map { $0 } + (0..<UInt32(crystals)).map { crystal + $0 }
    }

    /// The way down: from `-edge` to `reach + edge`.
    public static var travel: CGFloat { SnowRecipe.reach + 2 * SnowRecipe.edge }

    public static func flake(_ i: UInt32) -> Flake {
        i >= crystal ? crystalFlake(i) : flake(share: pow(unit(i, 1), SnowRecipe.sizePower))
    }

    /// How many dots a page of this width shows: grows slower than the width (`widthPower`), so a TV is calmer than a phone.
    public static func count(width: CGFloat) -> Int {
        max(Int((CGFloat(SnowRecipe.count) * pow(width / SnowRecipe.perWidth, CGFloat(SnowRecipe.widthPower))).rounded()), 1)
    }

    /// The sideways way gust `j` has carried a flake of full wind share by `t`: rare, soft, fading in and out.
    public static func gust(_ j: Int, at t: Double) -> Double {
        let every = SnowRecipe.gustEvery, length = SnowRecipe.gustLength
        // The gusts repeat with the loop.
        let slots = Int((SnowRecipe.loop / SnowRecipe.gustEvery).rounded())
        let j32 = UInt32(((j % slots) + slots) % slots)
        let start = Double(j) * every + unit(j32, 6) * (every - length)
        let sign: Double = unit(j32, 7) < 0.5 ? -1 : 1
        let strength = SnowRecipe.gustStrength * (0.5 + 0.5 * unit(j32, 8))
        let tau = min(max(t - start, 0), length)
        return sign * strength * (tau / 2 - length / (4 * .pi) * sin(2 * .pi * tau / length))
    }

    static func gustShift(from t0: Double, to t: Double) -> Double {
        let first = Int((t0 / SnowRecipe.gustEvery).rounded(.down)) - 1
        let last = Int((t / SnowRecipe.gustEvery).rounded(.down))
        guard last >= first else { return 0 }
        return (first...last).reduce(0) { $0 + gust($1, at: t) - gust($1, at: t0) }
    }

    /// Where flake `i` stands at `t` seconds of the snow's clock on a page `width` points wide.
    public static func position(_ i: UInt32, at t: Double, width: CGFloat) -> CGPoint {
        let f = flake(i)
        let edge = Double(SnowRecipe.edge)
        let period = SnowRecipe.loop / Double(f.falls), speed = Double(travel) / period
        let s = t + unit(i, 2) * period
        let k = (s / period).rounded(.down)
        let into = s - k * period
        let span = Double(width) + 2 * edge
        let cycle = ((Int(k) % f.falls) + f.falls) % f.falls
        let salt = 3 &+ 7919 &* UInt32(cycle)
        let x = unit(i, salt) * span + Double(f.windShare) * gustShift(from: t - into, to: t)
        let wrapped = x - (x / span).rounded(.down) * span
        return CGPoint(x: wrapped - edge, y: -edge + into * speed)
    }

    /// A crystal's turn at `t` (radians).
    public static func turn(_ i: UInt32, at t: Double) -> Double {
        unit(i, 4) * 2 * .pi + (unit(i, 5) * 2 - 1) * SnowRecipe.spin * t
    }

    /// The fade toward the reach: full until 62 % of it, gone at the reach.
    public static func fade(_ y: CGFloat) -> Double {
        Double(min(max((SnowRecipe.reach - y) / (SnowRecipe.reach * 0.38), 0), 1))
    }
}
