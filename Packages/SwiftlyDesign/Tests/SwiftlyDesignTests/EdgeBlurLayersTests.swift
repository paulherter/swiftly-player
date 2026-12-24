import XCTest
@testable import SwiftlyDesign

final class EdgeBlurLayersTests: XCTestCase {
    /// Layers under 2 pt are not built (flüssig #3): 8 token layers -> 5 backdrop blurs per veil, masks unchanged.
    func testSubVisibleLayersAreDropped() {
        for edge in [SwiftlyEdge.top, .bottom] {
            let token = SwiftlyEdgeFade.token(edge, .phone)
            let built = SwiftlyEdgeFade.builtLayers(token)
            XCTAssertEqual(built.count, 5)
            for k in built { XCTAssertGreaterThanOrEqual(SwiftlyEdgeFade.layerBlur(token, k), 2) }
            XCTAssertLessThan(SwiftlyEdgeFade.layerBlur(token, built.lowerBound - 1), 2)
            XCTAssertEqual(built.upperBound, token.layers)
        }
    }

    /// The material tint the built layers add stays small enough for the tone to compensate (same model as the build).
    func testToneCompensationStaysInRange() {
        let token = SwiftlyEdgeFade.token(.top, .phone)
        for t in stride(from: 0.0, through: 1.0, by: 0.1) {
            let share = SwiftlyEdgeFade.materialShare(token, at: t)
            XCTAssertGreaterThanOrEqual(share, 0)
            XCTAssertLessThan(share, 1)
        }
    }
}

#if os(iOS)
import UIKit

@MainActor
final class EdgeBlurRearmTests: XCTestCase {
    /// A paused blur keeps XCUITest from ever finding the app idle: every run against a stand-in draws the finished one,
    /// the app itself and a run that takes design pictures keep the real one.
    func testRunsAgainstAStandInHoldNoPausedAnimator() {
        func finished(_ arguments: String...) -> Bool {
            SwiftlyBlurPass.drawsFinishedBlur(environment: [:], arguments: ["app"] + arguments)
        }
        XCTAssertFalse(finished())
        XCTAssertTrue(finished("-SwiftlyFixture", "http://127.0.0.1:1"))
        XCTAssertTrue(finished("-SwiftlyPlexPinFixture", "1234"))
        XCTAssertFalse(finished("-SwiftlyPlexPinFixture", "1234", "-SwiftlyRealBlur"))
        XCTAssertTrue(SwiftlyBlurPass.drawsFinishedBlur(environment: ["GATES_OUT": "/tmp"], arguments: []))
    }

    /// ("unten alles komplett dunkel"): a pass whose paused animator was dropped draws no blur. After the app
    /// becomes active again every pass must hold a live animator at the fraction it had.
    func testPassesComeBackAfterTheAnimatorIsLost() throws {
        try XCTSkipIf(SwiftlyBlurPass.noPausedAnimator, "proof runs draw the finished blur")
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        let veil = SwiftlyBlurStackView(token: SwiftlyEdgeFade.token(.bottom, .phone), fromBottom: true, style: .dark)
        veil.frame = CGRect(x: 0, y: 634, width: 390, height: 210)
        window.addSubview(veil)
        window.isHidden = false
        veil.setStrength(1)
        let passes = veil.subviews.compactMap { $0 as? SwiftlyBlurPass }
        XCTAssertFalse(passes.isEmpty)
        let before = passes.map(\.probeFraction)
        XCTAssertTrue(veil.armed)

        passes.forEach { $0.loseAnimation() }
        XCTAssertFalse(veil.armed, "a dropped animator must show as not armed")

        NotificationCenter.default.post(name: UIApplication.didBecomeActiveNotification, object: nil)
        XCTAssertTrue(veil.armed, "becoming active must rebuild every pass")
        XCTAssertEqual(passes.map(\.probeFraction), before)

        passes.forEach { $0.loseAnimation() }
        NotificationCenter.default.post(name: UIAccessibility.reduceTransparencyStatusDidChangeNotification, object: nil)
        XCTAssertTrue(veil.armed, "an accessibility change must rebuild every pass")
    }

    /// („3 Meter weit nach unten … wie ein festes Element“): the system took the paused animation off the
    /// layers while the animator still said `.active`, so the old check saw a healthy pass and every pass drew the full
    /// material. The veil must notice by its layers and rebuild without any notification.
    func testAVeilWhoseLayerAnimationsWereTakenHealsItself() throws {
        try XCTSkipIf(SwiftlyBlurPass.noPausedAnimator, "proof runs draw the finished blur")
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        let veil = SwiftlyBlurStackView(token: SwiftlyEdgeFade.token(.top, .phone), fromBottom: false, style: .dark)
        veil.frame = CGRect(x: 0, y: 0, width: 390, height: 210)
        window.addSubview(veil)
        window.isHidden = false
        veil.setStrength(1)
        // The veil's first frames arm it until its layers carry the blur (`confirmSoon`).
        veil.layoutIfNeeded()
        RunLoop.current.run(until: Date().addingTimeInterval(0.6))
        let passes = veil.probePasses
        XCTAssertFalse(passes.isEmpty)
        try XCTSkipUnless(SwiftlyBlurPass.layersTellTheTruth && veil.armed,
                          "this system shows no animation on a healthy pass's layers")

        passes.forEach { $0.loseLayerAnimations() }
        XCTAssertFalse(veil.armed, "a pass without its layer animation must show as not armed, whatever the animator says")

        veil.heal()
        RunLoop.current.run(until: Date().addingTimeInterval(0.3))
        XCTAssertTrue(veil.armed, "the self-check must rebuild every pass")
    }

    /// The stand-in of test runs must not be the broken look: weak passes draw nothing, only the strong ones the blur.
    func testTheStandInOfTestRunsIsNotASolidPlate() {
        let was = SwiftlyBlurPass.noPausedAnimator
        SwiftlyBlurPass.noPausedAnimator = true
        defer { SwiftlyBlurPass.noPausedAnimator = was }
        let weak = SwiftlyBlurPass(style: .dark), strong = SwiftlyBlurPass(style: .dark)
        weak.setIntensity(0.16)
        strong.setIntensity(0.9)
        XCTAssertNil(weak.effect)
        XCTAssertNotNil(strong.effect)
    }
}
#endif
