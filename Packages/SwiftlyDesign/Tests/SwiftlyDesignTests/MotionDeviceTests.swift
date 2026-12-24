import SwiftUI
import XCTest
@testable import SwiftlyDesign

/// One motion token set, one version per device: iPhone and iPad read `touch`, the Mac test app `desktop`, Apple TV `tv`.
/// A device override replaces only what it names; haptics never play on a Mac or a TV.
final class MotionDeviceTests: XCTestCase {
    func testTouchReadsTheBaseValues() {
        for role in SwiftlyMotion.Role.allCases {
            let look = SwiftlyMotion.look(for: role)
            let touch = SwiftlyMotion.token(for: role, in: .touch)
            XCTAssertEqual(touch.response, look.response, "\(role)")
            XCTAssertEqual(touch.damping, look.damping, "\(role)")
        }
    }

    func testTheMacMenuIsItsOwnVersion() {
        let touch = SwiftlyMotion.token(for: .menu, in: .touch)
        let mac = SwiftlyMotion.token(for: .menu, in: .desktop)
        XCTAssertEqual(touch.response, 0.22)
        XCTAssertEqual(touch.scale, 0.94)
        XCTAssertEqual(mac.response, 0.16)
        XCTAssertEqual(mac.scale, 0.96)
        XCTAssertLessThan(mac.response, touch.response, "a Mac menu answers a click faster than a finger's menu opens")
        XCTAssertEqual(SwiftlyMotion.token(for: .menu, in: .tv), touch, "the TV has no menu override")
        XCTAssertEqual(SwiftlyMotion.token(for: .section, in: .desktop).scale, 0.996)
    }

    func testOverridesOnlyChangeWhatTheyName() {
        for role in SwiftlyMotion.Role.allCases {
            for set in [SwiftlyMotion.TokenSet.desktop, .tv] {
                let t = SwiftlyMotion.token(for: role, in: set)
                XCTAssertEqual(t.damping, SwiftlyMotion.look(for: role).damping, "\(role) \(set)")
                XCTAssertEqual(t.exitResponse, SwiftlyMotion.look(for: role).exit, "\(role) \(set)")
            }
        }
    }

    func testExitsAreFasterThanEntries() {
        for role in SwiftlyMotion.Role.allCases {
            guard let exit = SwiftlyMotion.token(for: role).exitResponse else { continue }
            XCTAssertLessThanOrEqual(exit, SwiftlyMotion.token(for: role).response, "\(role)")
        }
    }

    func testNoSpringOvershootsOutsideThePops() {
        for role in SwiftlyMotion.Role.allCases where role != .pop && role != .pressPop {
            XCTAssertEqual(SwiftlyMotion.token(for: role).damping, 1, "\(role) settles without overshoot")
        }
    }

    func testFocusFadesShorterUnderReduceMotion() {
        XCTAssertEqual(SwiftlyMotion.reduced(for: .focus), SwiftlyMotion.easeOut(0.1))
        XCTAssertEqual(SwiftlyMotion.reduced(for: .select), SwiftlyMotion.reducedFade)
        XCTAssertEqual(SwiftlyMotion.animation(.focus, reduceMotion: true), SwiftlyMotion.easeOut(0.1))
    }

    func testThisHostIsADesktop() {
        #if os(macOS)
        XCTAssertEqual(SwiftlyMotion.TokenSet.current, .desktop)
        #endif
        XCTAssertFalse(SwiftlyHaptics.available, "no haptics on a Mac (and the package tests run on one)")
    }
}
