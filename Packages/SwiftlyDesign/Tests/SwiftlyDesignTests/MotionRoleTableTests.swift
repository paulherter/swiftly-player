import SwiftUI
import XCTest
@testable import SwiftlyDesign

/// The role table is the only source of the motion shortcuts, and the Reduce Motion fade is no spring.
final class MotionRoleTableTests: XCTestCase {
    func testShortcutsReadTheTable() {
        let pairs: [(Animation, SwiftlyMotion.Role)] = [
            (SwiftlyMotion.instant, .instant), (SwiftlyMotion.quick, .quick), (SwiftlyMotion.toggle, .toggle),
            (SwiftlyMotion.press, .press), (SwiftlyMotion.select, .select), (SwiftlyMotion.leap, .leap),
            (SwiftlyMotion.standard, .standard), (SwiftlyMotion.section, .section), (SwiftlyMotion.sheet, .sheet),
            (SwiftlyMotion.pop, .pop), (SwiftlyMotion.menu, .menu), (SwiftlyMotion.pressPop, .pressPop),
        ]
        XCTAssertNotEqual(SwiftlyMotion.quick, SwiftlyMotion.standard, "springs of different roles differ")
        for (shortcut, role) in pairs { XCTAssertEqual(shortcut, SwiftlyMotion.animation(role), "\(role)") }
        XCTAssertEqual(SwiftlyMotion.sheetExit, SwiftlyMotion.spring(SwiftlyTokens.Motion.sheet, exit: true))
    }

    func testEveryRoleHasAToken() {
        for role in SwiftlyMotion.Role.allCases {
            XCTAssertGreaterThanOrEqual(SwiftlyMotion.token(for: role).response, 0, "\(role)")
        }
        XCTAssertEqual(SwiftlyMotion.token(for: .emphasized), SwiftlyTokens.Motion.emphasized)
        XCTAssertEqual(SwiftlyMotion.token(for: .pop), SwiftlyTokens.Motion.spring)
    }

    /// Red before F-612: `glow` came out as a spring of 0.001 s, and Apple TV's page colour jumped.
    func testNoRoleIsAJump() {
        for role in SwiftlyMotion.Role.allCases where role != .instant {  // `instant` is one by name
            let look = SwiftlyMotion.look(for: role)
            XCTAssertGreaterThan(max(look.response, look.duration), 0, "\(role)")
            XCTAssertNotEqual(SwiftlyMotion.animation(role), .spring(response: 0.001, dampingFraction: look.damping), "\(role)")
        }
        XCTAssertEqual(SwiftlyMotion.animation(.glow), SwiftlyMotion.crossfade)
    }

    func testReduceMotionIsTheFade() {
        let fade = Animation.timingCurve(0.23, 1.0, 0.32, 1.0, duration: 0.14)
        XCTAssertEqual(SwiftlyMotion.reducedFade, fade)
        for role in SwiftlyMotion.Role.allCases {
            // A role whose token names its own reduced length fades that long (motion.tv-focus: 0.1 s); every other one
            // takes the general fade.
            let own = SwiftlyMotion.look(for: role).reduced?.response
            XCTAssertEqual(SwiftlyMotion.animation(role, reduceMotion: true),
                           own.map { Animation.timingCurve(0.23, 1.0, 0.32, 1.0, duration: $0) } ?? fade, "\(role)")
            XCTAssertEqual(SwiftlyMotion.animation(role, reduceMotion: false), SwiftlyMotion.animation(role), "\(role)")
        }
    }
}
