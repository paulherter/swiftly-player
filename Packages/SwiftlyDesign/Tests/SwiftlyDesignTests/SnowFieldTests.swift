import CoreGraphics
import XCTest
@testable import SwiftlyDesign

/// The Swift snow field lands on the generator's reference flakes, so Apple, Rust and Kotlin show the same snow.
final class SnowFieldTests: XCTestCase {
    func testLandsOnTheReferenceProbes() {
        for (i, t, w, x, y, size) in SnowRecipe.probes {
            let p = SnowField.position(UInt32(i), at: t, width: w)
            XCTAssertEqual(p.x, x, accuracy: 0.01, "flake \(i) at \(t) s, \(w) wide")
            XCTAssertEqual(p.y, y, accuracy: 0.01, "flake \(i) at \(t) s, \(w) wide")
            XCTAssertEqual(SnowField.flake(UInt32(i)).size, size, accuracy: 0.001)
        }
    }

    /// Wider pages get more flakes, but slower than the width: a TV is calmer than a phone.
    func testCountsFollowTheWidthCurve() {
        for (w, dots, crystals) in SnowRecipe.countProbes {
            XCTAssertEqual(SnowField.count(width: w), dots, "dots at \(w)")
            XCTAssertEqual(SnowField.flakes(width: w).filter { $0 >= SnowField.crystal }.count, crystals, "crystals at \(w)")
        }
    }

    func testBigIsFastSharpAndBright() {
        let small = SnowField.flake(share: 0.1), big = SnowField.flake(share: 0.9)
        XCTAssertLessThan(small.speed, big.speed)
        XCTAssertLessThan(small.opacity, big.opacity)
        XCTAssertGreaterThan(small.blur, big.blur)
        // The dots behind are never crystals; the crystals in front are their own few, big, sharp and bright.
        XCTAssertFalse(SnowField.flake(share: 1).crystal)
        let crystal = SnowField.flake(SnowField.crystal + 2)
        XCTAssertTrue(crystal.crystal)
        XCTAssertTrue((10...16).contains(crystal.size))
        XCTAssertEqual(crystal.blur, 0)
        XCTAssertEqual(SnowField.flakes(width: 430).filter { $0 >= SnowField.crystal }.count, SnowRecipe.crystalCount)
    }
}
